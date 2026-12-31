package main

import (
	"cmp"
	"strconv"

	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

type settingRow struct {
	title, note string
	// 設定に応じて変わる説明
	live func(Settings) string
	// 切り替えの項目だけが持つ
	key string
	on  func(Settings) bool
	// 切り替え以外の項目の右側に置く
	control func()
}

func (v *view) settingsPage(p *Page) {
	button := func(label string, svg *ui.SVG, click func()) func() {
		return func() { v.pill(label, svg, false, 40, click) }
	}
	st := v.settings
	ui.ScrollView().TrackScroll(p.scroll).Label("設定").Style(s.Grow(1), s.MinHeight(0), s.Padding(0, 32, 32, 32), s.Align(s.Stretch)).Children(func() {
		v.settingsSection("再生",
			settingRow{title: "関連曲の自動追加", note: "キューの残りが少なくなると、関連する曲を追加します",
				key: "radio", on: func(st Settings) bool { return st.Radio }},
			settingRow{title: "再生履歴の記録", note: "30秒以上(短い曲は半分以上)聞いた曲を、最近再生した曲とクイックピックに使います",
				key: "history", on: func(st Settings) bool { return st.History }},
		)
		v.settingsSection("表示",
			settingRow{title: "テーマ", note: "システムに合わせるか、明るさを固定します", control: func() {
				v.segments([]string{"システム", "ライト", "ダーク"}, []string{"System", "Light", "Dark"},
					func() string { return v.memo.Get().Appearance }, func(value string) { v.setSetting("appearance", value) })
			}},
			settingRow{title: "ジャケットに合わせた配色", note: "再生中の曲のジャケットから配色を作ります",
				key: "artwork_color", on: func(st Settings) bool { return st.ArtworkColor }},
			settingRow{title: "動画を非表示", note: "アーティストやプレイリストのページ、自動追加する曲などから動画を除きます",
				key: "hide_videos", on: func(st Settings) bool { return st.HideVideos }},
			settingRow{title: "ホームを毎回更新", note: "オフの場合、30分間は同じ内容を表示します",
				key: "reshuffle_home", on: func(st Settings) bool { return st.ReshuffleHome }},
			settingRow{title: "動きを減らす", note: "画面の切り替えやスクロールのアニメーションを省きます",
				key: "reduce_motion", on: func(st Settings) bool { return st.ReduceMotion }},
		)
		v.settingsSection("歌詞",
			settingRow{title: "LRCLIBの同期歌詞", note: "曲名やアーティスト名をLRCLIBに送信します。オフの場合はYouTube Musicの歌詞を表示します",
				key: "lrclib", on: func(st Settings) bool { return st.LRCLIB }},
		)
		v.settingsSection("ListenBrainz",
			settingRow{title: "スクロブル", note: "ユーザートークンを設定すると、聞いた曲の情報を送信します",
				key: "scrobble", on: func(st Settings) bool { return st.Scrobble }},
			settingRow{title: "ユーザートークン", live: func(st Settings) string {
				if st.Token == "" {
					return "スクロブルに必要です"
				}
				return "設定済みです"
			},
				control: button("変更", icEdit, func() { v.dialog.Set(&dialog{kind: dialogToken, name: st().Token}) })},
			settingRow{title: "インスタンス", live: func(st Settings) string { return cmp.Or(st.Server, listenBrainz) },
				control: button("変更", icEdit, func() { v.dialog.Set(&dialog{kind: dialogServer, name: st().Server}) })},
		)
		v.settingsSection("データ",
			settingRow{title: "画像キャッシュの上限", note: "大きくすると、画像の再読み込みが減ります", control: func() {
				v.segments([]string{"48MB", "96MB", "192MB"}, []string{"48", "96", "192"},
					func() string { return strconv.Itoa(v.memo.Get().ImageCacheMB) },
					func(value string) {
						mb, _ := strconv.Atoi(value)
						v.setSetting("image_cache_mb", mb)
					})
			}},
			settingRow{title: "取得した情報のキャッシュ", note: "ページを次の表示で取得し直します",
				control: button("消去", icDelete, func() {
					v.cache.clear()
					v.toast("キャッシュを消去しました")
				})},
			settingRow{title: "再生履歴", note: "最近再生した曲の一覧をすべて消去します",
				control: button("消去", icDelete, func() { v.dialog.Set(&dialog{kind: dialogClearHistory}) })},
			settingRow{title: "yt-dlpとDeno", note: "曲を再生できない場合は、更新を確認してください",
				control: button("更新を確認", icRepeat, v.updateTools)},
		)
		if v.updater.kind != installManaged {
			v.settingsSection("アップデート",
				settingRow{title: "起動時に更新を確認", note: "新しいバージョンがあれば知らせます",
					key: "check_updates", on: func(st Settings) bool { return st.CheckUpdates }},
				settingRow{title: "aburio", live: func(Settings) string { return v.updateNote() }, control: func() {
					ui.DynamicOn(v.updateLabel, func(label string) {
						v.pill(label, icRepeat, false, 40, v.updateButton).Disabled(func() bool { return v.update.Get().busy() }).
							Style(s.Disabled(s.Opacity(0.38)))
					})
				}},
			)
		}
		ui.Text("aburio "+version).Style(bodySmall, s.Padding(32, 0, 0, 0),
			s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSurfaceVariant })))
	})
}

func (v *view) settingsSection(title string, rows ...settingRow) {
	ui.Text(title).Style(headline, s.Padding(24, 0, 12, 0))
	ui.Column().Style(s.Gap(2), s.MaxWidth(720)).Children(func() {
		for i, r := range rows {
			v.settingRow(r, i == 0, i == len(rows)-1)
		}
	})
}

func (v *view) settingRow(r settingRow, first, last bool) {
	top, bottom := float32(4), float32(4)
	if first {
		top = 16
	}
	if last {
		bottom = 16
	}
	style := s.Of(s.Width(s.Fill), s.MinHeight(72), s.Padding(12, 16), s.Gap(16), s.Align(s.Center), s.Justify(s.Start),
		s.Radius(top, top, bottom, bottom), s.Background(v.col(func(c Scheme) s.Color { return c.Container })))
	body := func() {
		ui.Column().Style(s.Grow(1), s.Basis(0), s.MinWidth(0)).Children(func() {
			ui.Text(r.title).Style(titleMedium)
			ui.Text(func() string {
				if r.live != nil {
					return r.live(v.memo.Get())
				}
				return r.note
			}).Style(bodySmall, s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSurfaceVariant })))
		})
	}
	if r.key == "" {
		ui.Row().Style(style).Children(func() {
			body()
			r.control()
		})
		return
	}
	on := func() bool { return r.on(v.memo.Get()) }
	// 行全体を押して切り替える
	ui.ButtonBase().Role(ui.RoleSwitch).Label(r.title).Description(r.note).Checked(on).
		OnClick(func() { v.setSetting(r.key, !r.on(v.settings())) }).
		Style(style, s.Hover(s.Opacity(0.85)), fade).
		Children(func() {
			body()
			v.knob(on)
		})
}

// knob はスイッチの見た目。つまみはオンで大きくなる
func (v *view) knob(on func() bool) {
	pos := ui.Spring(func() float32 {
		if on() {
			return 1
		}
		return 0
	}, springFast.Spring)
	box := ui.Box().Style(s.Width(52), s.Height(32), s.NoShrink(true))
	box.Draw(func(p *ui.Painter, r ui.Rect) {
		c := ui.Untrack(v.scheme)
		x := min(max(pos.Peek(), 0), 1)
		track, thumb := c.OnSurfaceVariant, c.ContainerHigh
		if x > 0.5 {
			track, thumb = c.Primary, c.OnPrimary
		}
		p.Fill(r, track, 16)
		if x <= 0.5 {
			p.Fill(ui.Rect{X: r.X + 2, Y: r.Y + 2, W: r.W - 4, H: r.H - 4}, thumb, 14)
			thumb = track
		}
		size := 16 + 8*x
		p.Fill(ui.Rect{X: r.X + 16 + 20*x - size/2, Y: r.Y + (r.H-size)/2, W: size, H: size}, thumb, size/2)
	})
	ui.Effect(func() { pos.Get(); v.scheme(); box.Repaint() })
}

// segments は1つだけ選ぶボタンの並び
func (v *view) segments(labels, values []string, now func() string, choose func(string)) {
	ui.Row().Role(ui.RoleRadioGroup).Style(s.Gap(2), s.NoShrink(true)).Children(func() {
		for i, value := range values {
			on := func() bool { return now() == value }
			v.segment(labels[i], on, func() { choose(value) }).Role(ui.RoleRadio).Style(s.Padding(0, 16))
		}
	})
}
