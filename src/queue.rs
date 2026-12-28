use crate::model::Track;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Default)]
pub struct Queue {
    pub tracks: Vec<Track>,
    pub index: usize,
    pub repeat: Repeat,
    pub shuffle: bool,
    original: Vec<Track>,
    seed: u64,
}

impl Queue {
    pub fn current(&self) -> Option<&Track> {
        self.tracks.get(self.index)
    }

    pub fn replace(&mut self, tracks: Vec<Track>, index: usize) {
        self.index = index.min(tracks.len().saturating_sub(1));
        self.original = tracks.clone();
        self.tracks = tracks;
        if self.shuffle && self.index < self.tracks.len() {
            // 開始曲より前の曲も再生されるように、先頭へ移してから混ぜる
            let start = self.tracks.remove(self.index);
            self.tracks.insert(0, start);
            self.index = 0;
            self.shuffle_upcoming();
        }
    }

    pub fn append(&mut self, tracks: impl IntoIterator<Item = Track>) {
        for track in tracks {
            if !self.tracks.iter().any(|t| t.id == track.id) {
                self.original.push(track.clone());
                self.tracks.push(track);
            }
        }
    }

    pub fn play_next(&mut self, track: Track) {
        let at = (self.index + 1).min(self.tracks.len());
        self.original.push(track.clone());
        self.tracks.insert(at, track);
    }

    pub fn remove(&mut self, at: usize) {
        if at >= self.tracks.len() || at == self.index {
            return;
        }
        let track = self.tracks.remove(at);
        if let Some(i) = self.original.iter().position(|t| t.id == track.id) {
            self.original.remove(i);
        }
        if at < self.index {
            self.index -= 1;
        }
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if self.shuffle {
            self.shuffle_upcoming();
        } else if let Some(id) = self.current().map(|t| t.id.clone()) {
            self.tracks = self.original.clone();
            self.index = self.tracks.iter().position(|t| t.id == id).unwrap_or(0);
        }
    }

    fn shuffle_upcoming(&mut self) {
        if self.seed == 0 {
            self.seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64 | 1);
        }
        let start = self.index + 1;
        for i in (start + 1..self.tracks.len()).rev() {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            let j = start + (self.seed % (i - start + 1) as u64) as usize;
            self.tracks.swap(i, j);
        }
    }

    /// 曲が終わった後に再生する曲
    pub fn upcoming(&self) -> Option<&Track> {
        match self.repeat {
            Repeat::One => self.current(),
            _ => self.tracks.get(self.index + 1).or_else(|| {
                let wrap = self.repeat == Repeat::All;
                self.tracks.first().filter(|_| wrap)
            }),
        }
    }

    /// `auto`は曲の終了による遷移。進めない場合はfalse
    pub fn advance(&mut self, auto: bool) -> bool {
        if self.tracks.is_empty() {
            return false;
        }
        if auto && self.repeat == Repeat::One {
            return true;
        }
        if self.index + 1 < self.tracks.len() {
            self.index += 1;
        } else if self.repeat == Repeat::All {
            self.index = 0;
        } else {
            return false;
        }
        true
    }

    pub fn back(&mut self) -> bool {
        if self.index > 0 {
            self.index -= 1;
        } else if self.repeat == Repeat::All && !self.tracks.is_empty() {
            self.index = self.tracks.len() - 1;
        } else {
            return false;
        }
        true
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracks(n: usize) -> Vec<Track> {
        (0..n)
            .map(|i| Track {
                id: i.to_string(),
                ..Default::default()
            })
            .collect()
    }

    fn ids(q: &Queue) -> Vec<&str> {
        q.tracks.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn shuffles_every_track_after_the_start() {
        let mut q = Queue {
            shuffle: true,
            ..Default::default()
        };
        q.replace(tracks(10), 7);
        assert_eq!((q.index, q.current().unwrap().id.as_str()), (0, "7"));
        assert_eq!(q.tracks.len(), 10);
        q.toggle_shuffle();
        assert_eq!(q.index, 7);
    }

    #[test]
    fn repeat_modes() {
        let mut q = Queue::default();
        q.replace(tracks(2), 1);
        assert!(!q.advance(true));
        q.repeat = Repeat::One;
        assert!(q.advance(true));
        assert_eq!(q.index, 1);
        q.repeat = Repeat::All;
        assert!(q.advance(false));
        assert_eq!(q.index, 0);
        assert!(q.back());
        assert_eq!(q.index, 1);
    }

    #[test]
    fn upcoming_follows_repeat_mode() {
        let mut q = Queue::default();
        q.replace(tracks(2), 1);
        let upcoming = |q: &Queue| q.upcoming().map(|t| t.id.clone());
        assert_eq!(upcoming(&q), None);
        q.repeat = Repeat::All;
        assert_eq!(upcoming(&q).as_deref(), Some("0"));
        q.repeat = Repeat::One;
        assert_eq!(upcoming(&q).as_deref(), Some("1"));
    }

    #[test]
    fn shuffle_keeps_played_and_restores_order() {
        let mut q = Queue::default();
        q.replace(tracks(20), 3);
        q.toggle_shuffle();
        assert_eq!(ids(&q)[..4], ["0", "1", "2", "3"]);
        assert_eq!(q.tracks.len(), 20);
        q.advance(false);
        let current = q.current().unwrap().id.clone();
        q.toggle_shuffle();
        assert_eq!(ids(&q)[..3], ["0", "1", "2"]);
        assert_eq!(q.current().unwrap().id, current);
    }

    #[test]
    fn remove_and_play_next() {
        let mut q = Queue::default();
        q.replace(tracks(3), 1);
        q.remove(0);
        assert_eq!(q.current().unwrap().id, "1");
        q.remove(q.index);
        q.play_next(Track {
            id: "x".into(),
            ..Default::default()
        });
        assert_eq!(ids(&q), ["1", "x", "2"]);
    }
}
