package main

import (
	"sync"
	"testing"
	"time"

	"github.com/egoist/mygo/ui"
)

func by(id, artist string) Track {
	return Track{ID: id, Title: "曲" + id, Artists: []Link{{Name: artist}}}
}

func TestQuickSeeds(t *testing.T) {
	video := by("5", "d")
	video.Video = true
	l := &Library{History: []Track{by("1", "a"), by("2", "a"), by("3", "b")}, Likes: []Track{by("3", "b"), by("4", "c"), video}}
	for range 20 {
		seeds := quickSeedTracks(l, true)
		if len(seeds) != 3 || indexOf(seeds, "3") < 0 || indexOf(seeds, "4") < 0 {
			t.Fatal(ids(seeds))
		}
	}
	if n := len(quickSeedTracks(l, false)); n != 4 {
		t.Error(n)
	}
}

func TestQuickMix(t *testing.T) {
	radios := [][]Track{{by("s", "a"), by("1", "a"), by("2", "a")}, {by("1", "a"), by("3", "a"), by("4", "b")}}
	got := quickMix(radios, []Track{by("s", "a")})
	if len(got) != 3 || got[0].ID != "1" || got[1].ID != "3" || got[2].ID != "4" {
		t.Error(ids(got))
	}
}

func TestHomeView(t *testing.T) {
	a := newApp()
	offline(a)
	card := Card{Kind: KindPlaylist, ID: "p", Title: "棚の中"}
	a.cache.put(Route{Kind: KindHome}, &Collection{Kind: KindHome, Tracks: []Track{by("q", "a")}, Shelves: []Shelf{{Title: newAlbums, Cards: []Card{card}}}})
	a.cache.put(Route{Kind: KindExplore}, &Collection{Kind: KindExplore, Genres: []Genre{{"g", "J-Pop", 0xff8000}}})
	a.cache.put(Route{KindGenre, "g", "J-Pop"}, &Collection{Kind: KindGenre, Title: "J-Pop", Shelves: []Shelf{{Title: "同じ", Cards: []Card{card}}, {Title: "同じ", Cards: []Card{card}}}})
	tt := ui.NewTester(a.view, 1280, 820)
	do := func(label, want string) {
		t.Helper()
		tt.Advance(time.Second)
		if err := tt.Click(label); err != nil {
			t.Fatalf("%v: %q", err, tt.Texts())
		}
		tt.Advance(time.Second)
		if !tt.HasText(want) {
			t.Fatalf("%sがない: %q", want, tt.Texts())
		}
	}
	do("ホーム", "クイックピック")
	do("探索", "ムードとジャンル")
	do("J-Pop", "同じ")
	if !tt.Checked("探索") || tt.Checked("ホーム") {
		t.Error("選択中の行き先が合わない")
	}
	do("ライブラリ", "ライブラリ")
	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("追従しない読み取り: %v", u)
	}
}

func TestOnlineHome(t *testing.T) {
	online(t)
	home, err := fetchHome(t.Context(), []Track{{ID: "dQw4w9WgXcQ"}, {ID: "x8VYWazR5mE"}}, false)
	if err != nil || len(home.Tracks) != quickSize || len(home.Shelves) != 3 || home.partial {
		t.Fatalf("%+v %v", home, err)
	}
	for _, sh := range home.Shelves {
		t.Log(sh.Title, len(sh.Cards), sh.Cards[0].Title)
	}
	explore, err := fetchExplore(t.Context())
	if err != nil || len(explore.Genres) < 20 || len(explore.Shelves) != 1 {
		t.Fatalf("%+v %v", explore, err)
	}
	var wg sync.WaitGroup
	slots := make(chan struct{}, 6)
	for _, g := range explore.Genres {
		wg.Go(func() {
			slots <- struct{}{}
			defer func() { <-slots }()
			if c, err := fetchGenre(t.Context(), g.ID, g.Name); err != nil || len(c.Shelves) == 0 {
				t.Errorf("%s: %v", g.Name, err)
			}
		})
	}
	wg.Wait()
}
