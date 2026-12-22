use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::Track;

const HISTORY_LIMIT: usize = 100;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub likes: Vec<Track>,
    pub history: Vec<Track>,
    pub volume: f32,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            likes: Vec::new(),
            history: Vec::new(),
            volume: 0.8,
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

    pub fn record(&mut self, track: &Track) {
        self.history.retain(|t| t.id != track.id);
        self.history.insert(0, track.clone());
        self.history.truncate(HISTORY_LIMIT);
        self.save();
    }
}
