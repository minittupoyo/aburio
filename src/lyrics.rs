//! LRCLIB(https://lrclib.net)の同期歌詞。なければYouTube Musicの歌詞を使う

use std::{ops::Range, time::Duration};

use anyhow::Result;
use serde::Deserialize;

use crate::{api::Api, model::Track, net};

const BASE: &str = "https://lrclib.net/api";
const USER_AGENT: &str = concat!("aburio/", env!("CARGO_PKG_VERSION"));
/// 同じ音源とみなす長さの差(秒)。ずれると同期が合わない
const TOLERANCE: f64 = 3.0;

#[derive(Debug, PartialEq)]
pub struct Line {
    pub time: f64,
    pub text: String,
}

#[derive(Debug, Clone, Copy)]
pub enum Source {
    Lrclib,
    YoutubeMusic,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Lrclib => "LRCLIB",
            Self::YoutubeMusic => "YouTube Music",
        }
    }
}

pub enum Lyrics {
    Loading,
    Synced(Vec<Line>),
    Plain(String, Source),
    Instrumental,
    Missing,
}

/// 再生位置に対応する行。原文と訳のように同じ時刻の行はまとめて返し、
/// 最初の行より前は空になる
pub fn current_lines(lines: &[Line], position: f64) -> Range<usize> {
    let end = lines.partition_point(|line| line.time <= position);
    let start = end.checked_sub(1).map_or(0, |last| {
        lines.partition_point(|line| line.time < lines[last].time)
    });
    start..end
}

fn parse_time(tag: &str) -> Option<f64> {
    let (min, sec) = tag.split_once(':')?;
    Some(f64::from(min.parse::<u32>().ok()?) * 60.0 + sec.parse::<f64>().ok()?)
}

fn parse_lrc(lrc: &str) -> Vec<Line> {
    let mut offset = 0.0;
    let mut lines = Vec::new();
    for mut rest in lrc.lines().map(str::trim) {
        let mut times = Vec::new();
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(time) = parse_time(tag) {
                times.push(time);
            } else if let Some(ms) = tag.strip_prefix("offset:") {
                // 正の値は歌詞を早める
                offset = ms.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
            } else {
                break;
            }
            rest = after.trim_start();
        }
        lines.extend(times.into_iter().map(|time| Line {
            time,
            text: rest.to_string(),
        }));
    }
    for line in &mut lines {
        line.time = (line.time - offset).max(0.0);
    }
    lines.sort_by(|a, b| a.time.total_cmp(&b.time));
    lines
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    track_name: String,
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

/// 動画タイトルに付く`(Official Video)`などを除く
fn clean_title(title: &str) -> String {
    const NOISE: [&str; 6] = ["official", "video", "audio", "lyric", "mv", "feat"];
    let mut out = String::new();
    let mut rest = title;
    while let Some(start) = rest.find(['(', '[', '【', '(']) {
        let Some(len) = rest[start..].find([')', ']', '】', ')']) else {
            break;
        };
        let end = start + len + rest[start + len..].chars().next().map_or(0, char::len_utf8);
        let inner = rest[start..end].to_lowercase();
        let noisy = inner
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| NOISE.contains(&word));
        out.push_str(&rest[..if noisy { start } else { end }]);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// 長さが合うものから、同期歌詞があり長さが近いものを選ぶ
fn best(records: Vec<Record>, duration: Option<f64>) -> Option<Record> {
    let diff = |r: &Record| match (duration, r.duration) {
        (Some(a), Some(b)) => (a - b).abs(),
        _ => 0.0,
    };
    records
        .into_iter()
        .filter(|r| diff(r) <= TOLERANCE)
        .min_by(|a, b| {
            let rank = |r: &Record| (r.synced_lyrics.is_none(), r.plain_lyrics.is_none());
            rank(a).cmp(&rank(b)).then(diff(a).total_cmp(&diff(b)))
        })
}

async fn request<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    path: &str,
    query: &[(&str, &str)],
) -> Result<Option<T>> {
    let url = reqwest::Url::parse_with_params(&format!("{BASE}/{path}"), query)?;
    let response = client.get(url).send().await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let bytes = response.error_for_status()?.bytes().await?;
    Ok(Some(serde_json::from_slice(&bytes)?))
}

async fn lookup(
    title: String,
    artist: String,
    album: String,
    duration: Option<f64>,
) -> Result<Option<Record>> {
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(10))
        .build()?;
    let seconds = duration.map(|d| d.round().to_string()).unwrap_or_default();
    let mut query = vec![("track_name", title.as_str()), ("artist_name", &artist)];
    let mut exact = query.clone();
    if !album.is_empty() {
        exact.push(("album_name", &album));
    }
    if duration.is_some() {
        exact.push(("duration", &seconds));
    }
    let mut found: Vec<Record> = request(&client, "get", &exact).await?.into_iter().collect();
    if found.iter().all(|r| r.synced_lyrics.is_none()) {
        let results: Option<Vec<Record>> = request(&client, "search", &query).await?;
        found.extend(results.into_iter().flatten());
    }
    // アーティスト名の表記が違う場合は、曲名と長さの一致で探す
    if found.is_empty() && duration.is_some() {
        query.truncate(1);
        let results: Option<Vec<Record>> = request(&client, "search", &query).await?;
        let wanted = title.to_lowercase();
        found.extend(
            results
                .into_iter()
                .flatten()
                .filter(|r| r.track_name.to_lowercase() == wanted),
        );
    }
    Ok(best(found, duration))
}

pub async fn fetch(api: Api, track: Track, duration: f64) -> Result<Lyrics> {
    let title = clean_title(&track.title);
    let artist = track.artists.first().map(|a| a.name.clone());
    let album = track.album.map(|a| a.name).unwrap_or_default();
    let duration = (duration > 0.0).then_some(duration);
    let record = net::run(lookup(title, artist.unwrap_or_default(), album, duration))
        .await
        .unwrap_or_else(|e| {
            eprintln!("LRCLIBから取得できません: {e:#}");
            None
        });

    let mut plain = None;
    if let Some(record) = record {
        if record.instrumental {
            return Ok(Lyrics::Instrumental);
        }
        let lines = record.synced_lyrics.as_deref().map(parse_lrc);
        if let Some(lines) = lines.filter(|l| !l.is_empty()) {
            return Ok(Lyrics::Synced(lines));
        }
        plain = record.plain_lyrics;
    }
    let youtube = api.lyrics(track.id).await;
    Ok(match (youtube, plain) {
        (Ok(Some(text)), _) => Lyrics::Plain(text, Source::YoutubeMusic),
        (_, Some(text)) => Lyrics::Plain(text, Source::Lrclib),
        (Ok(None), None) => Lyrics::Missing,
        (Err(e), None) => return Err(e),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc() {
        let lines = parse_lrc("[ar:x]\n[00:12.50][01:00.00] a\n[00:05.00]\n[00:20.00] b");
        let got: Vec<_> = lines.iter().map(|l| (l.time, l.text.as_str())).collect();
        assert_eq!(got, [(5.0, ""), (12.5, "a"), (20.0, "b"), (60.0, "a")]);
        assert_eq!(parse_lrc("[offset:500]\n[00:10.00]x")[0].time, 9.5);
        assert_eq!(current_lines(&lines, 1.0), 0..0);
        assert_eq!(current_lines(&lines, 12.5), 1..2);
        let pair = parse_lrc("[00:01.00]原文\n[00:01.00]romaji\n[00:02.00]次");
        assert_eq!(current_lines(&pair, 1.5), 0..2);
    }

    #[test]
    fn cleans_video_titles() {
        assert_eq!(clean_title("Song (Official Music Video)"), "Song");
        assert_eq!(clean_title("曲名【MV】"), "曲名");
        assert_eq!(clean_title("Song (Acoustic)"), "Song (Acoustic)");
        assert_eq!(clean_title("Song (feat. A) [Audio]"), "Song");
    }

    #[test]
    fn prefers_synced_lyrics_of_matching_duration() {
        let record = |duration, synced: Option<&str>| Record {
            track_name: "t".into(),
            duration: Some(duration),
            instrumental: false,
            plain_lyrics: Some("p".into()),
            synced_lyrics: synced.map(Into::into),
        };
        let records = vec![
            record(200.0, None),
            record(230.0, Some("far")),
            record(202.0, Some("near")),
        ];
        let got = best(records, Some(200.0)).unwrap();
        assert_eq!(got.synced_lyrics.as_deref(), Some("near"));
    }

    /// 実ネットワークを使う: cargo test -- --ignored
    #[test]
    #[ignore]
    fn finds_synced_lyrics() {
        for (title, artist, duration) in [
            ("アイドル", "YOASOBI", 213.0),
            ("Never Gonna Give You Up", "リック・アストリー", 214.0),
        ] {
            let record = net::runtime()
                .block_on(lookup(
                    title.into(),
                    artist.into(),
                    String::new(),
                    Some(duration),
                ))
                .unwrap()
                .unwrap();
            assert!(!parse_lrc(&record.synced_lyrics.unwrap()).is_empty());
        }
    }
}
