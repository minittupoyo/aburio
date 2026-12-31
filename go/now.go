package main

import (
	"time"

	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

const (
	// 画面の高さのうちジャケット以外が使う分
	nowReserved   = 412
	nowMinWidth   = 400
	nowArtworkMin = 192
	nowArtworkMax = 640
	nowArtworkPx  = 1080
	barArtwork    = 64
)

type coverMatch struct{}

// coverFlight は下部のプレイヤーと再生中画面の間でジャケットを移動させる
var coverFlight = ui.Animate(&ui.Transition{
	Match: coverMatch{}, Fly: true, ScaleContent: true,
	Animation: ui.Animation{Spring: ui.SpringOptions{Stiffness: 380, Damping: 31.2, Mass: 1}},
})

func (a *App) openNow() {
	if a.q.Index >= len(a.q.Tracks) {
		return
	}
	// 開いていたパネルのタブを引き継ぐ
	if p := a.panel.Peek(); p != panelClosed {
		a.nowTab.Set(p)
	}
	a.now.Set(true)
}

func (v *view) nowPanelWidth() float32 {
	return min(max(v.size.Get().Width*0.4, 340), 560)
}

func (v *view) nowArtworkSize() float32 {
	win := v.size.Get()
	return max(min(win.Width-v.nowPanelWidth()-160, win.Height-nowReserved, nowArtworkMax), nowArtworkMin)
}

func (v *view) nowPlaying() {
	size := ui.NewMemo(v.nowArtworkSize)
	enter := ui.Keyframes([]ui.Keyframe{{}, {At: 250 * time.Millisecond, Value: 1, Ease: ui.EaseOut}})
	rise := ui.Keyframes([]ui.Keyframe{{Value: 24}, {At: 250 * time.Millisecond, Ease: ui.EaseOut}})
	menu := func(m *ui.Menu) { v.trackMenu(ui.Untrack(v.current), nil)(m) }

	ui.Column().Label("再生中").ContextMenu(menu).Style(s.Grow(1), s.Basis(0), s.MinWidth(0), s.Align(s.Center), s.Justify(s.Center), s.Gap(16),
		s.Padding(0, 0, 16, 0)).Children(func() {
		v.cover(func() string { return v.current().Thumb }, size.Get, 28, nowArtworkPx, coverFlight)
		ui.Column().Style(s.Width(func() float32 { return max(size.Get(), nowMinWidth) }), s.Gap(16), s.NoShrink(true)).
			Style(ui.LivePose(ui.AnimatedPose{Y: rise}), s.Opacity(enter.Get)).Children(func() {
			ui.DynamicOn(func() string { return v.current().ID }, func(string) { v.nowDetails(ui.Untrack(v.current)) })
			ui.Column().Style(s.Gap(12)).Children(func() {
				ui.Column().Children(func() {
					ui.Row().Children(v.seekBar)
					ui.Row().Style(s.Justify(s.SpaceBetween), bodySmall, s.FontFeatures("tnum"),
						s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSurfaceVariant }))).Children(func() {
						ui.Text(func() string { return formatTime(int(v.pos.Get())) })
						ui.Text(func() string { return formatTime(int(v.dur.Get())) })
					})
				})
				v.transport(4. / 3)
				ui.Row().Style(s.Gap(8), s.Align(s.Center)).Children(func() {
					v.muteButton()
					v.volumeSlider(s.Grow(1))
				})
			})
		})
	})
	v.sidePanel(v.nowTab, v.nowPanelWidth)
}

func (v *view) nowDetails(t Track) {
	ui.Row().Style(s.Gap(12), s.Align(s.Center)).Children(func() {
		ui.Column().Style(s.Grow(1), s.Basis(0), s.MinWidth(0)).Children(func() {
			ui.Text(t.Title).Style(text(28, 36, 700), s.SingleLine(true)).TooltipTruncated()
			ui.Show(func() bool { return v.playErr.Get() != "" }, func() {
				ui.Text(v.playErr).Style(s.MaxLines(2), s.TextColor(v.col(func(c Scheme) s.Color { return c.Error })))
			}, func() {
				ui.Row().Style(bodyLarge, s.MinWidth(0)).Children(func() { v.links(t.Artists, "") })
				if t.Album.Name != "" {
					ui.Row().Style(s.MinWidth(0), s.TextColor(v.col(func(c Scheme) s.Color { return c.OnSurfaceVariant }))).
						Children(func() { v.link(t.Album, KindAlbum) })
				}
			})
		})
		v.likeButton(t)
	})
}
