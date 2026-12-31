package main

import (
	"context"
	"fmt"
	"strings"

	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

const maxImport = 5000

type dialogKind int

const (
	dialogCreate dialogKind = iota
	dialogAdd
	dialogRename
	dialogDelete
	dialogClearHistory
	dialogImport
	dialogToken
	dialogServer
)

type dialog struct {
	kind  dialogKind
	track Track
	// 対象のプレイリスト
	id   uint64
	name string
}

func (a *App) closeDialog() { a.dialog.Set(nil) }

func (a *App) createPlaylist(name string, tracks ...Track) {
	a.edit(func(l *Library) { l.createPlaylist(name, tracks) })
	a.toast("「" + name + "」を作成しました")
	a.closeDialog()
}

func (a *App) addToPlaylist(p Playlist, t Track) {
	if indexOf(p.Tracks, t.ID) >= 0 {
		a.toast("「" + p.Name + "」に追加済みです")
	} else {
		a.edit(func(l *Library) {
			l.updatePlaylist(p.ID, func(p *Playlist) { p.Tracks = append(p.Tracks, t) })
		})
		a.toast("「" + p.Name + "」に追加しました")
	}
	a.closeDialog()
}

func (a *App) deletePlaylist(id uint64) {
	a.closePages(localRoute(id))
	a.edit(func(l *Library) {
		var rest []Playlist
		for _, p := range l.Playlists {
			if p.ID != id {
				rest = append(rest, p)
			}
		}
		l.Playlists = rest
	})
	a.closeDialog()
}

func (a *App) importPlaylist(url string) {
	id := playlistID(url)
	if id == "" {
		a.toast("プレイリストのURLではありません")
		return
	}
	a.closeDialog()
	a.toast("プレイリストを読み込んでいます")
	hide := a.settings().HideVideos
	go func() {
		c, err := fetchPlaylist(context.Background(), id, maxImport)
		a.post(func() {
			if err != nil {
				a.toast("プレイリストを読み込めません: " + err.Error())
				return
			}
			tracks := c.Tracks
			if hide {
				tracks = withoutVideos(tracks)
			}
			if len(tracks) == 0 {
				a.toast("「" + c.Title + "」に追加できる曲がありません")
				return
			}
			count := 0
			a.edit(func(l *Library) { count = len(l.createPlaylist(c.Title, tracks).Tracks) })
			a.toast(fmt.Sprintf("「%s」をインポートしました(%d曲)", c.Title, count))
		})
	}()
}

func (v *view) dialogs() {
	ui.DialogFor(v.dialog, func(d *dialog, panel ui.Element) {
		title := map[dialogKind]string{
			dialogCreate: "プレイリストを作成", dialogAdd: "プレイリストに追加", dialogRename: "名前を変更",
			dialogDelete: "プレイリストを削除", dialogClearHistory: "再生履歴を消去", dialogImport: "プレイリストをインポート",
			dialogToken: "ユーザートークン", dialogServer: "インスタンス",
		}[d.kind]
		panel.Label(title).Style(s.Width(400), s.Padding(24), s.Gap(16), s.Radius(28), bodyMedium,
			s.Background(v.col(func(c Scheme) s.Color { return c.ContainerHigh })))
		ui.Text(title).Style(headline)

		note := func(text string) {
			ui.Text(text).Style(s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSurfaceVariant })))
		}
		buttons := func(label string, svg *ui.SVG, danger bool, run func()) {
			ui.Row().Style(s.Justify(s.End), s.Gap(8)).Children(func() {
				v.pill("キャンセル", nil, false, 40, v.closeDialog)
				ok := v.pill(label, svg, true, 40, run)
				if danger {
					ok.Style(s.Background(v.col(func(c Scheme) s.Color { return c.Error })),
						s.TextColor(v.col(func(c Scheme) s.Color { return c.OnError })))
				}
			})
		}
		field := func(placeholder, button string, svg *ui.SVG, submit func(string)) {
			name := ui.NewSignal(d.name)
			run := func() {
				// 空欄での保存は設定の解除
				clearable := d.kind == dialogToken || d.kind == dialogServer
				if text := strings.TrimSpace(name.Peek()); text != "" || clearable {
					submit(text)
				}
			}
			input := ui.TextInput(name).Placeholder(placeholder).Password(d.kind == dialogToken).OnSubmit(run).Label(placeholder).Style(
				s.Height(56), s.Padding(0, 20), s.Radius(28), s.BorderWidth(0), bodyLarge, s.Focused(s.BorderWidth(0)),
				s.Background(v.col(func(c Scheme) s.Color { return c.Container })))
			input.Focus()
			buttons(button, svg, false, run)
		}
		const newName = "新しいプレイリストの名前"
		switch d.kind {
		case dialogCreate:
			field(newName, "作成", icAdd, func(name string) { v.createPlaylist(name) })
		case dialogAdd:
			v.playlistTargets(d.track)
			field(newName, "作成", icAdd, func(name string) { v.createPlaylist(name, d.track) })
		case dialogRename:
			field(newName, "変更", icEdit, func(name string) {
				v.edit(func(l *Library) { l.updatePlaylist(d.id, func(p *Playlist) { p.Name = name }) })
				v.closeDialog()
			})
		case dialogImport:
			note("公開または限定公開のプレイリストを読み込めます。")
			field("YouTubeのプレイリストのURL", "インポート", icAddTo, v.importPlaylist)
		case dialogToken:
			note("ListenBrainzの設定ページで確認できます。空欄で保存すると送信を停止します。")
			field("ユーザートークン", "保存", icEdit, v.saveToken)
		case dialogServer:
			note("APIのURLを入力します。空欄で保存すると公式サーバーを使います。")
			field(listenBrainz, "保存", icEdit, v.saveServer)
		case dialogDelete:
			note("「" + d.name + "」を削除します。元に戻せません。")
			buttons("削除", icDelete, true, func() { v.deletePlaylist(d.id) })
		case dialogClearHistory:
			note("再生履歴をすべて消去します。元に戻せません。")
			buttons("消去", icDelete, true, func() {
				v.edit(func(l *Library) { l.History = nil })
				v.closeDialog()
				v.toast("再生履歴を消去しました")
			})
		}
	})
}

func (v *view) playlistTargets(t Track) {
	playlists := v.lib.Peek().Playlists
	if len(playlists) == 0 {
		return
	}
	ui.ScrollView().Label("追加先").Style(s.MaxHeight(280), s.Gap(2)).Children(func() {
		for _, p := range playlists {
			ui.ButtonBase().Label(p.Name).OnClick(func() { v.addToPlaylist(p, t) }).Style(
				s.Width(s.Fill), s.NoShrink(true), s.Padding(8), s.Gap(12), s.Radius(16), s.Justify(s.Start), s.Align(s.Center),
				s.Hover(s.Background(s.RGBA(128, 128, 128, 0.12))), fade,
			).Children(func() {
				v.artwork(p.cover, 40, 8)
				ui.Text(p.Name).Style(s.Grow(1), s.Basis(0), s.SingleLine(true)).TooltipTruncated()
			})
		}
	})
}
