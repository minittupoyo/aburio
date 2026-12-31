package main

import (
	"bytes"
	"context"
	"errors"
	"net/http"
	"os"
	"strings"
	"testing"
	"time"

	"github.com/egoist/mygo/audio"
	"github.com/egoist/mygo/ui"
)

type localOnly struct{}

func (localOnly) RoundTrip(r *http.Request) (*http.Response, error) {
	if r.URL.Hostname() == "127.0.0.1" {
		return http.DefaultTransport.RoundTrip(r)
	}
	return nil, errors.New("テスト中は通信しない")
}

func TestMain(m *testing.M) {
	if os.Getenv("ABURIO_ONLINE") == "" && os.Getenv("ABURIO_SHOT") == "" {
		httpClient.Transport = localOnly{}
		toolsClient.Transport = localOnly{}
		// 利用者のyt-dlpとDenoに触れない
		os.Setenv("ABURIO_YTDLP", "yt-dlp")
		os.Setenv("ABURIO_DENO", "deno")
	}
	os.Exit(m.Run())
}

func online(t *testing.T) {
	t.Helper()
	if os.Getenv("ABURIO_ONLINE") == "" {
		t.Skip("ABURIO_ONLINE=1で実行する")
	}
	t.Parallel()
}

func TestLRC(t *testing.T) {
	lines := parseLRC("[ar:x]\n[00:10.50]b\n[00:01.00][00:20.00]a\n")
	if len(lines) != 3 || lines[1] != (Line{10.5, "b"}) {
		t.Fatalf("%v", lines)
	}
	for pos, want := range map[float64]int{0: -1, 1: 0, 15: 1, 99: 2} {
		if got := currentLine(lines, pos); got != want {
			t.Errorf("%v: %d, want %d", pos, got, want)
		}
	}
}

func TestResizeThumb(t *testing.T) {
	if got := resizeThumb("https://x/abc=w60-h60-l90-rj", 544); got != "https://x/abc=w544-h544-l90-rj" {
		t.Error(got)
	}
	if u := "https://i.ytimg.com/vi/a/hq.jpg?sqp=x"; resizeThumb(u, 544) != u {
		t.Error("ytimgのURLが変わった")
	}
}

func TestDefaultScheme(t *testing.T) {
	c := defaultSchemes().Dark
	t.Logf("primary %v secondaryContainer %v surface %v high %v", c.Primary, c.SecondaryContainer, c.Surface, c.ContainerHigh)
}

var yoasobi = []Link{{"UCyoasobi", "YOASOBI"}}

// show は通信せずにページを開く
func show(a *App, r Route, c *Collection) {
	a.cache.put(r, c)
	a.open(r)
}

func TestView(t *testing.T) {
	a := newApp()
	tt := ui.NewTester(a.view, 1280, 820)
	tt.SetDark(true)
	show(a, Route{Kind: KindSearch, ID: "x"}, &Collection{Tracks: []Track{
		{ID: "a", Title: "夜に駆ける", Artists: yoasobi, Duration: 261},
		{ID: "b", Title: "アイドル", Artists: yoasobi, Duration: 213},
	}})
	a.q.replace([]Track{{ID: "b", Title: "アイドル", Artists: yoasobi, Duration: 213}}, 0)
	a.sync()
	a.dur.Set(213)
	a.setPos(80)
	a.playing.Set(true)
	a.lyrics.Set([]Line{{0, "一行目"}, {60, "二行目"}, {120, "三行目"}})
	tt.Advance(time.Second)
	if err := tt.Click("歌詞"); err != nil {
		t.Fatal(err)
	}
	tt.Advance(time.Second)
	for _, want := range []string{"夜に駆ける", "二行目", "1:20", "3:33"} {
		if !tt.HasText(want) {
			t.Errorf("%qがない: %q", want, tt.Texts())
		}
	}
	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("追従しない読み取り: %v", u)
	}
}

func TestOnlineSearchRadioLyrics(t *testing.T) {
	online(t)
	ctx := context.Background()
	found, err := search(ctx, "YOASOBI 夜に駆ける")
	if err != nil || len(found.Tracks) == 0 || len(found.Shelves) != 3 {
		t.Fatal(found, err)
	}
	tracks := found.Tracks
	if tr := tracks[0]; tr.Duration == 0 || tr.Album.ID == "" || !strings.HasPrefix(tr.Thumb, "https://") {
		t.Errorf("欠けた項目がある: %+v", tr)
	}
	more, err := radio(ctx, tracks[0].ID)
	if err != nil || len(more) < 10 {
		t.Errorf("ラジオ: %d曲 %v", len(more), err)
	}
	lines, err := fetchLyrics(ctx, tracks[0])
	if err != nil || len(lines) < 10 {
		t.Errorf("歌詞: %d行 %v", len(lines), err)
	}
	cover, err := fetchBytes(ctx, resizeThumb(tracks[0].Thumb, 544))
	if err != nil {
		t.Fatal(err)
	}
	if _, err := schemesFromImage(cover); err != nil {
		t.Error(err)
	}
}

func TestOnlinePlaysAndSeeks(t *testing.T) {
	online(t)
	start := time.Now()
	data, err := fetchAudio(context.Background(), "dQw4w9WgXcQ")
	if err != nil {
		t.Fatal(err)
	}
	t.Logf("取得 %v, %dバイト", time.Since(start), len(data))
	p, err := audio.OpenStream(bytes.NewReader(data))
	if err != nil {
		t.Fatal(err)
	}
	defer p.Close()
	ended := make(chan struct{}, 1)
	p.OnEnd(func() { ended <- struct{}{} })
	p.SetVolume(0).Play()
	time.Sleep(2 * time.Second)
	if pos := p.Position(); pos < time.Second {
		t.Errorf("位置 %v", pos)
	}
	if d := p.Duration(); d < 200*time.Second {
		t.Errorf("長さ %v", d)
	}
	p.Seek(120 * time.Second)
	time.Sleep(2 * time.Second)
	if pos := p.Position(); pos < 121*time.Second || pos > 125*time.Second {
		t.Errorf("シーク後の位置 %v", pos)
	}
	p.Seek(p.Duration() - time.Second)
	select {
	case <-ended:
	case <-time.After(5 * time.Second):
		t.Error("終わりが通知されない")
	}
	if err := audio.Err(); err != nil {
		t.Error("音声出力:", err)
	}
	if err := p.Err(); err != nil {
		t.Error(err)
	}
}

func TestSeekAndKeys(t *testing.T) {
	a := newApp()
	tt := ui.NewTester(a.view, 1280, 820)
	a.q.replace([]Track{{ID: "a", Title: "曲", Artists: []Link{{Name: "歌手"}}, Duration: 200}}, 0)
	a.sync()
	a.start(audio.NewSound(8000, 1, make([]float32, 8000*200)).NewPlayer())
	defer a.closePlayer()
	a.setPlaying(false)
	tt.Advance(time.Second)

	near := func(what string, want float64) {
		t.Helper()
		tt.Advance(time.Second)
		if got := a.player.Position().Seconds(); got < want-2 || got > want+2 {
			t.Errorf("%s: %v秒, want %v", what, got, want)
		}
	}
	r, ok := tt.Find("再生位置")
	if !ok {
		t.Fatal("シークバーがない")
	}
	y := r.Y + r.H/2
	tt.Drag(ui.Point{X: r.X + r.W/4, Y: y}, ui.Point{X: r.X + r.W/2, Y: y})
	near("ドラッグ", 100)
	tt.Key(0, ui.KeyRight)
	near("右キー", 105)

	if err := tt.Focus("検索"); err != nil {
		t.Fatal(err)
	}
	tt.Type("a b")
	tt.Key(0, ui.KeySpace)
	if a.playing.Peek() || !strings.HasPrefix(a.query.Peek(), "a b") {
		t.Errorf("入力中のキーが再生操作になった: %q", a.query.Peek())
	}
}
