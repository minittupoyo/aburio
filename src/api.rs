use anyhow::Result;
use futures::future::join_all;
use rustypipe::{
    client::{RustyPipe, RustyPipeQuery},
    model::{AlbumItem, AlbumType, ArtistItem, MusicPlaylistItem, Thumbnail, TrackItem},
    param::{Country, Language},
};

use crate::{
    model::{Card, CardKind, Genre, Link, Shelf, Track, format_count, resize_thumb},
    net, quick,
};

const MAX_TRACKS: usize = 500;

pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub shelves: Vec<Shelf>,
}

pub struct Collection {
    pub kind: CardKind,
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub thumb: String,
    pub tracks: Vec<Track>,
    pub shelves: Vec<Shelf>,
}

pub struct Explore {
    pub genres: Vec<Genre>,
    pub shelves: Vec<Shelf>,
}

pub struct Home {
    pub quick: Vec<Track>,
    pub shelves: Vec<Shelf>,
}

#[derive(Clone)]
pub struct Api(RustyPipe);

fn thumb(list: &[Thumbnail]) -> String {
    list.iter()
        .max_by_key(|t| t.width)
        .map(|t| resize_thumb(&t.url, 544))
        .unwrap_or_default()
}

fn track(t: TrackItem) -> Track {
    Track {
        thumb: thumb(&t.cover),
        id: t.id,
        title: t.name,
        artists: t
            .artists
            .into_iter()
            .map(|a| Link {
                id: a.id,
                name: a.name,
            })
            .collect(),
        album: t.album.map(|a| Link {
            id: Some(a.id),
            name: a.name,
        }),
        duration: t.duration,
    }
}

fn tracks(list: Vec<TrackItem>) -> Vec<Track> {
    list.into_iter().map(track).collect()
}

fn album_card(a: AlbumItem) -> Card {
    let mut subtitle: Vec<_> = a.artists.iter().map(|a| a.name.clone()).collect();
    subtitle.extend(a.year.map(|y| y.to_string()));
    Card {
        kind: CardKind::Album,
        thumb: thumb(&a.cover),
        id: a.id,
        title: a.name,
        subtitle: subtitle.join(" • "),
    }
}

fn artist_card(a: ArtistItem) -> Card {
    Card {
        kind: CardKind::Artist,
        thumb: thumb(&a.avatar),
        id: a.id,
        title: a.name,
        subtitle: "アーティスト".into(),
    }
}

fn playlist_card(p: MusicPlaylistItem) -> Card {
    Card {
        kind: CardKind::Playlist,
        thumb: thumb(&p.thumbnail),
        id: p.id,
        title: p.name,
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
        Ok(Self(client))
    }

    fn q(&self) -> RustyPipeQuery {
        self.0.query()
    }

    /// `seeds`はクイックピックの起点にする曲
    pub async fn home(self, seeds: Vec<String>) -> Result<Home> {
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
            let radios = radios.into_iter().flatten().map(|p| tracks(p.items));
            let mut quick = quick::mix(radios.collect(), &seeds);
            if quick.is_empty()
                && let Some(p) = charts.playlists.first()
            {
                quick = tracks(q.music_playlist(&p.id).await?.tracks.items);
            }
            quick.truncate(10);
            let shelves = [
                shelf("チャート", charts.playlists.into_iter().map(playlist_card)),
                shelf("新着アルバム", albums?.into_iter().map(album_card)),
                shelf(
                    "人気のアーティスト",
                    charts.artists.into_iter().map(artist_card),
                ),
            ];
            Ok(Home {
                quick,
                shelves: shelves.into_iter().flatten().collect(),
            })
        })
        .await
    }

    pub async fn explore(self) -> Result<Explore> {
        net::run(async move {
            let q = self.q();
            let (genres, albums) = tokio::join!(q.music_genres(), q.music_new_albums());
            Ok(Explore {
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
            })
        })
        .await
    }

    pub async fn genre(self, id: String) -> Result<Vec<Shelf>> {
        net::run(async move {
            let genre = self.q().music_genre(id).await?;
            Ok(genre
                .sections
                .into_iter()
                .filter_map(|s| shelf(&s.name, s.playlists.into_iter().map(playlist_card)))
                .collect())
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
        net::run(async move {
            let q = self.q();
            Ok(match kind {
                CardKind::Album => {
                    let a = q.music_album(id).await?;
                    let cover = thumb(&a.cover);
                    let mut list = tracks(a.tracks);
                    for t in &mut list {
                        if t.thumb.is_empty() {
                            t.thumb = cover.clone();
                        }
                    }
                    let mut subtitle: Vec<_> = a.artists.into_iter().map(|a| a.name).collect();
                    subtitle.extend(a.year.map(|y| y.to_string()));
                    Collection {
                        kind,
                        title: a.name,
                        subtitle: subtitle.join(" • "),
                        description: String::new(),
                        thumb: cover,
                        tracks: list,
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
                        subtitle: p.channel.map(|c| c.name).unwrap_or_default(),
                        description: String::new(),
                        thumb: thumb(&p.thumbnail),
                        tracks: tracks(p.tracks.items),
                        shelves: Vec::new(),
                    }
                }
                CardKind::Artist => {
                    let a = q.music_artist(id, true).await?;
                    let (albums, singles): (Vec<_>, Vec<_>) = a
                        .albums
                        .into_iter()
                        .partition(|a| a.album_type == AlbumType::Album);
                    let shelves = [
                        full_shelf("アルバム", albums.into_iter().map(album_card)),
                        full_shelf("シングルとEP", singles.into_iter().map(album_card)),
                        shelf("プレイリスト", a.playlists.into_iter().map(playlist_card)),
                        shelf(
                            "似ているアーティスト",
                            a.similar_artists.into_iter().map(artist_card),
                        ),
                    ];
                    Collection {
                        kind,
                        title: a.name,
                        subtitle: a
                            .subscriber_count
                            .map(|n| format!("チャンネル登録者{}人", format_count(n)))
                            .unwrap_or_default(),
                        description: a.description.unwrap_or_default(),
                        thumb: thumb(&a.header_image),
                        tracks: tracks(a.tracks),
                        shelves: shelves.into_iter().flatten().collect(),
                    }
                }
            })
        })
        .await
    }

    pub async fn radio(self, video_id: String) -> Result<Vec<Track>> {
        net::run(async move { Ok(tracks(self.q().music_radio_track(video_id).await?.items)) }).await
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
