use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::{Artist, Track};

const HISTORY_LIMIT: usize = 100;
/// 履歴に記録するまでの再生秒数
const LISTEN_SECS: f64 = 30.;

/// 短い曲は半分で記録する。長さが0なら不明とみなす
pub fn listen_threshold(duration: f64) -> f64 {
    if duration > 0. {
        LISTEN_SECS.min(duration / 2.)
    } else {
        LISTEN_SECS
    }
}

#[derive(Serialize, Deserialize)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    pub tracks: Vec<Track>,
}

impl Playlist {
    /// 追加済みの場合はfalse
    pub fn add(&mut self, track: Track) -> bool {
        if self.tracks.iter().any(|t| t.id == track.id) {
            return false;
        }
        self.tracks.push(track);
        true
    }

    /// `from`の曲を`to`の位置へ移す
    pub fn move_track(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.tracks.len() || to >= self.tracks.len() {
            return false;
        }
        let track = self.tracks.remove(from);
        self.tracks.insert(to, track);
        true
    }
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: Appearance,
    pub reduce_motion: bool,
    pub radio: bool,
    pub history: bool,
    pub artwork_color: bool,
    pub lrclib: bool,
    pub reshuffle_home: bool,
    pub hide_videos: bool,
    pub image_cache_mb: usize,
    pub scrobble: bool,
    /// 空ならスクロブルしない
    pub listenbrainz_token: String,
    /// 空なら公式サーバー
    pub listenbrainz_url: String,
    /// 起動時にアプリの更新を確認する
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            reduce_motion: false,
            radio: true,
            history: true,
            artwork_color: true,
            lrclib: true,
            reshuffle_home: false,
            hide_videos: false,
            image_cache_mb: 96,
            scrobble: true,
            listenbrainz_token: String::new(),
            listenbrainz_url: String::new(),
            check_updates: true,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub settings: Settings,
    pub likes: Vec<Track>,
    pub history: Vec<Track>,
    pub artists: Vec<Artist>,
    pub volume: f32,
    pub playlists: Vec<Playlist>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            likes: Vec::new(),
            history: Vec::new(),
            artists: Vec::new(),
            volume: 0.8,
            playlists: Vec::new(),
        }
    }
}

fn path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_default()
        .join("aburio/library.json")
}

impl Library {
    pub fn load() -> Self {
        let path = path();
        let Ok(bytes) = std::fs::read(&path) else {
            return Self::default();
        };
        serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            eprintln!("ライブラリを読み込めません: {e}");
            // 上書きで失わないように退避する
            let _ = std::fs::rename(&path, path.with_extension("json.bak"));
            Self::default()
        })
    }

    pub fn save(&self) {
        let path = path();
        let tmp = path.with_extension("json.tmp");
        let result = std::fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| std::fs::write(&tmp, serde_json::to_vec(self)?))
            .and_then(|_| std::fs::rename(&tmp, &path));
        if let Err(e) = result {
            eprintln!("ライブラリを保存できません: {e}");
        }
    }

    pub fn is_liked(&self, id: &str) -> bool {
        self.likes.iter().any(|t| t.id == id)
    }

    pub fn toggle_like(&mut self, track: &Track) {
        if self.is_liked(&track.id) {
            self.likes.retain(|t| t.id != track.id);
        } else {
            self.likes.insert(0, track.clone());
        }
        self.save();
    }

    pub fn is_favorite_artist(&self, id: &str) -> bool {
        self.artists.iter().any(|a| a.id == id)
    }

    pub fn toggle_artist(&mut self, artist: Artist) {
        if self.is_favorite_artist(&artist.id) {
            self.artists.retain(|a| a.id != artist.id);
        } else {
            self.artists.insert(0, artist);
        }
    }

    pub fn playlist(&self, id: u64) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub fn playlist_mut(&mut self, id: u64) -> Option<&mut Playlist> {
        self.playlists.iter_mut().find(|p| p.id == id)
    }

    pub fn create_playlist(&mut self, name: String) -> &mut Playlist {
        let id = self.playlists.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        self.playlists.push(Playlist {
            id,
            name,
            tracks: Vec::new(),
        });
        self.playlists.last_mut().unwrap()
    }

    pub fn record(&mut self, track: &Track) {
        self.history.retain(|t| t.id != track.id);
        self.history.insert(0, track.clone());
        self.history.truncate(HISTORY_LIMIT);
        self.save();
    }

    pub fn remove_history(&mut self, id: &str) {
        self.history.retain(|t| t.id != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_playlists_and_skips_duplicates() {
        let mut library = Library::default();
        let track = Track {
            id: "a".into(),
            ..Default::default()
        };
        assert_eq!(library.create_playlist("1".into()).id, 1);
        let second = library.create_playlist("2".into());
        assert_eq!(second.id, 2);
        assert!(second.add(track.clone()));
        assert!(!second.add(track));
        assert_eq!(library.playlist(2).unwrap().tracks.len(), 1);
    }

    #[test]
    fn moves_tracks() {
        let mut library = Library::default();
        let playlist = library.create_playlist("1".into());
        for id in ["a", "b", "c"] {
            playlist.add(Track {
                id: id.into(),
                ..Default::default()
            });
        }
        let ids = |p: &Playlist| p.tracks.iter().map(|t| t.id.clone()).collect::<String>();
        assert!(playlist.move_track(0, 2));
        assert_eq!(ids(playlist), "bca");
        assert!(playlist.move_track(2, 0));
        assert_eq!(ids(playlist), "abc");
        assert!(!playlist.move_track(0, 3));
    }

    #[test]
    fn shortens_listen_threshold_for_short_tracks() {
        assert_eq!(listen_threshold(200.), 30.);
        assert_eq!(listen_threshold(40.), 20.);
        assert_eq!(listen_threshold(0.), 30.);
    }

    #[test]
    fn removes_one_track_from_history() {
        let mut library = Library::default();
        for id in ["a", "b", "c"] {
            library.history.push(Track {
                id: id.into(),
                ..Default::default()
            });
        }
        library.remove_history("b");
        let ids: String = library.history.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, "ac");
    }

    #[test]
    fn toggles_favorite_artists() {
        let mut library = Library::default();
        let artist = Artist {
            id: "a".into(),
            ..Default::default()
        };
        library.toggle_artist(artist.clone());
        assert!(library.is_favorite_artist("a"));
        library.toggle_artist(artist);
        assert!(library.artists.is_empty());
    }

    #[test]
    fn loads_library_without_playlists() {
        let library: Library = serde_json::from_str(r#"{"volume":0.5}"#).unwrap();
        assert!(library.playlists.is_empty());
        assert!(library.artists.is_empty());
    }
}
