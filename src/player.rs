use std::{
    collections::HashMap,
    io::Cursor,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    process::Stdio,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context as _, Result, anyhow, bail};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Source};
use serde::Deserialize;

use crate::{net, tools};

const CHUNK: u64 = 1024 * 1024;
/// symphoniaで再生できるAAC-LCを選ぶ
const FORMAT: &str = "bestaudio[acodec=mp4a.40.2]/bestaudio[ext=m4a]/18";
/// URLの解決が速く、`available_at`の待ちもないクライアント
const FAST_CLIENT: &str = "youtube:player_client=visionos;skip=hls,dash,translated_subs";

#[derive(Deserialize)]
struct Stream {
    url: String,
    #[serde(default)]
    http_headers: HashMap<String, String>,
    available_at: Option<f64>,
}

#[derive(Clone, Copy, PartialEq)]
enum Attempt {
    Fast,
    /// yt-dlpの既定のクライアント。遅いが対応する曲が多い
    Default,
    /// yt-dlpを更新してから既定のクライアントを使う
    Update,
}

async fn resolve(video_id: &str, attempt: Attempt) -> Result<Stream> {
    let tools = tools::ensure(attempt == Attempt::Update).await?;
    let mut command = tokio::process::Command::new(&tools.ytdlp);
    let mut runtime = std::ffi::OsString::from("deno:");
    runtime.push(&tools.deno);
    command
        .args(["--ignore-config", "--no-playlist", "-J", "-f", FORMAT])
        .arg("--js-runtimes")
        .arg(runtime)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    if attempt == Attempt::Fast {
        command.args(["--extractor-args", FAST_CLIENT]);
    }
    // `--`より前に置く必要があるので最後にURLを足す
    command
        .arg("--")
        .arg(format!("https://music.youtube.com/watch?v={video_id}"));
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(Duration::from_secs(60), command.output())
        .await
        .context("yt-dlpがタイムアウトしました")?
        .map_err(|e| anyhow!("yt-dlpを実行できません: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "{}",
            stderr.lines().last().unwrap_or("yt-dlpが失敗しました")
        );
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// URLを発行した時と同じIPv4/IPv6で接続しないと拒否される
fn local_address(url: &str) -> Option<IpAddr> {
    let url = reqwest::Url::parse(url).ok()?;
    let (_, ip) = url.query_pairs().find(|(key, _)| key == "ip")?;
    Some(match ip.parse().ok()? {
        IpAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        IpAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    })
}

/// 分割して取得する。一括取得は帯域を絞られる
async fn download(stream: Stream) -> Result<Vec<u8>> {
    // available_atより前のアクセスは403になる
    if let Some(at) = stream.available_at {
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs_f64();
        let wait = (at + 0.5 - now).clamp(0.0, 30.0);
        tokio::time::sleep(Duration::from_secs_f64(wait)).await;
    }
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(30))
        .local_address(local_address(&stream.url))
        .build()?;
    let mut data = Vec::new();
    loop {
        let start = data.len() as u64;
        let mut request = client
            .get(&stream.url)
            .header("Range", format!("bytes={start}-{}", start + CHUNK - 1));
        for (name, value) in &stream.http_headers {
            request = request.header(name, value);
        }
        let response = request.send().await?.error_for_status()?;
        // "bytes 0-1023/4096" の末尾が全体の長さ
        let total: Option<u64> = response
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok()?.rsplit('/').next()?.parse().ok());
        let partial = response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
        let chunk = response.bytes().await?;
        if !partial {
            return Ok(chunk.to_vec());
        }
        data.extend_from_slice(&chunk);
        let done = match total {
            Some(total) => data.len() as u64 >= total,
            None => (chunk.len() as u64) < CHUNK,
        };
        if done || chunk.is_empty() {
            return Ok(data);
        }
    }
}

/// 音声全体を取得する。失敗するたびに次の方法を試す
pub async fn fetch(video_id: String) -> Result<Arc<[u8]>> {
    net::run(async move {
        let attempt = async |kind| download(resolve(&video_id, kind).await?).await;
        // 速いクライアントの403は取り直すと通ることが多い
        for kind in [Attempt::Fast, Attempt::Fast, Attempt::Default] {
            match attempt(kind).await {
                Ok(data) => return Ok(data.into()),
                Err(e) => eprintln!("{video_id}の取得に失敗: {e:#}"),
            }
        }
        attempt(Attempt::Update).await.map(Into::into)
    })
    .await
}

pub struct Player {
    // ドロップすると出力が止まるので保持する
    device: Option<MixerDeviceSink>,
    player: Option<rodio::Player>,
    duration: Option<Duration>,
    volume: f32,
    pub playing: bool,
}

impl Player {
    pub fn new() -> Self {
        Self {
            device: None,
            player: None,
            duration: None,
            volume: 1.0,
            playing: false,
        }
    }

    pub fn loaded(&self) -> bool {
        self.player.is_some()
    }

    pub fn load(&mut self, data: Arc<[u8]>) -> Result<()> {
        self.stop();
        let len = data.len() as u64;
        let source = Decoder::builder()
            .with_data(Cursor::new(data))
            .with_byte_len(len)
            .with_seekable(true)
            .with_hint("m4a")
            .build()
            .context("音声を再生できる形式として読めません")?;
        self.duration = source.total_duration();
        let device = match &mut self.device {
            Some(device) => device,
            empty => {
                let mut device = DeviceSinkBuilder::open_default_sink()
                    .context("音声出力デバイスを開けません")?;
                device.log_on_drop(false);
                empty.insert(device)
            }
        };
        let player = rodio::Player::connect_new(device.mixer());
        player.set_volume(self.volume);
        player.append(source);
        self.player = Some(player);
        self.playing = true;
        Ok(())
    }

    pub fn stop(&mut self) {
        self.player = None;
        self.duration = None;
        self.playing = false;
    }

    pub fn set_playing(&mut self, playing: bool) {
        let Some(player) = &self.player else {
            return;
        };
        self.playing = playing;
        if playing {
            player.play();
        } else {
            player.pause();
        }
    }

    pub fn position(&self) -> Option<f64> {
        self.player.as_ref().map(|p| p.get_pos().as_secs_f64())
    }

    pub fn duration(&self) -> Option<f64> {
        self.duration.map(|d| d.as_secs_f64())
    }

    pub fn seek(&self, secs: f64) {
        if let Some(player) = &self.player {
            // 末尾を超えないようにする
            let end = self.duration().map_or(secs, |d| (d - 0.5).max(0.0));
            let to = Duration::from_secs_f64(secs.clamp(0.0, end));
            if let Err(e) = player.try_seek(to) {
                eprintln!("シークできません: {e}");
            }
        }
    }

    /// 知覚に合わせて3乗カーブで適用する
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0).powi(3);
        if let Some(player) = &self.player {
            player.set_volume(self.volume);
        }
    }

    /// 曲が最後まで再生されたら一度だけtrue
    pub fn take_ended(&mut self) -> bool {
        let ended = self.player.as_ref().is_some_and(|p| p.empty());
        if ended {
            self.stop();
        }
        ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_url_ip_family() {
        let family = |url| local_address(url).map(|ip| ip.is_ipv6());
        assert_eq!(family("https://x/v?ip=192.0.2.1&a=1"), Some(false));
        assert_eq!(family("https://x/v?ip=2001%3Adb8%3A%3A1"), Some(true));
        assert_eq!(family("https://x/v?a=1"), None);
    }

    /// ネットワークと音声デバイスを使う: cargo test -- --ignored
    #[test]
    #[ignore]
    fn plays_and_seeks() {
        let data = net::runtime()
            .block_on(fetch("dQw4w9WgXcQ".into()))
            .unwrap();
        let mut player = Player::new();
        player.set_volume(0.0);
        player.load(data).unwrap();
        let sleep = |secs| std::thread::sleep(Duration::from_secs(secs));
        sleep(2);
        assert!(player.position().unwrap() > 1.0);
        assert!(player.duration().unwrap() > 200.0);
        player.seek(120.0);
        sleep(2);
        assert!((121.0..125.0).contains(&player.position().unwrap()));
        player.seek(30.0);
        sleep(1);
        assert!((30.0..33.0).contains(&player.position().unwrap()));
        player.seek(1000.0);
        sleep(2);
        assert!(player.take_ended());
    }
}
