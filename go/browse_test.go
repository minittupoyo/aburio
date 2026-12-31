package main

import (
	"context"
	"encoding/json"
	"image/png"
	"os"
	"path/filepath"
	"slices"
	"testing"
	"time"

	"github.com/egoist/mygo/ui"
)

func decode(t *testing.T, text string) any {
	t.Helper()
	var v any
	if err := json.Unmarshal([]byte(text), &v); err != nil {
		t.Fatal(err)
	}
	return v
}

func TestParseTracks(t *testing.T) {
	v := decode(t, `[
	{"musicResponsiveListItemRenderer": {
		"playlistItemData": {"videoId": "aaaaaaaaaaa"},
		"flexColumns": [
			{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "曲", "navigationEndpoint": {"watchEndpoint":
				{"watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_ATV"}}}}}]}}},
			{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "歌手"}]}}}],
		"fixedColumns": [{"musicResponsiveListItemFixedColumnRenderer": {"text": {"runs": [{"text": "1:02:03"}]}}}]}},
	{"musicResponsiveListItemRenderer": {
		"musicItemRendererDisplayPolicy": "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT",
		"thumbnail": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": "https://i.ytimg.com/vi/bbbbbbbbbbb/hq.jpg"}]}}},
		"flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "不可"}]}}}]}},
	{"continuationItemRenderer": {}}]`)
	got := parseTracks(v.([]any))
	if len(got) != 2 {
		t.Fatalf("%+v", got)
	}
	if a := got[0]; a.ID != "aaaaaaaaaaa" || a.ArtistNames() != "歌手" || a.Duration != 3723 || a.Video || a.Unavailable {
		t.Errorf("%+v", a)
	}
	if b := got[1]; b.ID != "bbbbbbbbbbb" || !b.Video || !b.Unavailable {
		t.Errorf("%+v", b)
	}
}

func TestPlayTracksSkipsUnavailable(t *testing.T) {
	for start, want := range map[int]string{0: "b", 1: "b", 3: "d"} {
		a := newApp()
		offline(a)
		ui.NewTester(a.view, 1280, 820)
		a.playTracks([]Track{{ID: "a", Unavailable: true}, {ID: "b"}, {ID: "c", Unavailable: true}, {ID: "d"}}, start)
		if got := a.current().ID; got != want || len(a.queue.Peek()) != 2 {
			t.Errorf("%d番目から: %q, want %q", start, got, want)
		}
		a.cancelTrack()
	}
}

func TestPages(t *testing.T) {
	a := newApp()
	tt := ui.NewTester(a.view, 1280, 820)
	songs := make([]Track, 300)
	for i := range songs {
		songs[i] = Track{ID: string(rune('一' + i)), Title: "曲" + string(rune('一'+i)), Artists: yoasobi, Album: Link{"alb", "THE BOOK"}, Duration: 60 + i}
	}
	songs = append(songs, songs[0])
	songs[1].Unavailable = true
	album := Card{Kind: KindAlbum, ID: "alb", Title: "THE BOOK", Subtitle: "2021"}
	show(a, Route{Kind: KindSearch, ID: "x"}, &Collection{Tracks: songs[:3], Shelves: []Shelf{{shelfAlbums, []Card{album}}}})
	a.cache.put(Route{Kind: KindArtist, ID: "UCyoasobi"}, &Collection{
		Kind: KindArtist, ID: "UCyoasobi", Title: "YOASOBI", Subtitle: "チャンネル登録者751万人", Tracks: songs[:2], AllSongs: "all",
	})
	a.cache.put(Route{Kind: KindAlbum, ID: "alb"}, &Collection{
		Kind: KindAlbum, ID: "alb", Title: "THE BOOK", Subtitle: "2021", Artists: yoasobi, Tracks: songs[:2],
	})
	a.cache.put(Route{KindPlaylist, "all", "YOASOBI"}, &Collection{Kind: KindPlaylist, ID: "all", Title: "YOASOBIの曲", Tracks: songs})

	see := func(want string) {
		t.Helper()
		tt.Advance(time.Second)
		if !tt.HasText(want) {
			t.Fatalf("%qがない: %q", want, tt.Texts())
		}
	}
	click := func(label string) {
		t.Helper()
		if err := tt.Click(label); err != nil {
			t.Fatal(err)
		}
	}
	see("2021")
	// 全アルバムに差し替わると棚も変わる
	a.top().data.Set(&Collection{Tracks: songs[:3], Shelves: []Shelf{{shelfAlbums, []Card{album, {Kind: KindAlbum, ID: "b2", Title: "THE BOOK 2"}}}}})
	see("THE BOOK 2")
	click("YOASOBI")
	see("チャンネル登録者751万人")
	click("すべての曲を表示")
	see("YOASOBIの曲")
	if n := len(tt.Texts()); n > 400 {
		t.Errorf("見えない行まで作っている: %d", n)
	}
	a.top().scroll.ScrollTo(0, 1e6)
	see(songs[299].Title)
	tt.Key(0, ui.KeyEscape)
	see("チャンネル登録者751万人")
	click("THE BOOK")
	see("2021")
	click("戻る")
	see("チャンネル登録者751万人")
	click("戻る")
	see("2021")
	click("戻る")
	see("お気に入りの曲")
	if n := len(a.pages.Peek()); n != 1 {
		t.Errorf("履歴が%d件残った", n)
	}
	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("追従しない読み取り: %v", u)
	}
}

func TestOnlinePages(t *testing.T) {
	online(t)
	ctx := context.Background()
	album, err := fetchPage(ctx, Route{Kind: KindAlbum, ID: "MPREb_a5PIYyducZQ"})
	if err != nil {
		t.Fatal(err)
	}
	if len(album.Tracks) == 0 || slices.ContainsFunc(album.Tracks, func(t Track) bool { return t.Video || t.Duration == 0 || len(t.Artists) == 0 }) {
		t.Errorf("アルバム: %+v", album.Tracks)
	}
	artist, err := fetchPage(ctx, Route{Kind: KindArtist, ID: "UCI6B8NkZKqlFWoiC_xE-hzA"})
	if err != nil {
		t.Fatal(err)
	}
	full, err := fetchAlbums(ctx, artist)
	if err != nil {
		t.Fatal(err)
	}
	if len(artist.Queue) < 50 || len(full.Shelves) != 4 || len(full.Shelves[1].Cards) <= len(artist.Shelves[1].Cards) {
		t.Errorf("アーティスト: キュー%d曲、棚%d", len(artist.Queue), len(full.Shelves))
	}
	list, err := fetchPage(ctx, Route{Kind: KindPlaylist, ID: "PLH8SlvExlZpESVwF5uiYLVKI9NCQTSlHO"})
	if err != nil {
		t.Fatal(err)
	}
	if len(list.Tracks) <= 100 || list.Title == "" || list.Subtitle == "" {
		t.Errorf("プレイリスト: %d曲 %q %q", len(list.Tracks), list.Title, list.Subtitle)
	}
	if _, err := fetchPage(ctx, Route{Kind: KindAlbum, ID: "MPREb_xxxxxxxxxxx"}); err == nil {
		t.Error("存在しないアルバムがエラーにならない")
	}
}

// ABURIO_SHOT=フォルダで各ページの見た目を保存する
func TestOnlineShots(t *testing.T) {
	dir := os.Getenv("ABURIO_SHOT")
	if dir == "" {
		t.Skip("ABURIO_SHOT=フォルダで実行する")
	}
	for name, dark := range map[string]bool{"light": false, "dark": true} {
		a := newApp()
		tt := ui.NewTester(a.view, 960, 640)
		tt.SetDark(dark)
		c, err := fetchPage(context.Background(), Route{Kind: KindArtist, ID: "UCI6B8NkZKqlFWoiC_xE-hzA"})
		if err != nil {
			t.Fatal(err)
		}
		show(a, Route{Kind: KindArtist, ID: c.ID}, c)
		tt.Advance(time.Second)
		f, err := os.Create(filepath.Join(dir, name+".png"))
		if err != nil {
			t.Fatal(err)
		}
		if err := png.Encode(f, tt.Image()); err != nil {
			t.Error(err)
		}
		f.Close()
	}
}
