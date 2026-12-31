package main

import (
	"github.com/egoist/mygo"
	"github.com/egoist/mygo/ui"
)

func menuIcon(svg *ui.SVG) *mygo.MenuIcon {
	icon, err := mygo.NewMenuIconSVG(svg, true)
	if err != nil {
		panic(err)
	}
	return icon
}

var (
	miNext    = menuIcon(icon("playlist_play"))
	miQueue   = menuIcon(icQueue)
	miAddTo   = menuIcon(icAddTo)
	miLike    = menuIcon(icLike)
	miLiked   = menuIcon(icLiked)
	miLink    = menuIcon(icLink)
	miAlbum   = menuIcon(icon("album"))
	miArtist  = menuIcon(icon("person"))
	miDelete  = menuIcon(icDelete)
	miDequeue = menuIcon(icClose)
)

func (v *view) copyURL(url string) {
	v.clipboard(url)
	v.toast("URLをコピーしました")
}

// trackMenu のextraは表示場所に固有の操作を足す
func (v *view) trackMenu(t Track, extra func(m *ui.Menu)) func(m *ui.Menu) {
	return func(m *ui.Menu) {
		m.Item("次に再生").Icon(miNext).OnClick(func() { v.playNext(t) })
		m.Item("キューに追加").Icon(miQueue).OnClick(func() { v.enqueue(t) })
		m.Item("プレイリストに追加").Icon(miAddTo).OnClick(func() { v.dialog.Set(&dialog{kind: dialogAdd, track: t}) })
		like := func() { v.edit(func(l *Library) { l.toggleLike(t) }) }
		if v.lib.Peek().liked(t.ID) {
			m.Item("お気に入りから削除").Icon(miLiked).OnClick(like)
		} else {
			m.Item("お気に入りに追加").Icon(miLike).OnClick(like)
		}
		m.Item("URLをコピー").Icon(miLink).OnClick(func() { v.copyURL(t.url()) })

		here := ui.Untrack(v.top).route
		if to := (Route{Kind: KindAlbum, ID: t.Album.ID}); to.ID != "" && to != here {
			m.Item("アルバムに移動").Icon(miAlbum).OnClick(func() { v.open(to) })
		}
		for _, artist := range t.Artists {
			to := Route{Kind: KindArtist, ID: artist.ID}
			if to.ID == "" || to == here {
				continue
			}
			label := "アーティストに移動"
			if len(t.Artists) > 1 {
				label = artist.Name + "に移動"
			}
			m.Item(label).Icon(miArtist).OnClick(func() { v.open(to) })
		}
		if extra != nil {
			extra(m)
		}
	}
}
