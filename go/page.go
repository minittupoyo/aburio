package main

import (
	"context"
	"fmt"
	"log"
	"slices"
	"strconv"
	"strings"
	"unicode/utf8"

	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

const (
	pagesMax = 30
	cardSize = 160
)

// Route のNameは、アーティストの全曲ではアーティスト名、ジャンルではその名前
type Route struct {
	Kind     Kind
	ID, Name string
}

type Page struct {
	route    Route
	data     *ui.Signal[*Collection]
	err      *ui.Signal[string]
	expanded *ui.Signal[bool]
	scroll   *ui.ScrollState
	shelves  map[string]*ui.ScrollState
}

func (p *Page) shelfScroll(title string) *ui.ScrollState {
	if p.shelves[title] == nil {
		p.shelves[title] = ui.NewScrollState()
	}
	return p.shelves[title]
}

func newPage(r Route) *Page {
	return &Page{
		route: r,
		data:  ui.NewSignal[*Collection](nil), err: ui.NewSignal(""), expanded: ui.NewSignal(false),
		scroll: ui.NewScrollState(), shelves: map[string]*ui.ScrollState{},
	}
}

// local はデータをライブラリから読むページか
func (r Route) local() bool {
	return r.Kind == KindLibrary || r.Kind == KindLocal || r.Kind == KindSettings
}

func localRoute(id uint64) Route { return Route{Kind: KindLocal, ID: strconv.FormatUint(id, 10)} }

func (r Route) playlistID() uint64 {
	id, _ := strconv.ParseUint(r.ID, 10, 64)
	return id
}

// top は表示中のページ。常に1ページ以上ある
func (a *App) top() *Page {
	pages := a.pages.Get()
	return pages[len(pages)-1]
}

// showRoot は履歴を消して移動する
func (a *App) showRoot(r Route) {
	a.now.Set(false)
	if pages := a.pages.Peek(); len(pages) == 1 && pages[0].route == r {
		return
	}
	p := newPage(r)
	a.pages.Set([]*Page{p})
	a.load(p)
}

// closePages は最初のページ以外から、なくなったページを取り除く
func (a *App) closePages(r Route) {
	a.pages.Set(slices.DeleteFunc(slices.Clone(a.pages.Peek()), func(p *Page) bool { return p.route == r }))
}

func (a *App) search() {
	if q := strings.TrimSpace(a.query.Peek()); q != "" {
		a.open(Route{Kind: KindSearch, ID: q})
	}
}

func (a *App) open(r Route) {
	a.now.Set(false)
	pages := a.pages.Peek()
	if last := pages[len(pages)-1]; last.route == r && last.err.Peek() == "" {
		return
	}
	p := newPage(r)
	pages = append(slices.Clone(pages), p)
	if len(pages) > pagesMax {
		pages = slices.Delete(pages, 1, 2)
	}
	a.pages.Set(pages)
	a.load(p)
}

func (a *App) back() {
	if a.now.Peek() {
		a.now.Set(false)
		return
	}
	if pages := a.pages.Peek(); len(pages) > 1 {
		a.pages.Set(slices.Clone(pages[:len(pages)-1]))
	}
}

func (a *App) load(p *Page) {
	if p.route.local() {
		return
	}
	p.err.Set("")
	st := a.settings()
	if p.route.Kind == KindHome && st.ReshuffleHome {
		a.cache.drop(p.route)
	}
	if c := a.cache.get(p.route); c != nil {
		p.data.Set(c)
		return
	}
	fetch := func(ctx context.Context) (*Collection, error) { return fetchPage(ctx, p.route) }
	if p.route.Kind == KindHome {
		seeds := quickSeedTracks(a.lib.Peek(), st.HideVideos)
		fetch = func(ctx context.Context) (*Collection, error) { return fetchHome(ctx, seeds, st.HideVideos) }
	}
	go func() {
		c, err := fetch(context.Background())
		if err != nil {
			a.post(func() { p.err.Set("読み込めません: " + err.Error()) })
			return
		}
		a.post(func() { p.data.Set(c) })
		if c.Kind == KindArtist {
			// 取得できた分を先に表示し、全アルバムは後から差し替える
			if c, err = fetchAlbums(context.Background(), c); err != nil {
				log.Printf("アルバムをすべて取得できません: %v", err)
				return
			}
			a.post(func() { p.data.Set(c) })
		}
		if !c.partial {
			a.cache.put(p.route, c)
		}
	}()
}

func fetchPage(ctx context.Context, r Route) (*Collection, error) {
	switch r.Kind {
	case KindAlbum:
		return fetchAlbum(ctx, r.ID)
	case KindArtist:
		return fetchArtist(ctx, r.ID)
	case KindExplore:
		return fetchExplore(ctx)
	case KindGenre:
		return fetchGenre(ctx, r.ID, r.Name)
	case KindPlaylist:
		c, err := fetchPlaylist(ctx, r.ID, maxTracks)
		if err == nil && r.Name != "" {
			c.Title = r.Name + "の曲"
		}
		return c, err
	}
	return search(ctx, r.ID)
}

// pageRow は1ページを1本のリストで描くための行。見える行だけが作られる
type pageRow struct {
	Key         string
	Header      *Collection
	Title       string
	Track       *Track
	Index       int
	First, Last bool
	AllSongs    string
	Shelf       *Shelf
	// ここからはライブラリのページで使う
	Section section
	Note    string
	Grid    []Card
	Genres  []Genre
	Local   *Playlist
}

type section int

const (
	sectionNone section = iota
	sectionPlaylists
	sectionHistory
)

func trackRows(prefix string, tracks []Track) []pageRow {
	var rows []pageRow
	for i, t := range queueRows(tracks) {
		rows = append(rows, pageRow{
			Key: prefix + t.Key, Track: &tracks[i], Index: i, First: i == 0, Last: i == len(tracks)-1,
		})
	}
	return rows
}

func libraryRows(l *Library) []pageRow {
	var rows []pageRow
	add := func(title, empty string, sec section, content ...pageRow) {
		rows = append(rows, pageRow{Key: "title:" + title, Title: title, Section: sec})
		if len(content) == 0 {
			content = []pageRow{{Key: "empty:" + title, Note: empty}}
		}
		rows = append(rows, content...)
	}
	grid := func(key string, cards []Card) []pageRow {
		if len(cards) == 0 {
			return nil
		}
		return []pageRow{{Key: key, Grid: cards}}
	}
	var playlists, artists []Card
	for _, p := range l.Playlists {
		playlists = append(playlists, Card{
			Kind: KindLocal, ID: localRoute(p.ID).ID, Title: p.Name, Subtitle: fmt.Sprintf("%d曲", len(p.Tracks)), Thumb: p.cover(),
		})
	}
	for _, a := range l.Artists {
		artists = append(artists, Card{Kind: KindArtist, ID: a.ID, Title: a.Name, Subtitle: "アーティスト", Thumb: a.Thumb})
	}
	history := trackRows("history:", l.History)
	for i := range history {
		history[i].Section = sectionHistory
	}
	add("プレイリスト", "作成したプレイリストがここに表示されます", sectionPlaylists, grid("playlists", playlists)...)
	add("お気に入りのアーティスト", "お気に入りに追加したアーティストがここに表示されます", sectionNone, grid("artists", artists)...)
	add("お気に入りの曲", "ハートを押した曲がここに表示されます", sectionNone, trackRows("like:", l.Likes)...)
	add("最近再生した曲", "まだ再生した曲はありません", sectionHistory, history...)
	return rows
}

// localRows の1行目は見出し。並べ替えの位置は1つずれる
func localRows(p *Playlist) []pageRow {
	if p == nil {
		return nil
	}
	rows := append([]pageRow{{Key: "header", Local: p}}, trackRows("track:", p.Tracks)...)
	if len(p.Tracks) == 0 {
		rows = append(rows, pageRow{Key: "empty", Note: "曲のメニューからこのプレイリストに追加できます"})
	}
	return rows
}

func pageRows(c *Collection, hideVideos bool) []pageRow {
	var rows []pageRow
	title := func(text string) { rows = append(rows, pageRow{Key: "title", Title: text}) }
	switch c.Kind {
	case KindSearch:
		if len(c.Tracks) > 0 {
			title("曲")
		}
	case KindHome:
		if len(c.Tracks) > 0 {
			title("クイックピック")
		}
	case KindExplore:
		title("ムードとジャンル")
		rows = append(rows, pageRow{Key: "genres", Genres: c.Genres})
	case KindGenre:
		title(c.Title)
	default:
		rows = append(rows, pageRow{Key: "header", Header: c})
		if c.Kind == KindPlaylist && len(c.Tracks) == 0 && hideVideos {
			rows = append(rows, pageRow{Key: "empty", Note: "動画を非表示にしているため、表示できる曲がありません"})
		}
	}
	rows = append(rows, trackRows("track:", c.Tracks)...)
	if c.AllSongs != "" {
		rows = append(rows, pageRow{Key: "all", AllSongs: c.AllSongs, Title: c.Title})
	}
	// ジャンルには同じ見出しの棚がありうる
	seen := map[string]int{}
	for i := range c.Shelves {
		name := c.Shelves[i].Title
		rows = append(rows, pageRow{Key: fmt.Sprintf("shelf:%s#%d", name, seen[name]), Shelf: &c.Shelves[i]})
		seen[name]++
	}
	return rows
}

func (v *view) page() {
	ui.Column().Style(s.Grow(1), s.Basis(0), s.MinWidth(0), s.Radius(28), s.Overflow(s.Clip),
		s.Background(v.col(func(c Scheme) s.Color { return c.ContainerLow })), fade,
	).Children(func() {
		ui.DynamicOn(v.top, func(p *Page) {
			ui.Show(func() bool { return p.err.Get() != "" }, func() {
				ui.Column().Style(fill, s.Align(s.Center), s.Justify(s.Center), s.Gap(16)).Children(func() {
					ui.Text(p.err).Style(bodyLarge)
					v.pill("再試行", nil, false, 40, func() { v.load(p) })
				})
			}, func() {
				ui.Show(func() bool { return !p.route.local() && p.data.Get() == nil }, func() {
					ui.Column().Style(fill, s.Align(s.Center), s.Justify(s.Center)).Children(func() {
						ui.Spinner().Label("読み込み中").Style(s.Width(48), s.Height(48))
					})
				}, func() {
					if p.route.Kind == KindSettings {
						v.settingsPage(p)
					} else {
						v.pageList(p)
					}
				})
			})
		})
	})
}

func (v *view) pageList(p *Page) {
	rows := ui.NewMemoFunc(func() []pageRow {
		switch p.route.Kind {
		case KindLibrary:
			return libraryRows(v.lib.Get())
		case KindLocal:
			return localRows(v.lib.Get().playlist(p.route.playlistID()))
		}
		if c := p.data.Get(); c != nil {
			hide := v.memo.Get().HideVideos
			return pageRows(c.visible(hide), hide)
		}
		return nil
	}, func(a, b []pageRow) bool { return false })
	list := ui.List(rows, func(r pageRow) string { return r.Key }, func(r pageRow, _ ui.ListRow) {
		ui.Column().Style(s.Width(s.Fill), s.Padding(0, 32)).Children(func() {
			switch {
			case r.Header != nil:
				v.header(p, r.Header)
			case r.Track != nil:
				v.pageTrack(p, r)
			case r.AllSongs != "":
				ui.Row().Style(s.Justify(s.Center), s.Padding(24, 0, 0, 0)).Children(func() {
					v.pill("すべての曲を表示", icQueue, false, 40, func() {
						v.open(Route{KindPlaylist, r.AllSongs, r.Title})
					})
				})
			case r.Shelf != nil:
				v.shelf(p.shelfScroll(r.Key), r.Shelf)
			case r.Local != nil:
				v.localHeader(r.Local)
			case r.Grid != nil:
				ui.Row().Style(s.Wrap(true), s.Gap(8)).Children(func() {
					for _, card := range r.Grid {
						v.card(card)
					}
				})
			case r.Genres != nil:
				v.genres(r.Genres)
			case r.Note != "":
				ui.Text(r.Note).Style(s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSurfaceVariant })))
			default:
				v.sectionTitle(r)
			}
		})
	}).EstimatedRowHeight(66)
	if p.route.Kind == KindLocal {
		list.MoveAnimation(springFast).Reorder(func(rows []int, to int) {
			if from := rows[0] - 1; from >= 0 {
				v.edit(func(l *Library) {
					l.updatePlaylist(p.route.playlistID(), func(p *Playlist) {
						p.Tracks = ui.MoveItems(p.Tracks, []int{from}, max(to-1, 0))
					})
				})
			}
		})
	}
	list.Children(func() {
		v.message(func() string { return "見つかりませんでした" })
	}).TrackScroll(p.scroll).Label("ページ").Style(s.Grow(1), s.MinHeight(0))
}

// visible は設定に応じて動画を除く
func (c *Collection) visible(hideVideos bool) *Collection {
	if !hideVideos {
		return c
	}
	shown := *c
	shown.Tracks, shown.Queue = withoutVideos(c.Tracks), withoutVideos(c.Queue)
	return &shown
}

func (v *view) genres(genres []Genre) {
	ui.Row().Style(s.Wrap(true), s.Gap(8)).Children(func() {
		for _, g := range genres {
			ui.ButtonBase().Label(g.Name).OnClick(func() { v.open(Route{KindGenre, g.ID, g.Name}) }).Style(
				s.Height(40), s.Padding(0, 16), s.Gap(8), s.Radius(20), s.Align(s.Center),
				s.Background(v.col(func(c Scheme) s.Color { return c.ContainerHigh })),
				s.Hover(s.Opacity(0.85)), s.Pressed(s.Radius(8)),
				ui.Animate(&ui.Transition{Colors: true, Radius: true, Animation: springFast}),
			).Children(func() {
				ui.Box().Style(s.Width(12), s.Height(12), s.Radius(4), s.Background(s.RGB(uint8(g.Color>>16), uint8(g.Color>>8), uint8(g.Color))))
				ui.Text(g.Name).Style(s.NoWrap(true))
			})
		}
	})
}

func (v *view) sectionTitle(r pageRow) {
	ui.Row().Style(s.Padding(24, 0, 12, 0), s.Gap(8), s.Align(s.Center)).Children(func() {
		ui.Text(r.Title).Style(headline, s.Grow(1))
		switch r.Section {
		case sectionPlaylists:
			v.pill("インポート", icAddTo, false, 40, func() { v.dialog.Set(&dialog{kind: dialogImport}) })
			v.pill("新規作成", icAdd, false, 40, func() { v.dialog.Set(&dialog{kind: dialogCreate}) })
		case sectionHistory:
			ui.Show(func() bool { return len(v.lib.Get().History) > 0 }, func() {
				v.pill("消去", icDelete, false, 40, func() { v.dialog.Set(&dialog{kind: dialogClearHistory}) })
			})
		}
	})
}

func (v *view) localHeader(p *Playlist) {
	ui.Row().Style(s.Gap(24), s.Padding(24, 0, 32, 0), s.Align(s.End)).Children(func() {
		v.artwork(p.cover, 200, 28)
		ui.Column().Style(s.Grow(1), s.Basis(0), s.MinWidth(0), s.Gap(12)).Children(func() {
			ui.Text(p.Name).Style(displaySmall, s.MaxLines(2)).TooltipTruncated()
			ui.Text(fmt.Sprintf("%d曲", len(p.Tracks))).Style(s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSurfaceVariant })))
			ui.Row().Style(s.Gap(8), s.Wrap(true)).Children(func() {
				if len(p.Tracks) > 0 {
					v.pill("再生", icPlay, true, 56, func() { v.playAll(p.Tracks) })
					v.pill("シャッフル", icShuffle, false, 56, func() { v.shuffleAll(p.Tracks) })
				}
				v.iconButton("名前を変更", icEdit, 56, func() { v.dialog.Set(&dialog{kind: dialogRename, id: p.ID, name: p.Name}) })
				v.iconButton("プレイリストを削除", icDelete, 56, func() { v.dialog.Set(&dialog{kind: dialogDelete, id: p.ID, name: p.Name}) })
			})
		})
	})
}

// rowMenu は曲の行のメニュー。履歴と自作プレイリストでは削除もできる
func (v *view) rowMenu(p *Page, r pageRow) func(m *ui.Menu) {
	t := *r.Track
	return v.trackMenu(t, func(m *ui.Menu) {
		switch {
		case r.Section == sectionHistory:
			m.Item("再生履歴から削除").Icon(miDelete).OnClick(func() {
				v.edit(func(l *Library) { l.History = without(l.History, t.ID) })
			})
		case p.route.Kind == KindLocal:
			m.Item("プレイリストから削除").Icon(miDelete).OnClick(func() {
				v.edit(func(l *Library) {
					l.updatePlaylist(p.route.playlistID(), func(p *Playlist) { p.Tracks = without(p.Tracks, t.ID) })
				})
			})
		}
	})
}

func (v *view) pageTrack(p *Page, r pageRow) {
	t := *r.Track
	corner := func(edge bool) float32 {
		if edge {
			return 16
		}
		return 4
	}
	first, last := corner(r.First), corner(r.Last)
	on := func() bool { return v.current().ID == t.ID }
	ui.Box().Style(s.Padding(0, 0, 2, 0)).Children(func() {
		el := v.row(t, on, func() { v.playFrom(p, r) }, first, first, last, last)
		el.ContextMenu(v.rowMenu(p, r))
		if t.Unavailable {
			el.Style(s.Opacity(0.4))
		}
		el.Children(func() {
			v.artwork(func() string { return t.Thumb }, 48, 8)
			v.names(t)
			if t.Album.Name != "" && p.route.Kind != KindAlbum {
				ui.Row().Style(s.Grow(0.4), s.Basis(0), s.MaxWidth(180), s.MinWidth(0), s.Opacity(0.75)).Children(func() { v.link(t.Album, KindAlbum) })
			}
			v.likeButton(t)
			v.duration(t)
			v.iconButton("その他の操作", icMore, 40, nil).PopoverMenuButton(v.rowMenu(p, r))
		})
	})
}

// playFrom は一覧の曲を順に再生する。検索結果、ホーム、ライブラリの曲は1曲だけ再生し、関連曲を続ける
func (v *view) playFrom(p *Page, r pageRow) {
	t := *r.Track
	switch {
	case t.Unavailable:
		v.toast(unavailable)
	case p.route.Kind == KindSearch || p.route.Kind == KindLibrary || p.route.Kind == KindHome:
		v.playTracks([]Track{t}, 0)
	case p.route.Kind == KindLocal:
		v.playTracks(v.lib.Peek().playlist(p.route.playlistID()).Tracks, r.Index)
	default:
		c := p.data.Peek().visible(v.settings().HideVideos)
		if at := indexOf(c.Queue, t.ID); at >= 0 {
			v.playTracks(c.Queue, at)
		} else {
			v.playTracks(c.Tracks, r.Index)
		}
	}
}

var (
	headline     = text(24, 32, 500)
	displaySmall = text(36, 44, 500)
	labelSmall   = text(12, 16, 400)
)

func (v *view) header(p *Page, c *Collection) {
	radius, align := float32(28), s.End
	if c.Kind == KindArtist {
		// 概要を展開しても画像が動かないように上で揃える
		radius, align = 100, s.Start
	}
	muted := s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSurfaceVariant }))
	ui.Row().Style(s.Gap(24), s.Padding(24, 0, 32, 0), s.Align(align)).Children(func() {
		v.artwork(func() string { return c.Thumb }, 200, radius)
		ui.Column().Style(s.Grow(1), s.Basis(0), s.MinWidth(0), s.Gap(12)).Children(func() {
			ui.Text(c.Title).Style(displaySmall, s.MaxLines(2)).TooltipTruncated()
			ui.Row().Style(muted).Children(func() { v.links(c.Artists, c.Subtitle) })
			if c.Description != "" {
				v.description(p, c.Description, muted)
			}
			ui.Row().Style(s.Gap(8), s.Wrap(true)).Children(func() {
				if list := c.playable(); len(list) > 0 {
					v.pill("再生", icPlay, true, 56, func() { v.playAll(list) })
					v.pill("シャッフル", icShuffle, false, 56, func() { v.shuffleAll(list) })
				}
				if c.Kind == KindArtist {
					v.favoriteButton(Artist{c.ID, c.Title, c.Thumb})
				}
				v.tonalButton("URLをコピー", icLink, 56, func() { v.copyURL(c.Kind.url(c.ID)) })
			})
		})
	})
}

func (v *view) favoriteButton(artist Artist) {
	on := func() bool { return v.lib.Get().favorite(artist.ID) }
	click := func() { v.edit(func(l *Library) { l.toggleArtist(artist) }) }
	ui.Show(on, func() { v.pill("お気に入りから削除", icLiked, false, 56, click) },
		func() { v.pill("お気に入りに追加", icLike, false, 56, click) })
}

func (v *view) description(p *Page, full string, muted s.Attr) {
	long := utf8.RuneCountInString(full) > 120 || strings.Count(full, "\n") > 2
	if !long {
		ui.Text(full).Style(muted)
		return
	}
	ui.Column().Style(s.Gap(4), s.Align(s.Start)).Children(func() {
		ui.Show(p.expanded, func() { ui.Text(full).Style(muted) }, func() {
			// 行数の制限が段落をまたいで効くように、改行をまとめる
			ui.Text(strings.Join(strings.Fields(full), " ")).Style(muted, s.MaxLines(3))
		})
		label := func() string {
			if p.expanded.Get() {
				return "閉じる"
			}
			return "もっと見る"
		}
		ui.ButtonBase().Label(label).OnClick(func() { p.expanded.Update(func(on bool) bool { return !on }) }).
			Style(s.Height(32), labelLarge, s.Hover(s.Underline(true)),
				s.TextColor(v.col(func(c Scheme) s.Color { return c.Primary }))).
			Children(func() { ui.Text(label) })
	})
}

// pill は文字の付いたボタン。filledは一番目立たせる操作に使う
func (v *view) pill(label string, svg *ui.SVG, filled bool, height float32, click func()) ui.Element {
	bg := func(c Scheme) s.Color { return c.SecondaryContainer }
	fg := func(c Scheme) s.Color { return c.OnSecondaryContainer }
	if filled {
		bg = func(c Scheme) s.Color { return c.Primary }
		fg = func(c Scheme) s.Color { return c.OnPrimary }
	}
	return ui.ButtonBase().Label(label).OnClick(click).Style(s.Height(height), s.Padding(0, height*3/7), s.Gap(8), s.Radius(height/2),
		labelLarge, s.Background(v.col(bg)), s.TextColor(v.col(fg)), s.Hover(s.Opacity(0.9)), s.Pressed(s.Radius(12)),
		ui.Animate(&ui.Transition{Colors: true, Radius: true, Animation: springFast}),
	).Children(func() {
		if svg != nil {
			ui.Icon(svg).Style(s.Width(20), s.Height(20))
		}
		ui.Text(label).Style(s.NoWrap(true))
	})
}

func (v *view) shelf(scroll *ui.ScrollState, shelf *Shelf) {
	ui.Column().Style(s.Padding(32, 0, 0, 0), s.Gap(12)).Children(func() {
		ui.Row().Style(s.Align(s.Center), s.Gap(4)).Children(func() {
			ui.Text(shelf.Title).Style(headline, s.Grow(1))
			move := func(direction float32) func() {
				return func() {
					x := scroll.X() + direction*4*(cardSize+16+8)
					scroll.ScrollTo(min(max(x, 0), scroll.MaxX()), 0, ui.Smooth)
				}
			}
			// 画面に収まりそうな数ならボタンを出さない
			if len(shelf.Cards) > 4 {
				v.iconButton("前へ", icLeft, 32, move(-1)).Disabled(func() bool { return scroll.X() <= 0 })
				v.iconButton("次へ", icRight, 32, move(1)).Disabled(func() bool { return scroll.X() >= scroll.MaxX() })
			}
		})
		ui.Row().TrackScroll(scroll).Scrollbars(false).Label(shelf.Title).
			Style(s.Overflow(s.ScrollX), s.Gap(8), s.Align(s.Start)).Children(func() {
			for _, card := range shelf.Cards {
				v.card(card)
			}
		})
	})
}

func (v *view) card(c Card) {
	radius := float32(20)
	if c.Kind == KindArtist {
		radius = cardSize / 2
	}
	el := ui.ButtonBase().Label(c.Title).OnClick(func() { v.open(Route{Kind: c.Kind, ID: c.ID}) })
	if c.Kind != KindLocal {
		el.ContextMenu(func(m *ui.Menu) {
			m.Item("URLをコピー").Icon(miLink).OnClick(func() { v.copyURL(c.Kind.url(c.ID)) })
		})
	}
	el.Style(
		s.Direction(s.Vertical), s.Align(s.Stretch), s.Justify(s.Start), s.NoShrink(true),
		s.Width(cardSize+16), s.Padding(8), s.Gap(4), s.Radius(28),
		s.Hover(s.Background(s.RGBA(128, 128, 128, 0.12))), fade,
	).Children(func() {
		v.artwork(func() string { return c.Thumb }, cardSize, radius)
		ui.Text(c.Title).Style(labelLarge, s.SingleLine(true), s.Padding(4, 0, 0, 0)).TooltipTruncated()
		ui.Row().Style(labelSmall).Children(func() { v.links(c.Artists, c.Subtitle) })
	})
}

func (v *view) iconButton(label string, svg *ui.SVG, size float32, click func()) ui.Element {
	el := ui.ButtonBase().Label(label).Tooltip(label)
	if click != nil {
		el.OnClick(click)
	}
	return el.Style(
		s.Width(size), s.Height(size), s.Radius(size/2), s.Justify(s.Center), s.NoShrink(true),
		s.Hover(s.Background(s.RGBA(128, 128, 128, 0.12))), fade,
	).Children(func() { ui.Icon(svg).Style(s.Width(24), s.Height(24)) })
}
