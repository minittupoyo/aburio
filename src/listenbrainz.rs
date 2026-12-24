//! ListenBrainzと互換サーバーへのスクロブル

use std::time::Duration;

use anyhow::{Result, bail};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{model::Track, net};

pub const DEFAULT_URL: &str = "https://api.listenbrainz.org";
const CLIENT: &str = "aburio";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const TIMEOUT: Duration = Duration::from_secs(20);
/// 長い曲はこの秒数で記録する
const MAX_THRESHOLD: f64 = 240.;

/// 曲の半分か4分の短い方。長さが0なら不明とみなす
pub fn threshold(duration: f64) -> f64 {
    if duration > 0. {
        MAX_THRESHOLD.min(duration / 2.)
    } else {
        MAX_THRESHOLD
    }
}

/// 入力をAPIのルートに揃える。空なら公式サーバー
pub fn normalize_url(input: &str) -> Result<String> {
    let input = input.trim().trim_end_matches('/');
    // `/1`まで入力しても使えるようにする
    let input = input.strip_suffix("/1").unwrap_or(input);
    if input.is_empty() {
        return Ok(DEFAULT_URL.into());
    }
    let url = if input.contains("://") {
        input.to_string()
    } else {
        format!("https://{input}")
    };
    let parsed = reqwest::Url::parse(&url)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!("httpかhttpsのURLを指定してください");
    }
    Ok(url)
}

#[derive(Clone)]
pub struct Account {
    pub url: String,
    pub token: String,
}

/// `listened_at`がなければ再生中の通知
fn payload(track: &Track, duration: f64, listened_at: Option<u64>) -> Value {
    let artists: Vec<_> = track.artists.iter().map(|a| a.name.as_str()).collect();
    let mut info = json!({
        "artist_names": artists,
        "media_player": CLIENT,
        "submission_client": CLIENT,
        "submission_client_version": VERSION,
        "music_service": "music.youtube.com",
        "origin_url": format!("https://music.youtube.com/watch?v={}", track.id),
    });
    if duration > 0. {
        info["duration_ms"] = json!((duration * 1000.).round() as u64);
    }
    let mut metadata = json!({
        "artist_name": artists.join(", "),
        "track_name": track.title,
        "additional_info": info,
    });
    if let Some(album) = &track.album {
        metadata["release_name"] = json!(album.name);
    }
    let mut listen = json!({ "track_metadata": metadata });
    let listen_type = match listened_at {
        Some(at) => {
            listen["listened_at"] = json!(at);
            "single"
        }
        None => "playing_now",
    };
    json!({ "listen_type": listen_type, "payload": [listen] })
}

impl Account {
    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        reqwest::Client::new()
            .request(method, format!("{}/1/{path}", self.url))
            .header(AUTHORIZATION, format!("Token {}", self.token))
            .header(reqwest::header::USER_AGENT, format!("{CLIENT}/{VERSION}"))
            .timeout(TIMEOUT)
    }

    pub async fn submit(self, track: Track, duration: f64, listened_at: Option<u64>) -> Result<()> {
        // アーティスト名は必須
        if track.artists.is_empty() {
            return Ok(());
        }
        let body = serde_json::to_vec(&payload(&track, duration, listened_at))?;
        net::run(async move {
            self.request(reqwest::Method::POST, "submit-listens")
                .header(CONTENT_TYPE, "application/json")
                .body(body)
                .send()
                .await?
                .error_for_status()?;
            Ok(())
        })
        .await
    }

    /// トークンを確認してユーザー名を返す
    pub async fn validate(self) -> Result<String> {
        #[derive(Deserialize)]
        struct Validation {
            #[serde(default)]
            valid: bool,
            #[serde(default)]
            user_name: String,
        }
        net::run(async move {
            let bytes = self
                .request(reqwest::Method::GET, "validate-token")
                .send()
                .await?
                .error_for_status()?
                .bytes()
                .await?;
            let result: Validation = serde_json::from_slice(&bytes)?;
            if !result.valid {
                bail!("トークンが無効です");
            }
            Ok(result.user_name)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Link;

    #[test]
    fn normalizes_instance_urls() {
        let url = |s| normalize_url(s).unwrap();
        assert_eq!(url(" "), DEFAULT_URL);
        assert_eq!(
            url("example.com/apis/listenbrainz/1/"),
            "https://example.com/apis/listenbrainz"
        );
        assert_eq!(url("http://localhost:4110/"), "http://localhost:4110");
        assert!(normalize_url("ftp://example.com").is_err());
    }

    #[test]
    fn uses_half_or_four_minutes() {
        assert_eq!(threshold(200.), 100.);
        assert_eq!(threshold(600.), 240.);
        assert_eq!(threshold(0.), 240.);
    }

    #[test]
    fn omits_timestamp_from_playing_now() {
        let track = Track {
            title: "t".into(),
            artists: ["a", "b"]
                .map(|name| Link {
                    id: None,
                    name: name.into(),
                })
                .into(),
            ..Default::default()
        };
        let now = payload(&track, 0., None);
        assert_eq!(now["listen_type"], "playing_now");
        assert!(now["payload"][0].get("listened_at").is_none());
        let single = payload(&track, 1.5, Some(1));
        assert_eq!(single["listen_type"], "single");
        assert_eq!(single["payload"][0]["listened_at"], 1);
        assert_eq!(
            single["payload"][0]["track_metadata"]["artist_name"],
            "a, b"
        );
    }
}
