package main

import (
	"context"
	"fmt"
	"math"
	"time"

	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
	_ "golang.org/x/image/webp"

	"github.com/minittupoyo/aburio/assets"
)

const fontFamily = "Aburio Sans"

func init() {
	for _, w := range []string{"Regular", "Medium", "Bold"} {
		data, err := assets.FS.ReadFile("fonts/AburioSans-" + w + ".ttf")
		if err == nil {
			err = ui.RegisterFont(data, fontFamily)
		}
		if err != nil {
			panic(err)
		}
	}
}

func icon(name string) *ui.SVG {
	data, err := assets.FS.ReadFile("icons/" + name + ".svg")
	if err != nil {
		panic(err)
	}
	return ui.MustParseSVG(data)
}

var (
	icBack    = icon("arrow_back")
	icLeft    = icon("chevron_left")
	icRight   = icon("chevron_right")
	icShuffle = icon("shuffle")
	icLink    = icon("link")
	icSearch  = icon("search")
	icAdd     = icon("add")
	icAddTo   = icon("playlist_add")
	icEdit    = icon("edit")
	icDelete  = icon("delete")
	icClose   = icon("close")
	icMore    = icon("more_vert")
	icLike    = icon("favorite")
	icLiked   = icon("favorite-fill")
	icRepeat  = icon("repeat")
	icRepeat1 = icon("repeat_one")
	icPlay    = icon("play_arrow-fill")
	icPause   = icon("pause-fill")
	icNext    = icon("skip_next-fill")
	icPrev    = icon("skip_previous-fill")
	icQueue   = icon("queue_music")
	icLyrics  = icon("lyrics")
	icVolume  = icon("volume_up")
	icVolOff  = icon("volume_off")
	icArtwork = icon("music_note")
)

func text(size, line float32, weight int) s.Attr {
	return s.Of(s.FontSize(size), s.LineHeight(line/size), s.FontWeight(weight))
}

var (
	titleMedium = text(16, 24, 700)
	bodyLarge   = text(16, 24, 400)
	bodyMedium  = text(14, 20, 400)
	bodySmall   = text(12, 16, 400)
	labelLarge  = text(14, 20, 700)
	fill        = s.Of(s.Width(s.Fill), s.Height(s.Fill))
	// M3 ExpressiveのspatialFast
	springFast = ui.Animation{Spring: ui.SpringOptions{Stiffness: 800, Damping: 33.9, Mass: 1}}
	fade       = ui.Animate(&ui.Transition{Colors: true, Animation: ui.Animation{Duration: 200 * time.Millisecond}})
)

type view struct {
	*App
	clipboard func(string)
	memo      *ui.Memo[Settings]
	scheme    func() Scheme
	size      ui.Reader[ui.Size]
}

// col は配色に追従する色
func (v *view) col(pick func(Scheme) s.Color) func() s.Color {
	return func() s.Color { return pick(v.scheme()) }
}

func (a *App) view() {
	c := ui.Current()
	a.post, a.toast = c.Post, c.Toast
	ui.Watch(a.schemes.Get, func(sc, _ Schemes) {
		c.SetThemes(sc.Light.theme(false), sc.Dark.theme(true))
	})
	c.SetMenuPresentation(ui.PopoverMenus)
	if a.notice != "" {
		c.After(0, func() { a.toast(a.notice) })
	}
	v := &view{App: a, clipboard: c.WriteClipboard, size: c.Size(), scheme: func() Scheme {
		if c.Theme().Dark {
			return a.schemes.Get().Dark
		}
		return a.schemes.Get().Light
	}}

	v.memo = ui.NewMemo(func() Settings { return a.lib.Get().settings() })
	ui.Watch(func() bool { return v.memo.Get().ReduceMotion }, func(on, _ bool) {
		if on {
			c.SetMotion(ui.MotionReduced)
		} else {
			c.SetMotion(ui.MotionSystem)
		}
	})
	ui.Watch(func() int { return v.memo.Get().ImageCacheMB }, func(mb, _ int) { images.setLimit(mb << 20) })

	// 最初のページは、画面ができてから取得する
	c.Post(func() {
		a.started()
		if p := a.pages.Peek()[0]; p.data.Peek() == nil {
			a.load(p)
		}
	})

	var tick func()
	tick = func() { a.tick(); c.After(200*time.Millisecond, tick) }
	c.After(200*time.Millisecond, tick)
	saves := 0
	ui.Watch(a.volume.Get, func(now, before float64) {
		a.muted.Set(false)
		a.applyVolume()
		if now == before {
			return
		}
		saves++
		n := saves
		c.After(500*time.Millisecond, func() {
			if n == saves {
				a.save()
			}
		})
	})
	// キーボードや読み上げソフトによるスライダーの操作
	ui.Watch(a.pos.Get, func(p, _ float64) {
		if p != a.ticked && !a.seeking {
			a.seek(p)
		}
	})

	var search ui.Element
	focusSearch := func() {
		if a.now.Peek() {
			a.now.Set(false)
			// 検索欄が表示されてから選択する
			ui.AfterFrame(func() { search.Focus() })
			return
		}
		search.Focus()
	}
	ui.Shortcut(0, ui.KeySpace, a.togglePlay)
	ui.Shortcut(0, ui.KeyLeft, func() { a.seek(a.pos.Peek() - 5) })
	ui.Shortcut(0, ui.KeyRight, func() { a.seek(a.pos.Peek() + 5) })
	ui.Shortcut(ui.Cmd, ui.KeyLeft, a.previous)
	ui.Shortcut(ui.Cmd, ui.KeyRight, a.next)
	ui.Shortcut(0, ui.KeyEscape, a.back)
	ui.Shortcut(ui.Cmd, ui.KeyF, focusSearch)
	ui.Shortcut(0, ui.KeySlash, focusSearch)

	ui.Column().Style(fill, s.Font(fontFamily), bodyMedium,
		s.Background(v.col(func(c Scheme) s.Color { return c.Surface })),
		s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSurface })), fade,
	).Children(func() {
		search = v.titlebar(c)
		ui.Row().Style(s.Grow(1), s.MinHeight(0), s.Padding(0, 8, 0, 0), s.Align(s.Stretch)).Children(func() {
			ui.Show(v.now, v.nowPlaying, func() {
				v.rail()
				v.page()
				ui.Show(func() bool { return v.panel.Get() != panelClosed }, func() {
					v.sidePanel(v.panel, func() float32 { return 340 })
				})
			})
		})
		ui.Show(v.now, func() { ui.Box().Style(s.Height(8)) }, v.playerBar)
	})
	v.dialogs()
}

func (v *view) titlebar(c *ui.Context) (input ui.Element) {
	bar := c.TitleBar()
	ui.Row().DragWindow().Style(s.Height(72), s.NoShrink(true), s.Align(s.Center), s.Gap(8), s.Padding(0, 24)).Children(func() {
		v.iconButton("戻る", icBack, 48, v.back).Disabled(func() bool { return len(v.pages.Get()) < 2 }).Hidden(v.now)
		v.iconButton("再生中画面を閉じる", icClose, 48, v.back).Hidden(func() bool { return !v.now.Get() })
		ui.Row().Style(s.Height(56), s.Grow(1), s.MaxWidth(640), s.Radius(28), s.Padding(0, 20), s.Gap(16), s.Align(s.Center),
			s.Background(v.col(func(c Scheme) s.Color { return c.ContainerHigh })), fade,
		).Children(func() {
			ui.Icon(icSearch).Style(s.Width(24), s.Height(24))
			input = ui.TextInput(v.query).Placeholder("曲、アーティスト、アルバムを検索").
				OnSubmit(v.search).Label("検索").
				Style(s.Grow(1), s.BorderWidth(0), s.Padding(0), s.Background(s.Transparent), bodyLarge,
					s.Focused(s.BorderWidth(0)))
		}).Hidden(v.now)
		ui.Box().Style(s.Grow(1)).Hidden(func() bool { return !v.now.Get() })
		ui.Box().Style(s.Width(func() float32 { return bar.Get().Right }), s.NoShrink(true))
	})
	return input
}

var destinations = []struct {
	label    string
	kind     Kind
	icon, on *ui.SVG
}{
	{"ホーム", KindHome, icon("home"), icon("home-fill")},
	{"探索", KindExplore, icon("explore"), icon("explore-fill")},
	{"ライブラリ", KindLibrary, icon("library_music"), icon("library_music-fill")},
	{"設定", KindSettings, icon("settings"), icon("settings-fill")},
}

// rail は左端の行き先。選択中は最初に開いたページで決まる
func (v *view) rail() {
	ui.Column().Label("ナビゲーション").Style(s.Width(96), s.NoShrink(true), s.Gap(4), s.Padding(8, 0)).Children(func() {
		for _, d := range destinations {
			if d.kind == KindSettings {
				ui.Box().Style(s.Grow(1))
			}
			on := func() bool { return v.pages.Get()[0].route.Kind == d.kind }
			pick := func(yes, no func(Scheme) s.Color) func() s.Color {
				return func() s.Color {
					if on() {
						return yes(v.scheme())
					}
					return no(v.scheme())
				}
			}
			muted := func(c Scheme) s.Color { return c.OnSurfaceVariant }
			ui.ButtonBase().Label(d.label).Checked(on).OnClick(func() { v.showRoot(Route{Kind: d.kind}) }).Style(
				s.Direction(s.Vertical), s.Align(s.Center), s.Width(s.Fill), s.Gap(4), s.Padding(4, 0), s.Radius(16),
				s.Hover(s.Opacity(0.75)),
			).Children(func() {
				ui.Row().Style(s.Width(56), s.Height(32), s.Radius(16), s.Align(s.Center), s.Justify(s.Center), fade,
					s.Background(pick(func(c Scheme) s.Color { return c.SecondaryContainer }, func(Scheme) s.Color { return s.Transparent })),
					s.TextColor(pick(func(c Scheme) s.Color { return c.OnSecondaryContainer }, muted)),
				).Children(func() {
					ui.Icon(func() *ui.SVG {
						if on() {
							return d.on
						}
						return d.icon
					}).Style(s.Width(24), s.Height(24))
				})
				ui.Text(d.label).Style(text(12, 16, 500), s.TextColor(pick(func(c Scheme) s.Color { return c.OnSurface }, muted)))
			})
		}
	})
}

func (v *view) message(msg func() string) {
	ui.Column().Style(fill, s.Align(s.Center), s.Justify(s.Center), s.Padding(24)).Children(func() {
		ui.Text(msg).Style(bodyLarge, s.TextAlign(s.Center),
			s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSurfaceVariant })))
	})
}

// queueRow はキューの行。同じ曲が複数あっても区別できるキーを持つ
type queueRow struct {
	Key string
	Track
}

func queueRows(tracks []Track) []queueRow {
	seen := map[string]int{}
	rows := make([]queueRow, len(tracks))
	for i, t := range tracks {
		rows[i] = queueRow{fmt.Sprintf("%s#%d", t.ID, seen[t.ID]), t}
		seen[t.ID]++
	}
	return rows
}

func (v *view) queueList() {
	rows := ui.NewMemoFunc(func() []queueRow { return queueRows(v.queue.Get()) }, func(a, b []queueRow) bool { return false })
	list := ui.List(rows, func(r queueRow) string { return r.Key }, func(t queueRow, r ui.ListRow) {
		on := func() bool { return r.Index() == v.index.Get() }
		remove := func() { v.dequeue(ui.Untrack(r.Index)) }
		v.row(t.Track, on, func() { v.playAt(r.Index()) }, 16).ContextMenu(v.trackMenu(t.Track, func(m *ui.Menu) {
			// 再生中の曲はキューから外せない
			if !ui.Untrack(on) {
				m.Item("キューから削除").Icon(miDequeue).OnClick(remove)
			}
		})).Children(func() {
			v.artwork(func() string { return t.Thumb }, 48, 12)
			v.names(t.Track)
			ui.Show(func() bool { return !on() }, func() { v.iconButton("キューから削除", icClose, 32, remove) })
		})
	}).RowHeight(66).Label("キュー").MoveAnimation(springFast).Reorder(func(rows []int, to int) {
		v.moveInQueue(rows[0], to)
	}).Style(s.Grow(1), s.MinHeight(0))
	ui.Watch(v.index.Get, func(i, _ int) {
		if i < len(v.queue.Peek()) {
			list.Reveal(i, 0, 66)
		}
	})
}

// row は曲の行の土台。再生中の曲は色を変える
func (v *view) row(t Track, on func() bool, click func(), radius ...float32) ui.Element {
	el := ui.ButtonBase().Label(t.Title + " " + t.ArtistNames()).OnClick(click)
	return el.Style(s.Width(s.Fill), s.Height(64), s.Justify(s.Start), s.Align(s.Center), s.Gap(16), s.Padding(8, 12),
		s.Radius(radius[0], radius[1:]...),
		s.TextColor(func() s.Color {
			if on() {
				return v.scheme().OnSecondaryContainer
			}
			return v.scheme().OnSurface
		}),
		s.Background(func() s.Color {
			if on() {
				return v.scheme().SecondaryContainer
			}
			return v.scheme().Container
		}),
		s.Hover(s.Shadow(s.BoxShadow{Spread: 40, Blur: 0, Color: s.RGBA(128, 128, 128, 0.12), Inset: true})), fade)
}

func (v *view) names(t Track) {
	ui.Column().Style(s.Grow(1), s.Basis(0), s.MinWidth(0)).Children(func() {
		ui.Text(t.Title).Style(labelLarge, s.SingleLine(true)).TooltipTruncated()
		v.links(t.Artists, "")
	})
}

func (v *view) duration(t Track) {
	label := ""
	if t.Duration > 0 {
		label = formatTime(t.Duration)
	}
	ui.Text(label).Style(bodyMedium, s.Width(48), s.NoShrink(true), s.TextAlign(s.End), s.FontFeatures("tnum"), s.Opacity(0.75))
}

// links はアーティストごとに押せる名前の並び。suffixは後ろに続ける
func (v *view) links(artists []Link, suffix string) {
	ui.Row().Style(s.MinWidth(0), s.Overflow(s.Clip), s.Opacity(0.75)).Children(func() {
		for i, artist := range artists {
			if i > 0 {
				ui.Text("、").Style(s.NoShrink(true))
			}
			// 縮めるのは最後だけにして、途中の名前が細切れに省略されないようにする
			last := i == len(artists)-1 && suffix == ""
			ui.Row().Style(s.MinWidth(0), s.NoShrink(!last)).Children(func() { v.link(artist, KindArtist) })
		}
		if suffix != "" {
			if len(artists) > 0 {
				suffix = " • " + suffix
			}
			ui.Text(suffix).Style(s.SingleLine(true))
		}
	})
}

func (v *view) link(to Link, kind Kind) {
	if to.ID == "" {
		ui.Text(to.Name).Style(s.SingleLine(true)).TooltipTruncated()
		return
	}
	ui.ButtonBase().Label(to.Name).OnClick(func() { v.open(Route{Kind: kind, ID: to.ID}) }).
		Style(s.MinWidth(0), s.Cursor(s.CursorPointer), s.Hover(s.Underline(true))).
		Children(func() { ui.Text(to.Name).Style(s.SingleLine(true)).TooltipTruncated() })
}

// artwork は画像を読み込んで表示する。読み込み中と失敗時は音符を出す
func (v *view) artwork(url func() string, size, radius float32) {
	v.cover(url, func() float32 { return size }, radius, int(size)*2, s.Of())
}

// cover のpxは取得する画像の大きさ。大きさが変わっても取得し直さない
func (v *view) cover(url func() string, size func() float32, radius float32, px int, extra s.Attr) {
	half := func() float32 { return size() / 2 }
	ui.Box().Style(s.Width(size), s.Height(size), s.NoShrink(true), s.Radius(radius), s.Overflow(s.Clip),
		s.Align(s.Center), s.Justify(s.Center), extra,
		s.Background(v.col(func(c Scheme) s.Color { return c.SecondaryContainer })),
	).Children(func() {
		placeholder := func() {
			ui.Icon(icArtwork).Style(s.Width(half), s.Height(half),
				s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSecondaryContainer })))
		}
		// 大きい画像を読み込む間は、下部のプレイヤーの画像を引き伸ばす
		preview := func() {
			if b := images.get(resizeThumb(ui.Untrack(url), barArtwork*2)); b != nil {
				ui.Image(b).Fit(ui.Cover).Style(fill)
				return
			}
			placeholder()
		}
		ui.Errored(func(error, func()) { placeholder() }, func() {
			ui.Loading(preview, func() {
				img := ui.NewAsync(url, func(ctx context.Context, u string) (ui.ImageSource, error) {
					return loadImage(ctx, resizeThumb(u, px), px*3/2)
				})
				ui.Image(img).Fit(ui.Cover).Style(fill)
			})
		})
	})
}

func (v *view) sidePanel(tab *ui.Signal[int], width func() float32) {
	ui.Column().Style(s.Width(width), s.Margin(0, 0, 0, 8), s.NoShrink(true), s.Radius(28), s.Padding(12), s.Gap(12), s.Overflow(s.Clip),
		s.Background(v.col(func(c Scheme) s.Color { return c.Container })), fade,
	).Children(func() {
		ui.Row().Style(s.Gap(2), s.NoShrink(true)).Children(func() {
			v.tab("キュー", tab, panelQueue)
			v.tab("歌詞", tab, panelLyrics)
		})
		ui.Show(func() bool { return tab.Get() == panelQueue }, func() {
			v.queueList()
		}, v.lyricsView)
	})
}

func (v *view) tab(label string, tab *ui.Signal[int], id int) {
	v.segment(label, func() bool { return tab.Get() == id }, func() { tab.Set(id) }).Style(s.Grow(1), s.Basis(0))
}

// segment は選ぶと丸くなる、つながったボタンの1つ
func (v *view) segment(label string, on func() bool, click func()) ui.Element {
	return ui.ButtonBase().Label(label).Checked(on).OnClick(click).Style(
		s.Height(40), labelLarge, s.Justify(s.Center),
		s.Radius(func() float32 {
			if on() {
				return 20
			}
			return 8
		}),
		s.Background(func() s.Color {
			if on() {
				return v.scheme().Primary
			}
			return v.scheme().ContainerHigh
		}),
		s.TextColor(func() s.Color {
			if on() {
				return v.scheme().OnPrimary
			}
			return v.scheme().OnSurfaceVariant
		}),
		ui.Animate(&ui.Transition{Colors: true, Radius: true, Animation: springFast}),
	).Children(func() { ui.Text(label) })
}

func (v *view) lyricsView() {
	ui.Show(func() bool { return v.lyricsState.Get() != "" || len(v.lyrics.Get()) == 0 && v.plain.Get() == "" }, func() {
		v.message(func() string {
			if m := v.lyricsState.Get(); m != "" {
				return m
			}
			return "再生中の曲の歌詞が表示されます"
		})
	}, func() {
		if ui.Untrack(v.plain.Get) != "" {
			ui.ScrollView().Label("歌詞").Style(s.Grow(1), s.MinHeight(0), s.Padding(8)).Children(func() {
				ui.Text(v.plain).Style(bodyLarge, s.LineHeight(1.8))
			})
			return
		}
		now := ui.NewMemo(func() int { return currentLine(v.lyrics.Get(), v.pos.Get()) })
		ui.ScrollView().Label("歌詞").Style(s.Grow(1), s.MinHeight(0), s.Padding(8)).Children(func() {
			var rows []ui.Element
			for i, line := range v.lyrics.Peek() {
				label := line.Text
				if label == "" {
					label = "♪"
				}
				rows = append(rows, ui.ButtonBase().Label(label).OnClick(func() { v.seek(line.Time) }).
					Style(s.Width(s.Fill), s.Padding(8), s.Radius(12), s.Justify(s.Start), text(20, 30, 700),
						s.Hover(s.Background(s.RGBA(128, 128, 128, 0.12))),
						s.TextColor(func() s.Color {
							if now.Get() == i {
								return v.scheme().Primary
							}
							return v.scheme().OnSurfaceVariant.Alpha(0.6)
						}), fade).
					Children(func() { ui.Text(label).Style(s.Grow(1), s.Basis(0)) }))
			}
			ui.Watch(now.Get, func(i, _ int) {
				if i >= 0 && i < len(rows) {
					rows[i].ScrollIntoView(ui.ScrollIntoViewOptions{Align: s.Center, Animation: &ui.Smooth})
				}
			})
		})
	})
}

func (v *view) playerBar() {
	ui.Row().Style(s.Height(112), s.NoShrink(true), s.Margin(8), s.Padding(0, 16), s.Gap(16), s.Radius(32), s.Align(s.Center),
		s.Background(v.col(func(c Scheme) s.Color { return c.ContainerHigh })), fade,
	).Children(func() {
		ui.Row().Style(s.Width(300), s.NoShrink(true), s.Gap(12), s.Align(s.Center)).Children(func() {
			ui.Show(func() bool { return v.current().ID != "" }, func() {
				ui.ButtonBase().Label("再生中画面を開く").Tooltip("再生中画面を開く").OnClick(v.openNow).Style(s.NoShrink(true), s.Radius(16)).Children(func() {
					v.cover(func() string { return v.current().Thumb }, func() float32 { return barArtwork }, 16, barArtwork*2, coverFlight)
				})
				ui.Column().Style(s.Grow(1), s.Basis(0), s.MinWidth(0)).Children(func() {
					// 曲名からアルバムに移動する
					ui.DynamicOn(func() string { return v.current().ID }, func(string) {
						t := ui.Untrack(v.current)
						ui.Row().Style(titleMedium, s.MinWidth(0)).Children(func() { v.link(Link{t.Album.ID, t.Title}, KindAlbum) })
						ui.Show(func() bool { return v.playErr.Get() != "" }, func() {
							ui.Text(v.playErr).Style(s.MaxLines(2), s.TextColor(v.col(func(c Scheme) s.Color { return c.Error })))
						}, func() { v.links(t.Artists, "") })
					})
				})
				ui.DynamicOn(func() string { return v.current().ID }, func(string) { v.likeButton(ui.Untrack(v.current)) })
			})
		})
		ui.Column().Style(s.Grow(1), s.Basis(0), s.MinWidth(0), s.Gap(4), s.Align(s.Center)).Children(func() {
			v.transport(1)
			ui.Row().Style(s.Width(s.Fill), s.Gap(12), s.Align(s.Center), bodySmall, s.FontFeatures("tnum"),
				s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSurfaceVariant }))).Children(func() {
				ui.Text(func() string { return formatTime(int(v.pos.Get())) })
				v.seekBar()
				ui.Text(func() string { return formatTime(int(v.dur.Get())) })
			})
		})
		ui.Row().Style(s.Width(300), s.NoShrink(true), s.Gap(8), s.Justify(s.End), s.Align(s.Center)).Children(func() {
			v.muteButton()
			v.volumeSlider(s.Width(120))
			v.panelButton("キュー", icQueue, panelQueue)
			v.panelButton("歌詞", icLyrics, panelLyrics)
		})
	})
}

// transport のkは大きさの倍率
func (v *view) transport(k float32) {
	ui.Row().Style(s.Gap(8*k), s.Justify(s.Center), s.Align(s.Center)).Children(func() {
		v.toggle(func() string {
			if v.shuffle.Get() {
				return "シャッフル: オン"
			}
			return "シャッフル: オフ"
		}, func() *ui.SVG { return icShuffle }, v.shuffle.Get, 40*k, v.toggleShuffle)
		v.tonalButton("前の曲", icPrev, 48*k, v.previous)
		v.playButton(k)
		v.tonalButton("次の曲", icNext, 48*k, v.next)
		v.toggle(func() string {
			return [...]string{"リピート: オフ", "リピート: すべて", "リピート: 1曲"}[v.repeat.Get()]
		}, func() *ui.SVG {
			if v.repeat.Get() == RepeatOne {
				return icRepeat1
			}
			return icRepeat
		}, func() bool { return v.repeat.Get() != RepeatOff }, 40*k, v.cycleRepeat)
	})
}

func (v *view) muteButton() {
	v.toggle(func() string {
		if v.muted.Get() {
			return "ミュート解除"
		}
		return "ミュート"
	}, func() *ui.SVG {
		if v.muted.Get() || v.volume.Get() == 0 {
			return icVolOff
		}
		return icVolume
	}, func() bool { return false }, 40, func() {
		v.muted.Set(!v.muted.Peek())
		v.applyVolume()
	})
}

func (v *view) tonalButton(label string, svg *ui.SVG, size float32, click func()) ui.Element {
	return ui.ButtonBase().Label(label).Tooltip(label).OnClick(click).Style(s.Width(size), s.Height(size), s.Radius(size/2), s.Justify(s.Center),
		s.Background(v.col(func(c Scheme) s.Color { return c.SecondaryContainer })),
		s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSecondaryContainer })),
		s.Hover(s.Opacity(0.9)), s.Pressed(s.Radius(size/4)),
		ui.Animate(&ui.Transition{Colors: true, Radius: true, Animation: springFast}),
	).Children(func() { ui.Icon(svg).Style(s.Width(max(24, size/2)), s.Height(max(24, size/2))) })
}

// playButton は再生中は角丸四角、停止中は丸に変形する
func (v *view) playButton(k float32) {
	size := func(on, off float32) func() float32 {
		return func() float32 {
			if v.playing.Get() {
				return on * k
			}
			return off * k
		}
	}
	label := func() string {
		if v.playing.Get() {
			return "一時停止"
		}
		return "再生"
	}
	ui.ButtonBase().Label(label).Tooltip(label).OnClick(v.togglePlay).Style(
		s.Width(size(88, 72)), s.Height(56*k), s.Radius(size(16, 28)), s.Justify(s.Center),
		s.Background(v.col(func(c Scheme) s.Color { return c.Primary })),
		s.TextColor(v.col(func(c Scheme) s.Color { return c.OnPrimary })), s.Hover(s.Opacity(0.9)),
		ui.Animate(&ui.Transition{Colors: true, Radius: true, Width: true, Animation: springFast}),
	).Children(func() {
		ui.Show(v.loading, func() { ui.Spinner().Style(s.Width(28*k), s.Height(28*k)) }, func() {
			ui.Icon(func() *ui.SVG {
				if v.playing.Get() {
					return icPause
				}
				return icPlay
			}).Style(s.Width(32*k), s.Height(32*k))
		})
	})
}

func (v *view) panelButton(label string, svg *ui.SVG, id int) {
	v.toggle(fixed(label), func() *ui.SVG { return svg }, func() bool { return v.panel.Get() == id }, 40, func() {
		if v.panel.Peek() == id {
			v.panel.Set(panelClosed)
			return
		}
		v.panel.Set(id)
	})
}

func fixed(label string) func() string { return func() string { return label } }

// toggle はオンの間だけ背景が付くアイコンのボタン
func (v *view) toggle(label func() string, svg func() *ui.SVG, on func() bool, size float32, click func()) {
	ui.ButtonBase().Label(label).Tooltip(label).Checked(on).OnClick(click).Style(
		s.Width(size), s.Height(size), s.Radius(size/2), s.Justify(s.Center), s.NoShrink(true),
		s.TextColor(func() s.Color {
			if on() {
				return v.scheme().OnSecondaryContainer
			}
			return v.scheme().OnSurface
		}),
		s.Background(func() s.Color {
			if on() {
				return v.scheme().SecondaryContainer
			}
			return s.Transparent
		}), s.Hover(s.Opacity(0.75)), fade,
	).Children(func() { ui.Icon(svg).Style(s.Width(size*0.6), s.Height(size*0.6)) })
}

func (v *view) likeButton(t Track) {
	if t.ID == "" {
		return
	}
	liked := func() bool { return v.lib.Get().liked(t.ID) }
	v.heart(liked, func() { v.edit(func(l *Library) { l.toggleLike(t) }) })
}

func (v *view) heart(on func() bool, click func()) {
	label := func() string {
		if on() {
			return "お気に入りから削除"
		}
		return "お気に入りに追加"
	}
	ui.ButtonBase().Label(label).Tooltip(label).Checked(on).OnClick(click).Style(
		s.Width(40), s.Height(40), s.Radius(20), s.Justify(s.Center), s.NoShrink(true),
		s.Hover(s.Background(s.RGBA(128, 128, 128, 0.12))), fade,
	).Children(func() {
		ui.Icon(func() *ui.SVG {
			if on() {
				return icLiked
			}
			return icLike
		}).Style(s.Width(24), s.Height(24))
	})
}

const handleGap = 4

// seekBar は再生中だけ波打つ
func (v *view) seekBar() {
	amp := ui.Spring(func() float32 {
		if v.playing.Get() {
			return 3
		}
		return 0
	}, ui.SpringOptions{Stiffness: 380, Damping: 31.2, Mass: 1})
	bar := ui.SliderBase(v.pos, 0, func() float64 { return max(v.dur.Get(), 1) }).Label("再生位置")
	bar.OnPointer(func(e ui.PointerEvent) {
		switch e.Kind {
		case ui.PointerPress:
			v.seeking = e.Button == 0
		case ui.PointerRelease, ui.PointerCancel:
			if v.seeking {
				// スライダー自身の処理が値を確定した後に移動する
				v.post(func() { v.seeking = false; v.seek(v.pos.Peek()) })
			}
		}
	})
	bar.OnKey(func(e ui.KeyEvent) bool {
		step := map[ui.Key]float64{ui.KeyLeft: -5, ui.KeyRight: 5}[e.Key]
		if step == 0 || e.Mods != 0 {
			return false
		}
		v.seek(v.pos.Peek() + step)
		return true
	})
	bar.Style(s.Grow(1), s.Height(24), s.Cursor(s.CursorPointer)).Draw(func(p *ui.Painter, r ui.Rect) {
		c := ui.Untrack(v.scheme)
		y, value := r.Y+r.H/2, float32(v.pos.Peek()/max(v.dur.Peek(), 1))
		handle := r.X + r.W*min(max(value, 0), 1)
		a := amp.Peek()
		if a > 0.01 && !p.ReduceMotion() {
			p.AnimationFrameRate(60)
		}
		// 1周期40px、1秒に約1.7周期進む
		phase := float64(p.Now().UnixMilli()%60000) / 1000 * 1.7 * 2 * math.Pi
		if end := handle - 4 - handleGap; end > r.X+2 {
			var pts [][2]float32
			for x := r.X + 2; ; x += 2 {
				x = min(x, end)
				pts = append(pts, [2]float32{x, y + a*float32(math.Sin(float64(x-r.X)/40*2*math.Pi-phase))})
				if x == end {
					break
				}
			}
			p.StrokePolyline(pts, 4, c.Primary)
		}
		if start := handle + 2 + handleGap; start < r.X+r.W {
			p.Fill(ui.Rect{X: start, Y: y - 2, W: r.X + r.W - start, H: 4}, c.SecondaryContainer, 2)
			p.Fill(ui.Rect{X: r.X + r.W - 4, Y: y - 2, W: 4, H: 4}, c.Primary, 2)
		}
		p.Fill(ui.Rect{X: handle - 2, Y: y - 10, W: 4, H: 20}, c.Primary, 2)
	})
	ui.Effect(func() { v.pos.Get(); v.dur.Get(); v.scheme(); amp.Get(); bar.Repaint() })
}

func (v *view) volumeSlider(width s.Attr) {
	bar := ui.SliderBase(v.volume, 0, 1).Label("音量")
	bar.Style(width, s.Height(48), s.Cursor(s.CursorPointer)).Draw(func(p *ui.Painter, r ui.Rect) {
		c := ui.Untrack(v.scheme)
		y, x0, w := r.Y+r.H/2, r.X+2, r.W-4
		level := float32(v.volume.Peek())
		if v.muted.Peek() {
			level = 0
		}
		handle := x0 + w*level
		if end := handle - 2 - handleGap; end-x0 >= 2 {
			p.FillRadii(ui.Rect{X: x0, Y: y - 8, W: end - x0, H: 16}, [4]float32{8, 2, 2, 8}, c.Primary)
		}
		if start := handle + 2 + handleGap; x0+w-start >= 2 {
			p.FillRadii(ui.Rect{X: start, Y: y - 8, W: x0 + w - start, H: 16}, [4]float32{2, 8, 8, 2}, c.SecondaryContainer)
		}
		p.Fill(ui.Rect{X: handle - 2, Y: y - 22, W: 4, H: 44}, c.Primary, 2)
	})
	ui.Effect(func() { v.volume.Get(); v.muted.Get(); v.scheme(); bar.Repaint() })
}
