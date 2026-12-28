use std::{collections::HashSet, sync::Arc, time::Duration};

use anyhow::Result;
use futures::future::join_all;
use rustypipe::{
    client::{RustyPipe, RustyPipeQuery},
    model::{AlbumItem, AlbumType, ArtistId, ArtistItem, MusicPlaylistItem, Thumbnail, TrackItem},
    param::{AlbumOrder, Country, Language},
};

use crate::{
    cache::Cache,
    lyrics::Lyrics,
    model::{Card, CardKind, Genre, Link, Shelf, Track, format_count, resize_thumb},
    net, quick,
};

const MAX_TRACKS: usize = 500;
/// YouTubeのプレイリストの上限
const MAX_IMPORT_TRACKS: usize = 5000;

/// YouTubeのURLからプレイリストIDを取り出す
pub fn playlist_id(url: &str) -> Option<String> {
    let url = url.trim();
    let url = if url.contains("://") {
        url.to_string()
    } else {
        format!("https://{url}")
    };
    let url = reqwest::Url::parse(&url).ok()?;
    let host = url.host_str()?;
    let youtube = ["youtube.com", "www.youtube.com", "m.youtube.com"];
    if !youtube.contains(&host) && host != "music.youtube.com" && host != "youtu.be" {
        return None;
    }
    let (_, id) = url.query_pairs().find(|(key, _)| key == "list")?;
    (!id.is_empty()).then(|| id.into_owned())
}

pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub shelves: Vec<Shelf>,
}

#[derive(Clone)]
pub struct Collection {
    pub kind: CardKind,
    pub title: String,
    pub artists: Vec<Link>,
    pub subtitle: String,
    pub description: String,
    pub thumb: String,
    pub tracks: Vec<Track>,
    /// 再生時のキュー。表示している曲と異なる場合のみ入れる
    pub queue: Vec<Track>,
    /// アーティストの全曲プレイリストのID
    pub all_songs: Option<String>,
    pub shelves: Vec<Shelf>,
    /// 全アルバムを未取得の場合のアーティストID
    pub more_albums: Option<String>,
}

impl Collection {
    pub fn playable(&self) -> &[Track] {
        if self.queue.is_empty() {
            &self.tracks
        } else {
            &self.queue
        }
    }
}

#[derive(Clone)]
pub struct Explore {
    pub genres: Vec<Genre>,
    pub shelves: Vec<Shelf>,
}

#[derive(Clone)]
pub struct Home {
    pub quick: Vec<Track>,
    pub shelves: Vec<Shelf>,
}

const PAGE_TTL: Duration = Duration::from_secs(30 * 60);
const COLLECTION_TTL: Duration = Duration::from_secs(10 * 60);

struct Caches {
    home: Cache<(), Home>,
    explore: Cache<(), Explore>,
    genres: Cache<String, Vec<Shelf>>,
    collections: Cache<(CardKind, String), Collection>,
    /// 歌詞は変わらないので期限を設けない
    lyrics: Cache<String, Lyrics>,
}

impl Default for Caches {
    fn default() -> Self {
        Self {
            home: Cache::new(1, PAGE_TTL),
            explore: Cache::new(1, PAGE_TTL),
            genres: Cache::new(20, PAGE_TTL),
            collections: Cache::new(20, COLLECTION_TTL),
            lyrics: Cache::new(50, Duration::MAX),
        }
    }
}

#[derive(Clone)]
pub struct Api {
    client: RustyPipe,
    cache: Arc<Caches>,
}

fn thumb(list: &[Thumbnail]) -> String {
    list.iter()
        .max_by_key(|t| t.width)
        .map(|t| resize_thumb(&t.url, 544))
        .unwrap_or_default()
}

fn links(artists: Vec<ArtistId>) -> Vec<Link> {
    artists
        .into_iter()
        .map(|a| Link {
            id: a.id,
            name: a.name,
        })
        .collect()
}

fn track(t: TrackItem) -> Track {
    Track {
        thumb: thumb(&t.cover),
        id: t.id,
        title: t.name,
        artists: links(t.artists),
        album: t.album.map(|a| Link {
            id: Some(a.id),
            name: a.name,
        }),
        duration: t.duration,
        video: t.track_type.is_video(),
        unavailable: t.unavailable,
    }
}

fn tracks(list: Vec<TrackItem>) -> Vec<Track> {
    list.into_iter().map(track).collect()
}

fn album_card(a: AlbumItem) -> Card {
    Card {
        kind: CardKind::Album,
        thumb: thumb(&a.cover),
        id: a.id,
        title: a.name,
        artists: links(a.artists),
        subtitle: a.year.map(|y| y.to_string()).unwrap_or_default(),
    }
}

fn artist_card(a: ArtistItem) -> Card {
    Card {
        kind: CardKind::Artist,
        thumb: thumb(&a.avatar),
        id: a.id,
        title: a.name,
        artists: Vec::new(),
        subtitle: "アーティスト".into(),
    }
}

fn playlist_card(p: MusicPlaylistItem) -> Card {
    Card {
        kind: CardKind::Playlist,
        thumb: thumb(&p.thumbnail),
        id: p.id,
        title: p.name,
        artists: Vec::new(),
        subtitle: p.channel.map_or("プレイリスト".into(), |c| c.name),
    }
}

fn shelf(title: &str, cards: impl IntoIterator<Item = Card>) -> Option<Shelf> {
    full_shelf(title, cards.into_iter().take(12))
}

fn full_shelf(title: &str, cards: impl IntoIterator<Item = Card>) -> Option<Shelf> {
    let cards: Vec<_> = cards.into_iter().collect();
    (!cards.is_empty()).then(|| Shelf {
        title: title.into(),
        cards,
    })
}

const ALBUMS: &str = "アルバム";
const SINGLES: &str = "シングルとEP";

fn album_shelves(albums: Vec<AlbumItem>) -> [Option<Shelf>; 2] {
    let (albums, singles): (Vec<_>, Vec<_>) = albums
        .into_iter()
        .partition(|a| a.album_type == AlbumType::Album);
    [
        full_shelf(ALBUMS, albums.into_iter().map(album_card)),
        full_shelf(SINGLES, singles.into_iter().map(album_card)),
    ]
}

impl Api {
    pub fn new() -> Result<Self> {
        let dir = dirs::cache_dir().unwrap_or_default().join("aburio");
        std::fs::create_dir_all(&dir)?;
        let client = RustyPipe::builder()
            .storage_dir(dir)
            .no_reporter()
            .lang(Language::Ja)
            .country(Country::Jp)
            .build()?;
        Ok(Self {
            client,
            cache: Default::default(),
        })
    }

    fn q(&self) -> RustyPipeQuery {
        self.client.query()
    }

    pub fn cached_lyrics(&self, video_id: &str) -> Option<Lyrics> {
        self.cache.lyrics.get(&video_id.to_string())
    }

    pub fn clear_lyrics(&self) {
        self.cache.lyrics.clear();
    }

    pub fn clear_home(&self) {
        self.cache.home.clear();
    }

    pub fn clear_cache(&self) {
        self.clear_lyrics();
        self.clear_home();
        self.cache.explore.clear();
        self.cache.genres.clear();
        self.cache.collections.clear();
    }

    pub fn cache_lyrics(&self, video_id: String, lyrics: Lyrics) {
        self.cache.lyrics.insert(video_id, lyrics);
    }

    /// `seeds`はクイックピックの起点にする曲
    pub async fn home(self, seeds: Vec<String>, hide_videos: bool) -> Result<Home> {
        if let Some(home) = self.cache.home.get(&()) {
            return Ok(home);
        }
        net::run(async move {
            let q = self.q();
            // 取得に失敗したラジオは除いて混ぜる
            let radios = join_all(seeds.iter().map(|id| q.music_radio_track(id)));
            let (charts, albums, radios) = tokio::join!(
                q.music_charts(Some(Country::Jp)),
                q.music_new_albums(),
                radios
            );
            let charts = charts?;
            // 一部が失敗した結果は次の表示で取り直す
            let complete = radios.iter().all(Result::is_ok);
            let radios = radios.into_iter().flatten().map(|p| {
                let mut list = tracks(p.items);
                if hide_videos {
                    list.retain(|t| !t.video);
                }
                list
            });
            let mut quick = quick::mix(radios.collect(), &seeds);
            // チャートのプレイリストは動画が中心
            if quick.is_empty()
                && !hide_videos
                && let Some(p) = charts.playlists.first()
            {
                quick = tracks(q.music_playlist(&p.id).await?.tracks.items);
            }
            quick.truncate(10);
            let shelves = [
                shelf("チャート", charts.playlists.into_iter().map(playlist_card))
                    .filter(|_| !hide_videos),
                shelf("新着アルバム", albums?.into_iter().map(album_card)),
                shelf(
                    "人気のアーティスト",
                    charts.artists.into_iter().map(artist_card),
                ),
            ];
            let home = Home {
                quick,
                shelves: shelves.into_iter().flatten().collect(),
            };
            if complete {
                self.cache.home.insert((), home.clone());
            }
            Ok(home)
        })
        .await
    }

    pub async fn explore(self) -> Result<Explore> {
        if let Some(explore) = self.cache.explore.get(&()) {
            return Ok(explore);
        }
        net::run(async move {
            let q = self.q();
            let (genres, albums) = tokio::join!(q.music_genres(), q.music_new_albums());
            let explore = Explore {
                genres: genres?
                    .into_iter()
                    .map(|g| Genre {
                        id: g.id,
                        name: g.name,
                        color: g.color & 0xffffff,
                    })
                    .collect(),
                shelves: shelf("新着アルバム", albums?.into_iter().map(album_card))
                    .into_iter()
                    .collect(),
            };
            self.cache.explore.insert((), explore.clone());
            Ok(explore)
        })
        .await
    }

    pub async fn genre(self, id: String) -> Result<Vec<Shelf>> {
        if let Some(shelves) = self.cache.genres.get(&id) {
            return Ok(shelves);
        }
        net::run(async move {
            let genre = self.q().music_genre(&id).await?;
            let shelves: Vec<_> = genre
                .sections
                .into_iter()
                .filter_map(|s| shelf(&s.name, s.playlists.into_iter().map(playlist_card)))
                .collect();
            self.cache.genres.insert(id, shelves.clone());
            Ok(shelves)
        })
        .await
    }

    pub async fn search(self, query: String) -> Result<SearchResults> {
        net::run(async move {
            let q = self.q();
            let (songs, albums, artists, playlists) = tokio::join!(
                q.music_search_tracks(&query),
                q.music_search_albums(&query),
                q.music_search_artists(&query),
                q.music_search_playlists(&query, false),
            );
            let shelves = [
                shelf(
                    "アーティスト",
                    artists?.items.items.into_iter().map(artist_card),
                ),
                shelf("アルバム", albums?.items.items.into_iter().map(album_card)),
                shelf(
                    "プレイリスト",
                    playlists?.items.items.into_iter().map(playlist_card),
                ),
            ];
            Ok(SearchResults {
                tracks: tracks(songs?.items.items),
                shelves: shelves.into_iter().flatten().collect(),
            })
        })
        .await
    }

    pub async fn collection(self, kind: CardKind, id: String) -> Result<Collection> {
        let key = (kind, id.clone());
        if let Some(collection) = self.cache.collections.get(&key) {
            return Ok(collection);
        }
        net::run(async move {
            let q = self.q();
            // 一部の取得に失敗した結果はキャッシュしない
            let mut complete = true;
            let collection = match kind {
                CardKind::Album => {
                    let a = q.music_album(id).await?;
                    let cover = thumb(&a.cover);
                    let mut list = tracks(a.tracks);
                    for t in &mut list {
                        if t.thumb.is_empty() {
                            t.thumb = cover.clone();
                        }
                    }
                    Collection {
                        kind,
                        title: a.name,
                        artists: links(a.artists),
                        subtitle: a.year.map(|y| y.to_string()).unwrap_or_default(),
                        description: String::new(),
                        thumb: cover,
                        tracks: list,
                        queue: Vec::new(),
                        all_songs: None,
                        more_albums: None,
                        shelves: shelf("他のバージョン", a.variants.into_iter().map(album_card))
                            .into_iter()
                            .collect(),
                    }
                }
                CardKind::Playlist => {
                    let mut p = q.music_playlist(id).await?;
                    p.tracks.extend_limit(&q, MAX_TRACKS).await?;
                    Collection {
                        kind,
                        title: p.name,
                        artists: Vec::new(),
                        subtitle: p.channel.map(|c| c.name).unwrap_or_default(),
                        description: String::new(),
                        thumb: thumb(&p.thumbnail),
                        tracks: tracks(p.tracks.items),
                        queue: Vec::new(),
                        all_songs: None,
                        more_albums: None,
                        shelves: Vec::new(),
                    }
                }
                CardKind::Artist => {
                    // 全アルバムの取得は遅いので、後から`artist_albums`で取得する
                    let a = q.music_artist(id, false).await?;
                    let [albums, singles] = album_shelves(a.albums);
                    let shelves = [
                        albums,
                        singles,
                        shelf("プレイリスト", a.playlists.into_iter().map(playlist_card)),
                        shelf(
                            "似ているアーティスト",
                            a.similar_artists.into_iter().map(artist_card),
                        ),
                    ];
                    let top = tracks(a.tracks);
                    // ページには人気の曲しかないので、全曲のプレイリストをキューに使う
                    let mut queue = Vec::new();
                    let all_songs = a.tracks_playlist_id;
                    if let Some(id) = &all_songs {
                        match q.music_playlist(id).await {
                            Ok(p) => queue = tracks(p.tracks.items),
                            Err(e) => {
                                eprintln!("アーティストの全曲を取得できません: {e:#}");
                                complete = false;
                            }
                        }
                    }
                    // 全曲のプレイリストにはアルバムがないので、人気の曲から引き継ぐ
                    for t in &mut queue {
                        if t.album.is_none()
                            && let Some(found) = top.iter().find(|x| x.id == t.id)
                        {
                            t.album = found.album.clone();
                        }
                    }
                    if !queue.is_empty() {
                        let ids: HashSet<_> = queue.iter().map(|t| t.id.clone()).collect();
                        queue.extend(top.iter().filter(|t| !ids.contains(&t.id)).cloned());
                    }
                    Collection {
                        kind,
                        title: a.name,
                        artists: Vec::new(),
                        subtitle: a
                            .subscriber_count
                            .map(|n| format!("チャンネル登録者{}人", format_count(n)))
                            .unwrap_or_default(),
                        description: a.description.unwrap_or_default(),
                        thumb: thumb(&a.header_image),
                        tracks: top,
                        queue,
                        all_songs,
                        more_albums: Some(a.id),
                        shelves: shelves.into_iter().flatten().collect(),
                    }
                }
            };
            // アーティストは全アルバムの取得後にキャッシュする
            if complete && collection.more_albums.is_none() {
                self.cache.collections.insert(key, collection.clone());
            }
            Ok(collection)
        })
        .await
    }

    /// アルバムの棚を全件に差し替える。`id`はキャッシュのキー
    pub async fn artist_albums(self, id: String, mut artist: Collection) -> Result<Collection> {
        net::run(async move {
            let Some(artist_id) = artist.more_albums.take() else {
                return Ok(artist);
            };
            let order = Some(AlbumOrder::Recency);
            let albums = self
                .q()
                .music_artist_albums(&artist_id, None, order)
                .await?;
            let albums = album_shelves(albums);
            artist
                .shelves
                .retain(|s| s.title != ALBUMS && s.title != SINGLES);
            artist.shelves.splice(0..0, albums.into_iter().flatten());
            // 全曲の取得に失敗した結果はキャッシュしない
            if artist.all_songs.is_none() || !artist.queue.is_empty() {
                let key = (CardKind::Artist, id);
                self.cache.collections.insert(key, artist.clone());
            }
            Ok(artist)
        })
        .await
    }

    /// インポートするプレイリストの名前と曲
    pub async fn playlist_tracks(self, id: String) -> Result<(String, Vec<Track>)> {
        net::run(async move {
            let q = self.q();
            let mut p = q.music_playlist(id).await?;
            p.tracks.extend_limit(&q, MAX_IMPORT_TRACKS).await?;
            Ok((p.name, tracks(p.tracks.items)))
        })
        .await
    }

    pub async fn radio(self, seed: Track, hide_videos: bool) -> Result<Vec<Track>> {
        net::run(async move {
            let q = self.q();
            let mut list = tracks(q.music_radio_track(&seed.id).await?.items);
            if !hide_videos {
                return Ok(list);
            }
            list.retain(|t| !t.video);
            // 動画のラジオは動画だけになるので、同じ曲の音源を起点にし直す
            if list.is_empty() {
                let query = format!("{} {}", seed.title, seed.artist_names());
                let songs = q.music_search_tracks(query).await?.items.items;
                if let Some(song) = songs.first() {
                    list = tracks(q.music_radio_track(&song.id).await?.items);
                    list.retain(|t| !t.video && t.id != song.id);
                }
            }
            Ok(list)
        })
        .await
    }

    pub async fn lyrics(self, video_id: String) -> Result<Option<String>> {
        net::run(async move {
            let q = self.q();
            Ok(match q.music_details(video_id).await?.lyrics_id {
                Some(id) => Some(q.music_lyrics(id).await?.body),
                None => None,
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::playlist_id;

    #[test]
    fn extracts_playlist_ids() {
        for url in [
            "https://www.youtube.com/playlist?list=PLabc",
            "https://music.youtube.com/playlist?list=PLabc&si=x",
            "youtube.com/watch?v=xyz&list=PLabc",
            " https://youtu.be/xyz?list=PLabc ",
        ] {
            assert_eq!(playlist_id(url).as_deref(), Some("PLabc"), "{url}");
        }
        assert_eq!(playlist_id("https://www.youtube.com/watch?v=xyz"), None);
        assert_eq!(playlist_id("https://example.com/playlist?list=PLabc"), None);
        assert_eq!(playlist_id("PLabc"), None);
    }
}
