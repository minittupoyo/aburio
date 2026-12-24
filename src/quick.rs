//! クイックピックの選曲

use std::collections::{HashMap, HashSet};

use crate::model::Track;

const SEEDS: usize = 4;
const RECENT: usize = 30;
const LIMIT: usize = 10;
const PER_ARTIST: usize = 2;

fn artist(track: &Track) -> &str {
    track.artists.first().map_or(&track.id, |a| &a.name)
}

/// 最近の再生とお気に入りから、アーティストが重ならないように起点の曲を選ぶ
pub fn seeds(history: &[Track], likes: &[Track], hide_videos: bool) -> Vec<String> {
    let mut random = std::time::UNIX_EPOCH
        .elapsed()
        .map_or(1, |d| d.as_nanos() as u64 | 1);
    let mut ids = HashSet::new();
    let mut pool: Vec<_> = history
        .iter()
        .take(RECENT)
        .chain(likes)
        .filter(|t| !(hide_videos && t.video))
        .filter(|t| ids.insert(&t.id))
        .collect();
    let mut artists = HashSet::new();
    let mut seeds = Vec::new();
    while seeds.len() < SEEDS && !pool.is_empty() {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let track = pool.swap_remove((random % pool.len() as u64) as usize);
        if artists.insert(artist(track)) {
            seeds.push(track.id.clone());
        }
    }
    seeds
}

/// 各ラジオから1曲ずつ順に取る。起点の曲は除く
pub fn mix(radios: Vec<Vec<Track>>, seeds: &[String]) -> Vec<Track> {
    let mut ids: HashSet<String> = seeds.iter().cloned().collect();
    let mut artists = HashMap::new();
    let mut radios: Vec<_> = radios.into_iter().map(Vec::into_iter).collect();
    let mut mixed = Vec::new();
    loop {
        let mut exhausted = true;
        for radio in &mut radios {
            let next = radio.find(|t| {
                !ids.contains(&t.id) && artists.get(artist(t)).copied().unwrap_or(0) < PER_ARTIST
            });
            let Some(track) = next else {
                continue;
            };
            exhausted = false;
            ids.insert(track.id.clone());
            *artists.entry(artist(&track).to_string()).or_insert(0) += 1;
            mixed.push(track);
            if mixed.len() == LIMIT {
                return mixed;
            }
        }
        if exhausted {
            return mixed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Link;

    fn track(id: &str, name: &str) -> Track {
        Track {
            id: id.into(),
            artists: vec![Link {
                id: None,
                name: name.into(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn picks_seeds_of_distinct_artists() {
        let history = [track("1", "a"), track("2", "a"), track("3", "b")];
        let video = Track {
            video: true,
            ..track("5", "d")
        };
        let seeds = seeds(&history, &[track("3", "b"), track("4", "c"), video], true);
        assert_eq!(seeds.len(), 3);
        assert!(seeds.contains(&"3".to_string()));
        assert!(seeds.contains(&"4".to_string()));
    }

    #[test]
    fn mixes_radios_without_duplicates() {
        let radios = vec![
            vec![track("s", "a"), track("1", "a"), track("2", "a")],
            vec![track("1", "a"), track("3", "a"), track("4", "b")],
        ];
        let ids: Vec<_> = mix(radios, &["s".into()])
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(ids, ["1", "3", "4"]);
    }
}
