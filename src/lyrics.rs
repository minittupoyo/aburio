//! LRCLIB(https://lrclib.net)の同期歌詞。なければYouTube Musicの歌詞を使う

use std::{ops::Range, time::Duration};

use anyhow::Result;
use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;

use crate::{api::Api, model::Track, net};

const BASE: &str = "https://lrclib.net/api";
const USER_AGENT: &str = concat!("aburio/", env!("CARGO_PKG_VERSION"));
/// 同じ音源とみなす長さの差(秒)。ずれると同期が合わない
const TOLERANCE: f64 = 3.0;
/// アーティスト名を照合できない場合の長さの差(秒)
const STRICT_TOLERANCE: f64 = 2.0;

#[derive(Debug, Clone, PartialEq)]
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

#[derive(Clone)]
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
    #[serde(default)]
    artist_name: String,
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

/// 動画タイトルに付く`(Official Video)`などを除く
fn clean_title(title: &str) -> String {
    const NOISE: [&str; 9] = [
        "official",
        "video",
        "audio",
        "lyric",
        "mv",
        "feat",
        "ft",
        "remaster",
        "remastered",
    ];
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
    strip_suffix_noise(&out).to_string()
}

/// 括弧なしで末尾に付く`Official Music Video`や`feat.`を除く
fn strip_suffix_noise(title: &str) -> &str {
    const SUFFIXES: [&str; 6] = [
        "official music video",
        "official video",
        "official audio",
        "official mv",
        "music video",
        "mv",
    ];
    let mut title = title.trim();
    let lower = title.to_ascii_lowercase();
    if let Some(at) = [" feat.", " feat ", " ft."]
        .iter()
        .filter_map(|mark| lower.find(mark))
        .min()
    {
        title = title[..at].trim_end();
    }
    for suffix in SUFFIXES {
        let Some(at) = title.len().checked_sub(suffix.len()) else {
            continue;
        };
        if title.is_char_boundary(at)
            && title[at..].eq_ignore_ascii_case(suffix)
            && !title[..at].ends_with(|c: char| c.is_ascii_alphanumeric())
            && at > 0
        {
            title = title[..at].trim_end();
        }
    }
    title
}

/// 全半角、大文字小文字、アクセント、記号、空白の違いを無視する形にする
fn normalize(text: &str) -> String {
    let folded: String = text
        .nfkd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .nfc()
        .flat_map(char::to_lowercase)
        .collect();
    let key: String = folded.chars().filter(|c| c.is_alphanumeric()).collect();
    // 記号だけの曲名
    if key.is_empty() {
        folded.trim().to_string()
    } else {
        key
    }
}

fn title_key(title: &str) -> String {
    normalize(&clean_title(title))
}

/// チャンネル名に付く`- Topic`や`VEVO`を除く
fn clean_artist(name: &str) -> &str {
    const SUFFIXES: [&str; 5] = [
        " - topic",
        " official youtube channel",
        " official channel",
        " official",
        "vevo",
    ];
    let name = name.trim();
    let lower = name.to_ascii_lowercase();
    SUFFIXES
        .iter()
        .find(|suffix| lower.ends_with(*suffix) && lower.len() > suffix.len())
        .map_or(name, |suffix| name[..name.len() - suffix.len()].trim_end())
}

fn artist_key(name: &str) -> String {
    let key = normalize(clean_artist(name));
    match key.strip_prefix("the") {
        Some(rest) if !rest.is_empty() => rest.to_string(),
        _ => key,
    }
}

/// 連名は1人でも一致すればよい。部分一致は別人を拾うので使わない
fn artist_matches(artists: &[String], name: &str) -> bool {
    let lower = name
        .to_lowercase()
        .replace(" feat. ", ",")
        .replace(" x ", ",");
    let parts: Vec<_> = std::iter::once(name)
        .chain(lower.split([',', '&', '/', '/', '、', ';', '×']))
        .map(artist_key)
        .filter(|part| !part.is_empty())
        .collect();
    artists.iter().any(|a| parts.contains(&artist_key(a)))
}

/// `リック・アストリー`と`Rick Astley`のように、文字種が違い照合できない
fn incomparable(artists: &[String], name: &str) -> bool {
    let latin = |s: &str| artist_key(s).is_ascii();
    artists.iter().all(|a| latin(a) != latin(name))
}

/// 曲名の候補。`アーティスト - 曲名`や`アーティスト「曲名」`の形は、
/// アーティスト名が一致する場合だけ曲名を取り出す
fn title_candidates(title: &str, artists: &[String]) -> Vec<String> {
    let cleaned = clean_title(title);
    let mut candidates = vec![cleaned.clone()];

    let mut outside = String::new();
    let mut quoted = Vec::new();
    let mut rest = cleaned.as_str();
    while let Some(start) = rest.find(['「', '『']) {
        let (before, after) = rest.split_at(start);
        let Some((inner, after)) = after[3..].split_once(['」', '』']) else {
            break;
        };
        outside.push_str(before);
        quoted.push(inner);
        rest = after;
    }
    outside.push_str(rest);
    let outside = normalize(&outside);
    let named = artists
        .iter()
        .map(|a| artist_key(a))
        .any(|a| a.chars().count() >= 2 && outside.contains(&a));
    if named {
        candidates.extend(quoted.into_iter().map(clean_title));
    }

    for separator in [" - ", " – ", " — ", "/", "/", "|", "|"] {
        let Some((left, right)) = cleaned.split_once(separator) else {
            continue;
        };
        if artist_matches(artists, left) {
            candidates.push(clean_title(right));
        } else if artist_matches(artists, right) {
            candidates.push(clean_title(left));
        }
    }
    candidates.retain(|c| !c.is_empty());
    candidates.dedup();
    candidates.truncate(3);
    candidates
}

/// 長さが合うものから、同期歌詞があり長さが近いものを選ぶ
fn best_index(records: &[Record], duration: Option<f64>) -> Option<usize> {
    let diff = |r: &Record| match (duration, r.duration) {
        (Some(a), Some(b)) => (a - b).abs(),
        _ => 0.0,
    };
    let rank = |r: &Record| (r.synced_lyrics.is_none(), r.plain_lyrics.is_none());
    records
        .iter()
        .enumerate()
        .filter(|(_, r)| diff(r) <= TOLERANCE)
        .min_by(|(_, a), (_, b)| rank(a).cmp(&rank(b)).then(diff(a).total_cmp(&diff(b))))
        .map(|(i, _)| i)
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

/// 曲名とアーティストが一致する検索結果。`cross_script`なら、一致がないとき
/// アーティスト名を照合できないものを長さで絞って採用する
fn matching(
    records: Vec<Record>,
    titles: &[String],
    artists: &[String],
    duration: Option<f64>,
    cross_script: bool,
) -> Vec<Record> {
    let keys: Vec<_> = titles.iter().map(|t| title_key(t)).collect();
    let (matched, others): (Vec<_>, Vec<_>) = records
        .into_iter()
        .filter(|r| keys.contains(&title_key(&r.track_name)))
        .partition(|r| artist_matches(artists, &r.artist_name));
    if !cross_script || best_index(&matched, duration).is_some() {
        return matched;
    }
    others
        .into_iter()
        .filter(|r| {
            incomparable(artists, &r.artist_name)
                && duration
                    .zip(r.duration)
                    .is_some_and(|(a, b)| (a - b).abs() <= STRICT_TOLERANCE)
        })
        .collect()
}

async fn lookup(
    title: String,
    artists: Vec<String>,
    album: String,
    duration: Option<f64>,
) -> Result<Option<Record>> {
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(10))
        .build()?;
    let seconds = duration.map(|d| d.round().to_string()).unwrap_or_default();
    let titles = title_candidates(&title, &artists);
    let artist = artists.first().map_or("", |a| clean_artist(a));
    let mut exact = vec![
        ("track_name", titles.first().map_or("", String::as_str)),
        ("artist_name", artist),
    ];
    if !album.is_empty() {
        exact.push(("album_name", &album));
    }
    if duration.is_some() {
        exact.push(("duration", &seconds));
    }
    let mut found: Vec<Record> = request(&client, "get", &exact).await?.into_iter().collect();
    let synced = |found: &[Record]| {
        best_index(found, duration).is_some_and(|i| found[i].synced_lyrics.is_some())
    };
    for title in &titles {
        if synced(&found) {
            break;
        }
        let query = [("track_name", title.as_str()), ("artist_name", artist)];
        let results: Option<Vec<Record>> = request(&client, "search", &query).await?;
        let results = results.unwrap_or_default();
        found.extend(matching(results, &titles, &artists, duration, false));
    }
    // アーティスト名の表記が違う場合は、曲名だけで探す
    for title in &titles {
        if best_index(&found, duration).is_some() {
            break;
        }
        let query = [("track_name", title.as_str())];
        let results: Option<Vec<Record>> = request(&client, "search", &query).await?;
        let results = results.unwrap_or_default();
        found.extend(matching(results, &titles, &artists, duration, true));
    }
    Ok(best_index(&found, duration).map(|i| found.swap_remove(i)))
}

pub async fn fetch(api: Api, track: Track, duration: f64, lrclib: bool) -> Result<Lyrics> {
    if let Some(lyrics) = api.cached_lyrics(&track.id) {
        return Ok(lyrics);
    }
    let id = track.id.clone();
    let (lyrics, complete) = fetch_remote(api.clone(), track, duration, lrclib).await?;
    // LRCLIBの失敗や歌詞なしは次の表示で取り直す
    if complete && !matches!(lyrics, Lyrics::Missing) {
        api.cache_lyrics(id, lyrics.clone());
    }
    Ok(lyrics)
}

/// 2つ目はLRCLIBへの問い合わせが成功したか
async fn fetch_remote(
    api: Api,
    track: Track,
    duration: f64,
    lrclib: bool,
) -> Result<(Lyrics, bool)> {
    let title = track.title;
    let artists = track.artists.into_iter().map(|a| a.name).collect();
    let album = track.album.map(|a| a.name).unwrap_or_default();
    let duration = (duration > 0.0).then_some(duration);
    let record = if lrclib {
        net::run(lookup(title, artists, album, duration)).await
    } else {
        Ok(None)
    };
    let complete = record.is_ok();
    let record = record.unwrap_or_else(|e| {
        eprintln!("LRCLIBから取得できません: {e:#}");
        None
    });

    let mut plain = None;
    if let Some(record) = record {
        if record.instrumental {
            return Ok((Lyrics::Instrumental, complete));
        }
        let lines = record.synced_lyrics.as_deref().map(parse_lrc);
        if let Some(lines) = lines.filter(|l| !l.is_empty()) {
            return Ok((Lyrics::Synced(lines), complete));
        }
        plain = record.plain_lyrics;
    }
    let youtube = api.lyrics(track.id).await;
    let lyrics = match (youtube, plain) {
        (Ok(Some(text)), _) => Lyrics::Plain(text, Source::YoutubeMusic),
        (_, Some(text)) => Lyrics::Plain(text, Source::Lrclib),
        (Ok(None), None) => Lyrics::Missing,
        (Err(e), None) => return Err(e),
    };
    Ok((lyrics, complete))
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
            artist_name: "a".into(),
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
        let got = best_index(&records, Some(200.0)).unwrap();
        assert_eq!(records[got].synced_lyrics.as_deref(), Some("near"));
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn absorbs_notation_differences() {
        assert_eq!(title_key("Don’t Stop!"), title_key("don't stop"));
        assert_eq!(title_key("ABC アイドル"), title_key("ABC アイドル"));
        assert_eq!(title_key("Song (Remastered 2011)"), title_key("Song"));
        assert_eq!(title_key("Song ft. B"), title_key("Song"));
        assert_ne!(title_key("Song (Acoustic)"), title_key("Song"));
        assert_ne!(title_key("か"), title_key("が"));
        assert!(artist_matches(&names(&["Beyoncé"]), "Beyonce"));
        assert!(artist_matches(&names(&["The Beatles - Topic"]), "Beatles"));
        assert!(artist_matches(&names(&["YOASOBI"]), "Ayase / YOASOBI"));
        assert!(!artist_matches(&names(&["Air"]), "Jefferson Airplane"));
    }

    #[test]
    fn extracts_title_only_next_to_artist() {
        let artists = names(&["YOASOBI"]);
        for title in [
            "YOASOBI「アイドル」Official Music Video",
            "YOASOBI - アイドル (Official Music Video)",
            "アイドル / YOASOBI MV",
        ] {
            assert!(title_candidates(title, &artists).contains(&"アイドル".into()));
        }
        assert_eq!(title_candidates("A - B", &artists), ["A - B"]);
    }

    #[test]
    fn rejects_other_songs_and_artists() {
        let record = |title: &str, artist: &str, duration| Record {
            track_name: title.into(),
            artist_name: artist.into(),
            duration: Some(duration),
            instrumental: false,
            plain_lyrics: None,
            synced_lyrics: Some("s".into()),
        };
        let count = |records, artist| {
            matching(
                records,
                &names(&["Alone"]),
                &names(&[artist]),
                Some(200.0),
                true,
            )
            .len()
        };
        assert_eq!(
            count(vec![record("Alone Again", "Heart", 200.0)], "Heart"),
            0
        );
        assert_eq!(
            count(vec![record("Alone", "Marshmello", 200.0)], "Heart"),
            0
        );
        assert_eq!(count(vec![record("Alone", "Heart", 200.0)], "ハート"), 1);
        assert_eq!(count(vec![record("Alone", "Heart", 203.0)], "ハート"), 0);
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
                    vec![artist.into()],
                    String::new(),
                    Some(duration),
                ))
                .unwrap()
                .unwrap();
            assert!(!parse_lrc(&record.synced_lyrics.unwrap()).is_empty());
        }
    }
}
