package main

import (
	"testing"
	"time"

	"github.com/egoist/mygo/ui"
)

func TestNowPlaying(t *testing.T) {
	a := newApp()
	offline(a)
	album := Link{ID: "al", Name: "アルバム名"}
	first := by("a", "歌手")
	first.Album = album
	a.cache.put(Route{Kind: KindAlbum, ID: "al"}, &Collection{Kind: KindAlbum, Title: "アルバムのページ"})
	tt := ui.NewTester(a.view, 1280, 820)
	a.openNow()
	if a.now.Peek() {
		t.Fatal("曲がないのに開く")
	}
	a.q.replace([]Track{first, by("b", "歌手")}, 0)
	a.sync()
	tt.Advance(time.Second)
	do := func(label string) {
		t.Helper()
		if err := tt.Click(label); err != nil {
			t.Fatalf("%v: %q", err, tt.Texts())
		}
		tt.Advance(time.Second)
	}
	open := func() {
		t.Helper()
		do("再生中画面を開く")
		if !a.now.Peek() || !tt.HasText("アルバム名") || tt.HasText("ホーム") {
			t.Fatalf("開かない: %q", tt.Texts())
		}
	}

	a.panel.Set(panelLyrics)
	open()
	if a.nowTab.Peek() != panelLyrics {
		t.Error("タブを引き継がない")
	}
	do("キュー")
	if a.panel.Peek() != panelLyrics || !tt.HasText("曲b") {
		t.Error("元のパネルまで変わる")
	}
	do("ミュート")
	if !a.muted.Peek() {
		t.Error("ミュートされない")
	}
	a.volume.Set(0.5)
	tt.Advance(time.Second)
	if a.muted.Peek() {
		t.Error("音量を変えてもミュートのまま")
	}
	do("再生中画面を閉じる")
	if a.now.Peek() || !tt.HasText("ホーム") {
		t.Error("閉じない")
	}

	open()
	tt.Key(0, ui.KeyEscape)
	tt.Advance(time.Second)
	if a.now.Peek() || len(a.pages.Peek()) != 1 {
		t.Error("Escで閉じない")
	}

	open()
	tt.Key(0, ui.KeySlash)
	tt.Advance(time.Second)
	tt.Type("abc")
	if a.now.Peek() || a.query.Peek() != "abc" {
		t.Errorf("検索欄に移らない: %q", a.query.Peek())
	}

	open()
	do("アルバム名")
	if a.now.Peek() || !tt.HasText("アルバムのページ") {
		t.Error("アルバムに移動しない")
	}
	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("追従しない読み取り: %v", u)
	}
}

func TestNowPlayingFits(t *testing.T) {
	for _, size := range []ui.Size{{Width: 960, Height: 640}, {Width: 1280, Height: 820}, {Width: 2560, Height: 1440}} {
		a := newApp()
		offline(a)
		tt := ui.NewTester(a.view, size.Width, size.Height)
		a.q.replace(tracks("ab"), 0)
		a.sync()
		a.openNow()
		tt.Advance(time.Second)
		for _, label := range []string{"再生中画面を閉じる", "再生位置", "音量", "シャッフル: オフ", "リピート: オフ"} {
			r, ok := tt.Find(label)
			if !ok || r.X < 0 || r.Y < 0 || r.Y+r.H > size.Height || r.X+r.W > size.Width {
				t.Errorf("%vで%sがはみ出す: %v %v", size, label, r, ok)
			}
		}
	}
}
