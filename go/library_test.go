package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/egoist/mygo/audio"
	"github.com/egoist/mygo/ui"
)

func tracks(ids string) []Track {
	var out []Track
	for _, id := range ids {
		out = append(out, Track{ID: string(id), Title: "曲" + string(id), Artists: yoasobi, Duration: 200})
	}
	return out
}

func ids(tracks []Track) string {
	var b strings.Builder
	for _, t := range tracks {
		b.WriteString(t.ID)
	}
	return b.String()
}

func TestQueueShuffle(t *testing.T) {
	q := Queue{Shuffle: true}
	q.replace(tracks("abcdefghij"), 7)
	if q.Index != 0 || q.Tracks[0].ID != "h" || len(q.Tracks) != 10 {
		t.Fatalf("%d %s", q.Index, ids(q.Tracks))
	}
	q.append(tracks("ak")...)
	q.playNext(tracks("x")[0])
	q.toggleShuffle()
	if got := ids(q.Tracks); got != "abcdefghxijk" || q.Index != 7 {
		t.Errorf("元の並び: %s %d", got, q.Index)
	}
	q.toggleShuffle()
	if got := ids(q.Tracks); !strings.HasPrefix(got, "abcdefgh") || len(got) != 12 {
		t.Errorf("再生済みの曲が動いた: %s", got)
	}
}

func TestQueueRepeat(t *testing.T) {
	q := Queue{}
	q.replace(tracks("ab"), 1)
	if q.advance(true) {
		t.Error("最後で止まらない")
	}
	q.Repeat = RepeatOne
	if !q.advance(true) || q.Index != 1 {
		t.Error("1曲リピート")
	}
	q.Repeat = RepeatAll
	if !q.advance(false) || q.Index != 0 || !q.back() || q.Index != 1 {
		t.Error("全曲リピート")
	}
}

func TestQueueEdit(t *testing.T) {
	q := Queue{}
	q.replace(tracks("abcd"), 1)
	before := q.Tracks
	for _, c := range []struct {
		from, to int
		want     string
		index    int
	}{{1, 4, "acdb", 3}, {0, 4, "cdba", 2}, {3, 0, "acdb", 3}} {
		q.move(c.from, c.to)
		if ids(q.Tracks) != c.want || q.Index != c.index {
			t.Errorf("%d→%d: %s %d", c.from, c.to, ids(q.Tracks), q.Index)
		}
	}
	q.remove(3)
	q.remove(0)
	if ids(q.Tracks) != "cdb" || q.Index != 2 {
		t.Errorf("削除: %s %d", ids(q.Tracks), q.Index)
	}
	if ids(before) != "abcd" {
		t.Error("表示中のスライスを書き換えた")
	}
}

func TestLibraryFile(t *testing.T) {
	dir := t.TempDir()
	rust := `{"settings":{"history":false,"listenbrainz_token":"x"},"likes":[{"id":"a","title":"t","artists":[{"id":null,"name":"n"}],"album":null,"duration":null,"thumb":""}],"volume":0.5,"playlists":[{"id":4,"name":"p","tracks":[]}]}`
	old := filepath.Join(dir, "library.json")
	if err := os.WriteFile(old, []byte(rust), 0o600); err != nil {
		t.Fatal(err)
	}
	l, path, err := loadLibrary(dir)
	if err != nil || l.settings().History || !l.settings().Radio || !l.liked("a") || l.Volume != 0.5 {
		t.Fatalf("%+v %v", l, err)
	}
	if p := l.createPlaylist("q", append(tracks("ab"), tracks("a")...)); p.ID != 5 || ids(p.Tracks) != "ab" {
		t.Errorf("%+v", p)
	}
	l.toggleLike(Track{ID: "z"})
	if err := l.save(path); err != nil {
		t.Fatal(err)
	}
	if data, _ := os.ReadFile(old); string(data) != rust {
		t.Error("Rust版のファイルが変わった")
	}
	again, _, err := loadLibrary(dir)
	if err != nil || ids(again.Likes) != "za" || len(again.Playlists) != 2 || !strings.Contains(string(again.Settings), "listenbrainz_token") {
		t.Errorf("%+v %v", again, err)
	}
	data, _ := os.ReadFile(path)
	if strings.Contains(string(data), "null") {
		t.Errorf("Rust版で読めない: %s", data)
	}
	if err := os.WriteFile(path, []byte("{"), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, path, err := loadLibrary(dir); err == nil || path != "" {
		t.Error("壊れたファイルを上書きしてしまう")
	}
}

func TestPlaylistID(t *testing.T) {
	for in, want := range map[string]string{
		"https://music.youtube.com/playlist?list=PL1&si=x": "PL1", " youtube.com/watch?v=a&list=PL2 ": "PL2",
		"https://example.com/?list=PL3": "", "PL4": "",
	} {
		if got := playlistID(in); got != want {
			t.Errorf("%s: %q", in, got)
		}
	}
}

// offline は再生と関連曲の取得をしない
func offline(a *App) {
	a.lib.Set(&Library{Settings: []byte(`{"radio":false}`)})
}

func drag(t *testing.T, tt *ui.Tester, from, to string) {
	t.Helper()
	a, ok1 := tt.Find(from)
	b, ok2 := tt.Find(to)
	if !ok1 || !ok2 {
		t.Fatalf("%q %qがない: %q", from, to, tt.Texts())
	}
	tt.Drag(ui.Point{X: a.X + 5, Y: a.Y + a.H/2}, ui.Point{X: b.X + 5, Y: b.Y + b.H + 14})
	tt.Advance(time.Second)
}

func TestLibraryView(t *testing.T) {
	a := newApp()
	offline(a)
	tt := ui.NewTester(a.view, 1280, 820)
	do := func(label string) {
		t.Helper()
		tt.Advance(time.Second)
		if err := tt.Click(label); err != nil {
			t.Fatalf("%v: %q", err, tt.Texts())
		}
		tt.Advance(time.Second)
	}
	do("新規作成")
	tt.Type("朝")
	do("作成")
	if p := a.lib.Peek().Playlists; len(p) != 1 || p[0].Name != "朝" {
		t.Fatalf("%+v", p)
	}
	a.edit(func(l *Library) {
		l.History = tracks("h")
		l.updatePlaylist(1, func(p *Playlist) { p.Tracks = tracks("abc") })
	})
	do("朝")
	drag(t, tt, "曲a", "曲b")
	if got := ids(a.lib.Peek().Playlists[0].Tracks); got != "bac" {
		t.Errorf("並べ替え: %s", got)
	}
	do("お気に入りに追加")
	if got := ids(a.lib.Peek().Likes); got != "b" {
		t.Errorf("お気に入り: %s", got)
	}
	if err := tt.RightClick("曲c"); err != nil {
		t.Fatal(err)
	}
	do("プレイリストから削除")
	if got := ids(a.lib.Peek().Playlists[0].Tracks); got != "ba" {
		t.Errorf("削除: %s", got)
	}
	do("プレイリストを削除")
	tt.Key(0, ui.KeyEscape)
	tt.Advance(time.Second)
	if len(a.lib.Peek().Playlists) != 1 || a.dialog.Peek() != nil || len(a.pages.Peek()) != 2 {
		t.Error("Escで取り消せない")
	}
	do("プレイリストを削除")
	do("削除")
	if len(a.lib.Peek().Playlists) != 0 || len(a.pages.Peek()) != 1 {
		t.Error("プレイリストが残った")
	}
	do("消去")
	do("キャンセル")
	if len(a.lib.Peek().History) != 1 {
		t.Error("履歴が消えた")
	}
	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("追従しない読み取り: %v", u)
	}
}

func TestQueueView(t *testing.T) {
	a := newApp()
	offline(a)
	tt := ui.NewTester(a.view, 1280, 820)
	a.q.replace(tracks("abcd"), 1)
	a.sync()
	tt.Advance(time.Second)
	drag(t, tt, "曲a", "曲c")
	if ids(a.q.Tracks) != "bcad" || a.index.Peek() != 0 {
		t.Errorf("並べ替え: %s %d", ids(a.q.Tracks), a.index.Peek())
	}
	for _, label := range []string{"キューから削除", "シャッフル: オフ", "リピート: オフ", "リピート: すべて"} {
		if err := tt.Click(label); err != nil {
			t.Fatal(err)
		}
		tt.Advance(time.Second)
	}
	if len(a.q.Tracks) != 3 || indexOf(a.q.Tracks, "c") >= 0 || !a.q.Shuffle || a.q.Repeat != RepeatOne {
		t.Errorf("%+v", a.q)
	}
	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("追従しない読み取り: %v", u)
	}
}

func TestRepeatOneAndHistory(t *testing.T) {
	a := newApp()
	offline(a)
	ui.NewTester(a.view, 1280, 820)
	a.q.replace(tracks("a"), 0)
	a.q.Repeat = RepeatOne
	a.sync()
	a.start(audio.NewSound(8000, 1, make([]float32, 8000*4)).NewPlayer())
	defer a.closePlayer()
	a.player.SetVolume(0)
	a.player.Seek(3 * time.Second)
	a.ended()
	if a.player == nil || !a.playing.Peek() || a.pos.Peek() != 0 {
		t.Error("同じ曲に戻らない")
	}
	a.countListened(-1)
	a.countListened(50)
	for range 3 {
		a.countListened(0.9)
	}
	if ids(a.lib.Peek().History) != "a" {
		t.Errorf("履歴: %s", ids(a.lib.Peek().History))
	}
}
