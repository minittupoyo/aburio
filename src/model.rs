use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub id: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artists: Vec<Link>,
    pub album: Option<Link>,
    pub duration: Option<u32>,
    pub thumb: String,
    #[serde(default)]
    pub video: bool,
    /// Premium限定などで再生できない
    #[serde(default)]
    pub unavailable: bool,
}

impl Track {
    pub fn artist_names(&self) -> String {
        let names: Vec<_> = self.artists.iter().map(|a| a.name.as_str()).collect();
        names.join("、")
    }

    pub fn url(&self) -> String {
        format!("https://music.youtube.com/watch?v={}", self.id)
    }
}

/// 再生できる曲と、その中で`index`の曲以降にあたる位置
pub fn playable_from(mut tracks: Vec<Track>, index: usize) -> (Vec<Track>, usize) {
    let index = tracks.iter().take(index).filter(|t| !t.unavailable).count();
    tracks.retain(|t| !t.unavailable);
    let index = if index < tracks.len() { index } else { 0 };
    (tracks, index)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub thumb: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CardKind {
    Album,
    Playlist,
    Artist,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub kind: CardKind,
    pub id: String,
    pub title: String,
    /// `subtitle`の前にリンクとして表示する
    pub artists: Vec<Link>,
    pub subtitle: String,
    pub thumb: String,
}

#[derive(Clone, Debug)]
pub struct Shelf {
    pub title: String,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug)]
pub struct Genre {
    pub id: String,
    pub name: String,
    pub color: u32,
}

impl CardKind {
    pub fn url(self, id: &str) -> String {
        let path = match self {
            CardKind::Album => "browse/",
            CardKind::Playlist => "playlist?list=",
            CardKind::Artist => "channel/",
        };
        format!("https://music.youtube.com/{path}{id}")
    }
}

/// Googleのサムネイルは指定サイズのURLに書き換える
pub fn resize_thumb(url: &str, size: u32) -> String {
    if let Some((base, params)) = url.rsplit_once('=')
        && let Some(rest) = params.strip_prefix('w')
        && let Some((_, rest)) = rest.split_once("-h")
    {
        let suffix = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        return format!("{base}=w{size}-h{size}{suffix}");
    }
    url.to_string()
}

pub fn format_count(n: u64) -> String {
    match n {
        100_000_000.. => format!("{}億", (n / 10_000_000) as f64 / 10.),
        10_000.. => format!("{}万", (n / 1_000) as f64 / 10.),
        _ => n.to_string(),
    }
}

pub fn format_time(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn skips_unavailable_tracks() {
        use super::{Track, playable_from};
        let tracks = || {
            [("a", true), ("b", false), ("c", true), ("d", false)]
                .map(|(id, unavailable)| Track {
                    id: id.into(),
                    unavailable,
                    ..Default::default()
                })
                .to_vec()
        };
        let (list, index) = playable_from(tracks(), 3);
        assert_eq!((list.len(), index), (2, 1));
        assert_eq!(playable_from(tracks(), 0).1, 0);
    }

    use super::*;

    #[test]
    fn resizes_google_thumbnails_only() {
        assert_eq!(
            resize_thumb("https://x/abc=w60-h60-l90-rj", 544),
            "https://x/abc=w544-h544-l90-rj"
        );
        let ytimg = "https://i.ytimg.com/vi/a/hq.jpg?sqp=x";
        assert_eq!(resize_thumb(ytimg, 544), ytimg);
    }

    #[test]
    fn formats_count() {
        assert_eq!(format_count(9_999), "9999");
        assert_eq!(format_count(7_500_000), "750万");
        assert_eq!(format_count(123_000_000), "1.2億");
    }

    #[test]
    fn formats_time() {
        assert_eq!(format_time(5), "0:05");
        assert_eq!(format_time(3725), "1:02:05");
    }
}
