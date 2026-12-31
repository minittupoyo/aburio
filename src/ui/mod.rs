//! アプリの状態と操作

mod components;
mod image_cache;
mod menu;
mod now_playing;
mod pages;
mod player_bar;
mod playlist;
mod scroll;
mod settings;
mod titlebar;
mod updater;

pub use titlebar::CUSTOM_TITLEBAR;

use components::{Enter, FocusReveal};
use scroll::SmoothScroll;

use std::{
    cell::Cell,
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant, UNIX_EPOCH},
};

use futures::{StreamExt, channel::mpsc};
use gpui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, Focusable, KeyDownEvent, Pixels,
    ScrollHandle, SharedString, Size, Task, Window, WindowAppearance, div, point, prelude::*, px,
};

use souvlaki::{MediaControlEvent, SeekDirection};

use crate::{
    api::{Api, Collection, Explore, Home, SearchResults},
    input::{Submitted, TextInput},
    library::{Appearance, Library, listen_threshold},
    listenbrainz,
    lyrics::{self, Lyrics},
    media::{self, Media},
    model::{CardKind, Shelf, Track, playable_from},
    net,
    player::{self, Player},
    queue::Queue,
    quick,
    theme::{self, DEFAULT_SEED, Theme, Type, TypeScale},
    tools, update,
};

/// 戻る用に保持するページ数
const MAX_PAGES: usize = 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Home,
    Explore,
    Library,
    Search(String),
    Genre(String, String),
    Collection(CardKind, String),
    /// 全曲プレイリストのIDとアーティスト名
    ArtistSongs(String, String),
    Playlist(u64),
    Settings,
}

pub enum Content {
    Loading,
    Error(String),
    Home(Home),
    Explore(Explore),
    Library,
    Search(SearchResults),
    Genre(Vec<Shelf>),
    Collection(Box<Collection>),
    Playlist(u64),
    Settings,
}

fn collection_content(mut c: Collection, hide_videos: bool) -> Content {
    if hide_videos {
        c.tracks.retain(|t| !t.video);
        c.queue.retain(|t| !t.video);
    }
    Content::Collection(Box::new(c))
}

const UNAVAILABLE: &str = "この曲は再生できません(Premium限定など)";

pub struct Page {
    id: u64,
    pub route: Route,
    pub content: Content,
    pub scroll: SmoothScroll,
    /// 概要を全文表示しているか
    pub expanded: bool,
    /// 開閉の動きに使う概要の高さ。閉じた状態と全文の順
    pub description_heights: Rc<[Cell<Pixels>; 2]>,
    /// 横スクロールする棚ごとの状態。キーは見出し
    pub shelf_scrolls: RefCell<HashMap<String, ShelfScroll>>,
    /// 曲の一覧ごとの、スクロールしていないときの上端
    pub list_tops: RefCell<HashMap<&'static str, Rc<Cell<Option<Pixels>>>>>,
}

#[derive(Default)]
pub struct ShelfScroll {
    pub handle: ScrollHandle,
    /// ボタン操作で向かっている横位置
    pub target: Option<Pixels>,
    frame: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Panel {
    Queue,
    Lyrics,
}

/// 曲IDと取得済みまたは取得中の音声
struct Prefetch {
    id: String,
    task: Task<anyhow::Result<Arc<[u8]>>>,
}

pub struct Root {
    api: Api,
    pub theme: Theme,
    pub focus: FocusHandle,
    /// 開いているダイアログかメニュー
    overlay_focus: FocusHandle,
    /// ダイアログかメニューを閉じたあとに戻す先
    return_focus: Option<FocusHandle>,
    page_focus: FocusHandle,
    panel_focus: FocusHandle,
    targets_focus: FocusHandle,
    seek_focus: FocusHandle,
    volume_focus: FocusHandle,
    targets_scroll: SmoothScroll,
    seed: u32,
    system_dark: bool,
    motion: Enter,
    /// 下部のプレイヤーと再生中画面のジャケットの位置
    bar_artwork: Rc<Cell<Option<Bounds<Pixels>>>>,
    now_artwork: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub input: Entity<TextInput>,
    /// プレイリスト名の入力欄
    name_input: Entity<TextInput>,
    dialog: Option<playlist::Dialog>,
    menu: Option<menu::ContextMenu>,
    /// 閉じるアニメーション中も描画するため、最後に開いたものを持つ
    dialog_shown: Option<playlist::Dialog>,
    menu_shown: Option<menu::ContextMenu>,
    /// ダイアログを開いたときのプレイリストの数
    targets_len: usize,
    overlay_task: Task<()>,
    images: Entity<image_cache::LruImageCache>,
    pub pages: Vec<Page>,
    pub queue: Queue,
    pub library: Library,
    player: Player,
    media: Option<Media>,
    /// 再生中の音声。同じ曲の再生し直しに使う
    audio: Option<(String, Arc<[u8]>)>,
    prefetch: Option<Prefetch>,
    pub panel: Option<Panel>,
    /// 閉じるアニメーション中も描画するため、最後に開いたパネルを持つ
    pub panel_shown: Option<Panel>,
    /// 再生中画面を表示しているか
    now_playing: bool,
    /// 再生中画面で選んでいるタブ
    now_tab: Panel,
    pub lyrics: Lyrics,
    lyrics_id: String,
    pub lyrics_scroll: SmoothScroll,
    pub queue_scroll: SmoothScroll,
    /// 手動でスクロールした時刻。しばらく自動追従を止める
    pub lyrics_hold: Option<Instant>,
    lyrics_frame: Option<Instant>,
    pub position: f64,
    pub duration: f64,
    /// 現在の曲を実際に再生した秒数
    listened: f64,
    /// 現在の曲を聞き始めたUNIX時刻
    started_at: u64,
    /// ドラッグ中のシーク位置(0..1)
    pub seeking: Option<f32>,
    pub resolving: bool,
    pub muted: bool,
    pub phase: f32,
    /// 棚と曲の一覧で描画する範囲の計算に使う
    viewport: Size<Pixels>,
    /// 下線を引くアーティスト名。並びのキーと何番目か
    hovered_artist: Option<(SharedString, usize)>,
    pub message: Option<String>,
    pub message_visible: bool,
    pub progress_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub volume_bounds: Rc<Cell<Bounds<Pixels>>>,
    failures: usize,
    next_page_id: u64,
    load_task: Task<()>,
    radio_task: Task<()>,
    lyrics_task: Task<()>,
    color_task: Task<()>,
    message_task: Task<()>,
    update: updater::State,
}

impl Focusable for Root {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// 不透明度のばねが収まるまでの時間
const OVERLAY_EXIT: Duration = Duration::from_millis(200);

fn is_dark_window(window: &Window) -> bool {
    matches!(
        window.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

fn is_dark(appearance: Appearance, system: bool) -> bool {
    match appearance {
        Appearance::System => system,
        Appearance::Light => false,
        Appearance::Dark => true,
    }
}

impl Root {
    pub fn new(api: Api, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (sender, mut events) = mpsc::unbounded();
        let media = Media::new(window, sender);
        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = events.next().await {
                let handled = this.update_in(cx, |this, window, cx| {
                    this.on_media_event(event, window, cx)
                });
                if handled.is_err() {
                    break;
                }
            }
        })
        .detach();
        let input = cx.new(|cx| TextInput::new("曲、アーティスト、アルバムを検索", cx));
        // 入力の有無でクリアボタンを出し分ける
        cx.observe(&input, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&input, |this, _, event: &Submitted, cx| {
            this.navigate(Route::Search(event.0.clone()), cx);
        })
        .detach();
        let name_input = cx.new(|cx| TextInput::new("新しいプレイリストの名前", cx));
        cx.subscribe_in(
            &name_input,
            window,
            |this, _, event: &Submitted, window, cx| {
                this.submit_name(event.0.clone(), window, cx);
            },
        )
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        let focus = cx.focus_handle();
        cx.set_global(components::DefaultFocus(focus.clone()));
        // フォーカス中の部品が消えてもキー操作を受け取る
        cx.on_focus_lost(window, |this, window, cx| window.focus(&this.focus, cx))
            .detach();
        let system_dark = is_dark_window(window);
        cx.observe_window_appearance(window, |this, window, cx| {
            this.system_dark = is_dark_window(window);
            this.set_seed(this.seed, cx);
        })
        .detach();
        let library = Library::load();
        cx.set_reduce_motion(library.settings.reduce_motion);
        let mut player = Player::new();
        player.set_volume(library.volume);
        // 初回再生を待たせないように先に導入しておく
        cx.spawn(async move |this, cx| {
            if let Err(e) = tools::ensure(false).await {
                let _ = this.update(cx, |this, cx| this.notify_message(format!("{e:#}"), cx));
            }
        })
        .detach();
        let mut this = Self {
            api,
            theme: Theme::from_seed(
                DEFAULT_SEED,
                is_dark(library.settings.appearance, system_dark),
            ),
            focus: focus.clone(),
            overlay_focus: cx.focus_handle(),
            return_focus: None,
            page_focus: cx.focus_handle(),
            panel_focus: cx.focus_handle(),
            targets_focus: cx.focus_handle(),
            seek_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            volume_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            targets_scroll: Default::default(),
            seed: DEFAULT_SEED,
            system_dark,
            motion: Enter::Fade,
            bar_artwork: Default::default(),
            now_artwork: Default::default(),
            input,
            name_input,
            dialog: None,
            menu: None,
            dialog_shown: None,
            menu_shown: None,
            targets_len: 0,
            overlay_task: Task::ready(()),
            images: cx.new(|_| Default::default()),
            pages: Vec::new(),
            queue: Queue::default(),
            library,
            player,
            media,
            audio: None,
            prefetch: None,
            panel: None,
            panel_shown: None,
            now_playing: false,
            now_tab: Panel::Queue,
            lyrics: Lyrics::Missing,
            lyrics_id: String::new(),
            lyrics_scroll: Default::default(),
            queue_scroll: Default::default(),
            lyrics_hold: None,
            lyrics_frame: None,
            position: 0.,
            duration: 0.,
            listened: 0.,
            started_at: 0,
            seeking: None,
            resolving: false,
            muted: false,
            phase: 0.,
            viewport: window.viewport_size(),
            hovered_artist: None,
            message: None,
            message_visible: false,
            progress_bounds: Default::default(),
            volume_bounds: Default::default(),
            failures: 0,
            next_page_id: 0,
            load_task: Task::ready(()),
            radio_task: Task::ready(()),
            lyrics_task: Task::ready(()),
            color_task: Task::ready(()),
            message_task: Task::ready(()),
            update: Default::default(),
        };
        this.show_root(Route::Home, cx);
        update::clean_up();
        if this.library.settings.check_updates {
            this.check_update(false, cx);
        }
        this
    }

    /// 配色を作り直す
    fn set_seed(&mut self, seed: u32, cx: &mut Context<Self>) {
        self.seed = seed;
        let dark = is_dark(self.library.settings.appearance, self.system_dark);
        self.theme = Theme::from_seed(seed, dark);
        cx.notify();
    }

    pub fn page(&self) -> &Page {
        self.pages.last().expect("常に1ページ以上ある")
    }

    /// ナビゲーションレールからの移動は履歴を消す
    pub fn show_root(&mut self, route: Route, cx: &mut Context<Self>) {
        self.pages.clear();
        self.navigate(route, cx);
        self.motion = Enter::Fade;
    }

    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.now_playing {
            self.close_now_playing(cx);
        }
        if self.pages.last().is_some_and(|p| p.route == route) {
            return;
        }
        // 先頭はナビゲーションレールの選択に使うので残す
        if self.pages.len() >= MAX_PAGES {
            self.pages.remove(1);
        }
        self.motion = Enter::Forward;
        self.next_page_id += 1;
        self.pages.push(Page {
            id: self.next_page_id,
            route,
            content: Content::Loading,
            scroll: Default::default(),
            expanded: false,
            description_heights: Default::default(),
            shelf_scrolls: Default::default(),
            list_tops: Default::default(),
        });
        self.load_page(cx);
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.now_playing {
            self.close_now_playing(cx);
        } else if self.pages.len() > 1 {
            self.pages.pop();
            self.motion = Enter::Backward;
            cx.notify();
        }
    }

    pub fn load_page(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.pages.last_mut() else {
            return;
        };
        let (id, route) = (page.id, page.route.clone());
        page.content = Content::Loading;
        // ローカルのページは通信しない
        let local = match route {
            Route::Library => Some(Content::Library),
            Route::Playlist(id) => Some(Content::Playlist(id)),
            Route::Settings => Some(Content::Settings),
            _ => None,
        };
        if let Some(content) = local {
            page.content = content;
            cx.notify();
            return;
        }
        if route == Route::Home && self.library.settings.reshuffle_home {
            self.api.clear_home();
        }
        let api = self.api.clone();
        let hide_videos = self.library.settings.hide_videos;
        let seeds = quick::seeds(&self.library.history, &self.library.likes, hide_videos);
        cx.spawn(async move |this, cx| {
            let content = match route {
                Route::Home => api.home(seeds, hide_videos).await.map(Content::Home),
                Route::Explore => api.explore().await.map(Content::Explore),
                Route::Search(q) => api.search(q).await.map(|mut results| {
                    if hide_videos {
                        results.tracks.retain(|t| !t.video);
                    }
                    Content::Search(results)
                }),
                Route::Genre(id, _) => api.genre(id).await.map(Content::Genre),
                Route::Collection(kind, key) => {
                    match api.clone().collection(kind, key.clone()).await {
                        Ok(c) => {
                            let pending = c.more_albums.is_some().then(|| c.clone());
                            if let Some(pending) = pending {
                                // 取得できた分を先に表示する
                                let content = collection_content(c, hide_videos);
                                let _ =
                                    this.update(cx, |this, cx| this.set_content(id, content, cx));
                                match api.artist_albums(key, pending).await {
                                    Ok(full) => Ok(collection_content(full, hide_videos)),
                                    Err(e) => {
                                        eprintln!("アルバムをすべて取得できません: {e:#}");
                                        return;
                                    }
                                }
                            } else {
                                Ok(collection_content(c, hide_videos))
                            }
                        }
                        Err(e) => Err(e),
                    }
                }
                Route::ArtistSongs(id, name) => {
                    api.collection(CardKind::Playlist, id).await.map(|mut c| {
                        c.title = format!("{name}の曲");
                        collection_content(c, hide_videos)
                    })
                }
                Route::Library | Route::Playlist(_) | Route::Settings => unreachable!(),
            };
            let content = content.unwrap_or_else(|e| Content::Error(format!("{e:#}")));
            let _ = this.update(cx, |this, cx| this.set_content(id, content, cx));
        })
        .detach();
        cx.notify();
    }

    fn set_content(&mut self, id: u64, content: Content, cx: &mut Context<Self>) {
        if self.page().id == id {
            self.motion = Enter::Fade;
        }
        if let Some(page) = self.pages.iter_mut().find(|p| p.id == id) {
            page.content = content;
            cx.notify();
        }
    }

    pub fn notify_message(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.message = Some(message.into());
        self.message_visible = true;
        self.message_task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |this, cx| {
                this.message_visible = false;
                cx.notify();
            });
        });
        cx.notify();
    }

    pub fn play_tracks(&mut self, tracks: Vec<Track>, index: usize, cx: &mut Context<Self>) {
        let (tracks, index) = playable_from(tracks, index);
        if tracks.is_empty() {
            self.notify_message(UNAVAILABLE, cx);
            return;
        }
        self.failures = 0;
        self.queue.replace(tracks, index);
        self.radio_task = Task::ready(());
        self.start_current(cx);
    }

    /// 再生中でなければそのまま再生する
    pub fn enqueue(&mut self, track: Track, cx: &mut Context<Self>) {
        if track.unavailable {
            self.notify_message(UNAVAILABLE, cx);
        } else if self.queue.tracks.is_empty() {
            self.play_tracks(vec![track], 0, cx);
        } else {
            self.queue.play_next(track);
            self.notify_message("次に再生します", cx);
        }
    }

    pub fn append_to_queue(&mut self, track: Track, cx: &mut Context<Self>) {
        if track.unavailable {
            self.notify_message(UNAVAILABLE, cx);
        } else if self.queue.tracks.is_empty() {
            self.play_tracks(vec![track], 0, cx);
        } else if self.queue.tracks.iter().any(|t| t.id == track.id) {
            self.notify_message("キューに追加済みです", cx);
        } else {
            self.queue.append([track]);
            self.notify_message("キューに追加しました", cx);
        }
    }

    pub fn start_current(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.queue.current().cloned() else {
            return;
        };
        self.player.stop();
        self.position = 0.;
        self.listened = 0.;
        self.duration = track.duration.map_or(0., f64::from);
        self.seeking = None;
        self.resolving = true;
        let id = track.id.clone();
        let cached = self.audio.clone().filter(|(cached, _)| *cached == id);
        let prefetched = self.prefetch.take().filter(|p| p.id == id);
        self.load_task = cx.spawn(async move |this, cx| {
            let data = match (cached, prefetched) {
                (Some((_, data)), _) => Ok(data),
                (None, Some(prefetch)) => match prefetch.task.await {
                    Ok(data) => Ok(data),
                    // 先読みに失敗していたら取り直す
                    Err(_) => player::fetch(id.clone()).await,
                },
                (None, None) => player::fetch(id.clone()).await,
            };
            let _ = this.update(cx, |this, cx| {
                this.resolving = false;
                let result = data.and_then(|data| {
                    this.audio = Some((id, data.clone()));
                    this.player.load(data)
                });
                if let Err(e) = result {
                    this.playback_failed(format!("{e:#}"), cx);
                }
                // 歌詞の照合には実際の長さを使う
                if let Some(duration) = this.player.duration() {
                    this.duration = duration;
                }
                this.load_lyrics(cx);
                cx.notify();
            });
        });
        self.update_color(&track, cx);
        self.load_lyrics(cx);
        self.extend_queue(cx);
        cx.notify();
    }

    /// 次の曲を裏で取得する。キューの変更で次の曲が変われば取り直す
    fn prefetch_upcoming(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.queue.upcoming() else {
            return;
        };
        let id = &track.id;
        let ready = self.prefetch.as_ref().is_some_and(|p| p.id == *id)
            || self.audio.as_ref().is_some_and(|(cached, _)| cached == id);
        if ready {
            return;
        }
        let id = id.clone();
        self.prefetch = Some(Prefetch {
            task: cx.background_spawn(player::fetch(id.clone())),
            id,
        });
    }

    fn playback_failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.notify_message(format!("再生できません: {error}"), cx);
        self.failures += 1;
        // 連続で失敗する場合は飛ばし続けない
        if self.failures < 3 && self.queue.advance(false) {
            self.start_current(cx);
        }
    }

    /// キューの残りが少なければラジオで補充する
    fn extend_queue(&mut self, cx: &mut Context<Self>) {
        if !self.library.settings.radio {
            return;
        }
        if self.queue.tracks.len() > self.queue.index + 2 {
            return;
        }
        let Some(seed) = self.queue.current().cloned() else {
            return;
        };
        let api = self.api.clone();
        let hide_videos = self.library.settings.hide_videos;
        self.radio_task = cx.spawn(async move |this, cx| {
            let tracks = api.radio(seed, hide_videos).await;
            let _ = this.update(cx, |this, cx| {
                match tracks {
                    Ok(tracks) => this.queue.append(tracks),
                    Err(e) => this.notify_message(format!("ラジオを取得できません: {e:#}"), cx),
                }
                cx.notify();
            });
        });
    }

    fn update_color(&mut self, track: &Track, cx: &mut Context<Self>) {
        let url = crate::model::resize_thumb(&track.thumb, 120);
        if url.is_empty() || !self.library.settings.artwork_color {
            return;
        }
        self.color_task = cx.spawn(async move |this, cx| {
            let seed = net::run(async move {
                let bytes = reqwest::get(url).await?.error_for_status()?.bytes().await?;
                Ok(theme::seed_from_image(&bytes))
            })
            .await;
            if let Ok(Some(seed)) = seed {
                let _ = this.update(cx, |this, cx| {
                    this.set_seed(seed, cx);
                });
            }
        });
    }

    pub fn toggle_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if self.now_playing {
            self.now_tab = panel;
        } else {
            self.panel = (self.panel != Some(panel)).then_some(panel);
            self.panel_shown = self.panel.or(self.panel_shown);
        }
        self.load_lyrics(cx);
        cx.notify();
    }

    /// 画面に出ているキューか歌詞
    pub fn visible_panel(&self) -> Option<Panel> {
        if self.now_playing {
            Some(self.now_tab)
        } else {
            self.panel
        }
    }

    pub fn load_lyrics(&mut self, cx: &mut Context<Self>) {
        let track = self.queue.current().cloned();
        let id = track.as_ref().map(|t| t.id.clone()).unwrap_or_default();
        if self.visible_panel() != Some(Panel::Lyrics) || id == self.lyrics_id {
            return;
        }
        self.lyrics_scroll = Default::default();
        self.lyrics_hold = None;
        // 読み込み中は長さが確定していないので、完了後に取得する
        if self.resolving {
            self.lyrics = Lyrics::Loading;
            self.lyrics_id.clear();
            self.lyrics_task = Task::ready(());
            return;
        }
        self.lyrics_id = id;
        let Some(track) = track else {
            self.lyrics = Lyrics::Missing;
            return;
        };
        self.lyrics = Lyrics::Loading;
        let fetch = lyrics::fetch(
            self.api.clone(),
            track,
            self.duration,
            self.library.settings.lrclib,
        );
        self.lyrics_task = cx.spawn(async move |this, cx| {
            let result = fetch.await;
            let _ = this.update(cx, |this, cx| {
                this.lyrics = result.unwrap_or_else(|e| {
                    this.lyrics_id.clear();
                    eprintln!("歌詞を取得できません: {e:#}");
                    Lyrics::Missing
                });
                cx.notify();
            });
        });
    }

    /// 現在の行が表示域の上から1/3付近に来るスクロール位置との差
    fn lyrics_distance(&self) -> Option<Pixels> {
        let held = self
            .lyrics_hold
            .is_some_and(|at| at.elapsed() < Duration::from_secs(4));
        let Lyrics::Synced(lines) = &self.lyrics else {
            return None;
        };
        if held || self.visible_panel() != Some(Panel::Lyrics) {
            return None;
        }
        let ix = lyrics::current_lines(lines, self.position).start;
        let scroll = &self.lyrics_scroll.handle;
        let item = scroll.bounds_for_item(ix)?;
        let view = scroll.bounds();
        let max = scroll.max_offset().y.max(px(0.));
        let target = (view.top() + view.size.height * 0.33 - item.top())
            .min(px(0.))
            .max(-max);
        let distance = target - scroll.offset().y;
        (distance.abs() > px(0.5)).then_some(distance)
    }

    /// ディスプレイのリフレッシュレートに合わせて毎フレーム寄せる
    fn follow_lyrics(&mut self, window: &mut Window, cx: &App) {
        let Some(distance) = self.lyrics_distance() else {
            self.lyrics_frame = None;
            return;
        };
        let now = Instant::now();
        let elapsed = self
            .lyrics_frame
            .replace(now)
            .map_or(0.007, |last| (now - last).as_secs_f32().min(0.033));
        let offset = self.lyrics_scroll.handle.offset();
        let step = if cx.reduce_motion() {
            distance
        } else {
            distance * (1. - (-6. * elapsed).exp())
        };
        self.lyrics_scroll
            .handle
            .set_offset(point(offset.x, offset.y + step));
        window.request_animation_frame();
    }

    fn follow_shelves(&mut self, window: &mut Window, cx: &App) {
        let Some(page) = self.pages.last() else {
            return;
        };
        for shelf in page.shelf_scrolls.borrow_mut().values_mut() {
            let Some(target) = shelf.target else {
                shelf.frame = None;
                continue;
            };
            let now = Instant::now();
            let elapsed = shelf
                .frame
                .replace(now)
                .map_or(0.007, |last| (now - last).as_secs_f32().min(0.033));
            let offset = shelf.handle.offset();
            let distance = target - offset.x;
            let x = if distance.abs() > px(0.5) && !cx.reduce_motion() {
                window.request_animation_frame();
                offset.x + distance * (1. - (-12. * elapsed).exp())
            } else {
                shelf.target = None;
                target
            };
            shelf.handle.set_offset(point(x, offset.y));
        }
    }

    pub fn is_playing(&self) -> bool {
        self.player.playing
    }

    pub fn is_busy(&self) -> bool {
        self.resolving
    }

    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        if self.resolving {
            return;
        }
        if self.player.loaded() {
            self.player.set_playing(!self.player.playing);
        } else {
            // 再生終了後やエラー後は読み込み直す
            self.start_current(cx);
        }
        cx.notify();
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        self.failures = 0;
        if self.queue.advance(false) {
            self.start_current(cx);
        }
    }

    pub fn previous(&mut self, cx: &mut Context<Self>) {
        self.failures = 0;
        if self.position > 3. || !self.queue.back() {
            self.seek_to(0., cx);
        } else {
            self.start_current(cx);
        }
    }

    pub fn seek_to(&mut self, secs: f64, cx: &mut Context<Self>) {
        if self.player.loaded() {
            self.player.seek(secs);
            self.position = secs;
            cx.notify();
        }
    }

    pub fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        self.library.volume = volume.clamp(0., 1.);
        self.muted = false;
        self.player.set_volume(self.library.volume);
        cx.notify();
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        self.player
            .set_volume(if self.muted { 0. } else { self.library.volume });
        cx.notify();
    }

    fn on_media_event(
        &mut self,
        event: MediaControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let signed = |direction, secs: f64| match direction {
            SeekDirection::Forward => secs,
            SeekDirection::Backward => -secs,
        };
        match event {
            MediaControlEvent::Toggle => self.toggle_play(cx),
            MediaControlEvent::Play if !self.is_playing() => self.toggle_play(cx),
            MediaControlEvent::Pause | MediaControlEvent::Stop if self.is_playing() => {
                self.toggle_play(cx)
            }
            MediaControlEvent::Next => self.next(cx),
            MediaControlEvent::Previous => self.previous(cx),
            MediaControlEvent::Seek(direction) => {
                self.seek_to((self.position + signed(direction, 5.)).max(0.), cx)
            }
            MediaControlEvent::SeekBy(direction, by) => self.seek_to(
                (self.position + signed(direction, by.as_secs_f64())).max(0.),
                cx,
            ),
            MediaControlEvent::SetPosition(to) => self.seek_to(to.0.as_secs_f64(), cx),
            MediaControlEvent::SetVolume(volume) => {
                self.set_volume(volume as f32, cx);
                self.library.save();
            }
            MediaControlEvent::Raise => window.activate_window(),
            MediaControlEvent::Quit => cx.quit(),
            _ => {}
        }
    }

    fn sync_media(&mut self) {
        let Some(media) = &mut self.media else {
            return;
        };
        let track = self.queue.current();
        // 読み込み中は`playing`がfalseなので一時停止になる
        let state = if track.is_none() {
            media::State::Stopped
        } else if self.player.playing {
            media::State::Playing
        } else {
            media::State::Paused
        };
        media.update(track, state, self.position, self.duration);
        media.set_volume(self.library.volume);
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.sync_media();
        if self.player.take_ended() {
            self.position = 0.;
            if self.queue.advance(true) {
                self.start_current(cx);
            }
            cx.notify();
        }
        if !self.player.loaded() {
            return;
        }
        self.prefetch_upcoming(cx);
        if self.player.playing {
            self.failures = 0;
            if !cx.reduce_motion() {
                self.phase = (self.phase + 0.18) % std::f32::consts::TAU;
            }
            cx.notify();
        }
        if let Some(duration) = self.player.duration() {
            self.duration = duration;
        }
        if let Some(position) = self.player.position() {
            self.count_listened(position - self.position, cx);
            self.position = position;
        }
        // 停止中もスクロールを始められるように再描画する
        if self.lyrics_distance().is_some() {
            cx.notify();
        }
    }

    /// 十分に聞いた時点で履歴への記録とスクロブルをする
    fn count_listened(&mut self, delta: f64, cx: &mut Context<Self>) {
        // 大きな差はシークによるもの
        if !(0. ..1.).contains(&delta) || delta == 0. {
            return;
        }
        let before = self.listened;
        self.listened += delta;
        let after = self.listened;
        let crossed = |threshold| before < threshold && after >= threshold;
        if before == 0. {
            self.started_at = UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs());
            self.scrobble(None, cx);
        }
        if crossed(listenbrainz::threshold(self.duration)) {
            self.scrobble(Some(self.started_at), cx);
        }
        if crossed(listen_threshold(self.duration))
            && self.library.settings.history
            && let Some(track) = self.queue.current().cloned()
        {
            self.library.record(&track);
        }
    }

    pub(super) fn listenbrainz_account(&self) -> Option<listenbrainz::Account> {
        let settings = &self.library.settings;
        if settings.listenbrainz_token.is_empty() {
            return None;
        }
        Some(listenbrainz::Account {
            url: listenbrainz::normalize_url(&settings.listenbrainz_url).ok()?,
            token: settings.listenbrainz_token.clone(),
        })
    }

    /// `listened_at`がなければ再生中の通知
    fn scrobble(&mut self, listened_at: Option<u64>, cx: &mut Context<Self>) {
        if !self.library.settings.scrobble {
            return;
        }
        let Some(account) = self.listenbrainz_account() else {
            return;
        };
        let Some(track) = self.queue.current().cloned() else {
            return;
        };
        let submit = account.submit(track, self.duration, listened_at);
        cx.spawn(async move |this, cx| {
            let Err(e) = submit.await else {
                return;
            };
            eprintln!("ListenBrainzに送信できません: {e:#}");
            // 再生中の通知の失敗は表示しない
            if listened_at.is_some() {
                let _ = this.update(cx, |this, cx| {
                    this.notify_message(format!("スクロブルできません: {e:#}"), cx);
                });
            }
        })
        .detach();
    }

    /// ダイアログかメニューを開くときに呼ぶ
    fn enter_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        components::dismiss_tooltips();
        self.return_focus = window.focused(cx);
        window.focus(&self.overlay_focus, cx);
    }

    fn leave_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.return_focus.take();
        window.focus(focus.as_ref().unwrap_or(&self.focus), cx);
        if cx.reduce_motion() {
            self.drop_closed_overlays();
            return;
        }
        self.overlay_task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(OVERLAY_EXIT).await;
            let _ = this.update(cx, |this, cx| {
                this.drop_closed_overlays();
                cx.notify();
            });
        });
    }

    fn drop_closed_overlays(&mut self) {
        if self.dialog.is_none() {
            self.dialog_shown = None;
        }
        if self.menu.is_none() {
            self.menu_shown = None;
        }
    }

    /// Tabで選んだ部品が見えるまでスクロールする
    fn reveal_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
        const MARGIN: Pixels = px(16.);
        let Some(target) = cx.default_global::<FocusReveal>().bounds.take() else {
            return;
        };
        let distance = |start: Pixels, end: Pixels, from: Pixels, to: Pixels| {
            if start < from + MARGIN {
                from + MARGIN - start
            } else if end > to - MARGIN {
                to - MARGIN - end
            } else {
                px(0.)
            }
        };
        let page = self.page();
        let scroll = if self.targets_focus.contains_focused(window, cx) {
            &self.targets_scroll
        } else if self.panel_focus.contains_focused(window, cx) {
            &self.queue_scroll
        } else if self.page_focus.contains_focused(window, cx) {
            for shelf in page.shelf_scrolls.borrow_mut().values_mut() {
                let view = shelf.handle.bounds();
                if view.top() <= target.top() && target.bottom() <= view.bottom() {
                    let dx = distance(target.left(), target.right(), view.left(), view.right());
                    let max = shelf.handle.max_offset().x.max(px(0.));
                    let x = shelf.handle.offset().x + dx;
                    shelf.target = Some(x.min(px(0.)).max(-max));
                }
            }
            &page.scroll
        } else {
            return;
        };
        let view = scroll.handle.bounds();
        scroll.scroll_by(distance(
            target.top(),
            target.bottom(),
            view.top(),
            view.bottom(),
        ));
    }

    /// ダイアログかメニューの表示中は、その中だけで移動する
    fn move_focus(&self, backward: bool, window: &mut Window, cx: &mut Context<Self>) {
        cx.default_global::<FocusReveal>().wanted = true;
        let mut first = None;
        loop {
            if backward {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            let focused = window.focused(cx);
            let overlay = self.dialog.is_some() || self.menu.is_some();
            if !overlay || self.overlay_focus.contains_focused(window, cx) {
                return;
            }
            // 一周しても見つからない
            if focused.is_none() || focused == first {
                window.focus(&self.overlay_focus, cx);
                return;
            }
            first = first.or(focused);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
        let in_menu = self.menu.is_some();
        if key == "tab" || (in_menu && matches!(key, "up" | "down")) {
            let backward = event.keystroke.modifiers.shift || key == "up";
            self.drop_closed_overlays();
            self.move_focus(backward, window, cx);
            cx.stop_propagation();
            return;
        }
        if self.dialog.is_some() {
            if key == "escape" {
                self.close_dialog(window, cx);
            }
            return;
        }
        if in_menu {
            if key == "escape" {
                self.close_menu(window, cx);
            }
            return;
        }
        let input = self.input.focus_handle(cx);
        if input.is_focused(window) {
            if key == "escape" {
                window.focus(&self.focus, cx);
            }
            return;
        }
        match key {
            // Tabで選んだ部品があれば、その部品を押す
            "space" if !self.focus.is_focused(window) => return,
            "space" => self.toggle_play(cx),
            "right" if ctrl => self.next(cx),
            "left" if ctrl => self.previous(cx),
            "right" => self.seek_to(self.position + 5., cx),
            "left" => self.seek_to((self.position - 5.).max(0.), cx),
            "escape" => self.back(cx),
            "/" => {
                // 検索欄は再生中画面にないので閉じる
                self.close_now_playing(cx);
                window.focus(&input, cx);
            }
            "f" if ctrl => {
                self.close_now_playing(cx);
                window.focus(&input, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.viewport = window.viewport_size();
        self.reveal_focus(window, cx);
        self.follow_lyrics(window, cx);
        self.follow_shelves(window, cx);
        if let Some(page) = self.pages.last() {
            page.scroll.update(window, cx);
        }
        self.lyrics_scroll.update(window, cx);
        self.queue_scroll.update(window, cx);
        self.targets_scroll.update(window, cx);
        let budget = self.library.settings.image_cache_mb * 1024 * 1024;
        self.images
            .update(cx, |images, cx| images.trim(budget, window, cx));
        let t = &self.theme;
        div()
            .image_cache(self.images.clone())
            .size_full()
            .flex()
            .flex_col()
            .bg(t.surface_container_low)
            .text_color(t.on_surface)
            .type_style(Type::BodyMedium)
            .font(components::ui_font())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .when(CUSTOM_TITLEBAR, |el| el.child(self.render_top_bar(cx)))
            .child(div().flex().flex_1().min_h_0().map(|el| {
                if self.now_playing {
                    el.child(self.render_now_playing(window, cx))
                } else {
                    el.child(self.render_rail(cx))
                        .child(self.render_content(cx))
                        .when_some(self.panel_shown, |el, panel| {
                            el.child(self.render_panel_slot(panel, cx))
                        })
                }
            }))
            // 再生中画面は専用の操作部を持つ
            .when(!self.now_playing, |el| {
                el.child(self.render_player_bar(window, cx))
            })
            .when_some(self.render_menu(cx), |el, menu| el.child(menu))
            .when_some(self.render_dialog(cx), |el, dialog| el.child(dialog))
            .when_some(self.message.clone(), |el, message| {
                el.child(self.render_snackbar(message))
            })
            // ダイアログ表示中も操作できるように最前面に置く
            .when(cfg!(target_os = "windows"), |el| {
                el.child(self.render_window_controls(window, cx))
            })
    }
}
