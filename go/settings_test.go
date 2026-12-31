package main

import (
	"bytes"
	"context"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"image"
	"net/http"
	"net/http/httptest"
	"os/exec"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/egoist/mygo/ui"
)

// wav は無音の音声データ
func wav(secs int) []byte {
	const rate = 8000
	size := uint32(rate * secs * 2)
	var b bytes.Buffer
	b.WriteString("RIFF")
	for _, v := range []any{36 + size, []byte("WAVEfmt "), uint32(16), uint16(1), uint16(1), uint32(rate), uint32(rate * 2), uint16(2), uint16(16), []byte("data"), size} {
		binary.Write(&b, binary.LittleEndian, v)
	}
	b.Write(make([]byte, size))
	return b.Bytes()
}

// waitFor は別のgoroutineの結果が画面側に届くのを待つ
func waitFor(t *testing.T, tt *ui.Tester, what string, ok func() bool) {
	t.Helper()
	for range 200 {
		tt.Advance(200 * time.Millisecond)
		if ok() {
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	t.Fatalf("%sにならない", what)
}

func TestPrefetch(t *testing.T) {
	a := newApp()
	offline(a)
	var mu sync.Mutex
	var calls string
	fail := map[string]bool{"b": true}
	a.fetch = func(ctx context.Context, id string) ([]byte, error) {
		mu.Lock()
		defer mu.Unlock()
		calls += id
		if fail[id] {
			fail[id] = false
			return nil, errors.New("失敗")
		}
		return wav(60), nil
	}
	fetched := func() string { mu.Lock(); defer mu.Unlock(); return calls }
	tt := ui.NewTester(a.view, 1280, 820)
	defer a.closePlayer()
	a.volume.Set(0)
	a.playTracks(tracks("abcd"), 0)
	waitFor(t, tt, "先読み", func() bool { return fetched() == "ab" })
	waitFor(t, tt, "先読みの完了", func() bool { return a.ahead != nil && a.ahead.id == "b" })
	<-a.ahead.done

	a.ended()
	waitFor(t, tt, "失敗した先読みの取り直し", func() bool { return a.playing.Peek() && a.q.Index == 1 && fetched() == "abbc" })
	<-a.ahead.done
	a.ended()
	waitFor(t, tt, "先読みの利用", func() bool { return a.playing.Peek() && a.q.Index == 2 && fetched() == "abbcd" })

	a.playNext(tracks("x")[0])
	waitFor(t, tt, "次の曲の変更", func() bool { return fetched() == "abbcdx" && a.ahead.id == "x" })
	a.playAt(a.q.Index)
	waitFor(t, tt, "同じ曲の再生", func() bool { return a.playing.Peek() })
	if fetched() != "abbcdx" {
		t.Errorf("取得し直した: %s", fetched())
	}
}

func TestSettings(t *testing.T) {
	l := &Library{Settings: []byte(`{"check_updates":false,"history":false}`)}
	if st := l.settings(); st.History || !st.LRCLIB || st.Appearance != "System" || st.ImageCacheMB != 96 {
		t.Errorf("%+v", st)
	}
	if err := l.set("appearance", "Dark"); err != nil {
		t.Fatal(err)
	}
	if got := string(l.Settings); got != `{"appearance":"Dark","check_updates":false,"history":false}` {
		t.Error(got)
	}
}

func TestSettingsView(t *testing.T) {
	a := newApp()
	offline(a)
	tt := ui.NewTester(a.view, 1280, 1600)
	do := func(label string) {
		t.Helper()
		tt.Advance(time.Second)
		if err := tt.Click(label); err != nil {
			t.Fatalf("%v: %q", err, tt.Texts())
		}
		tt.Advance(time.Second)
	}
	do("設定")
	do("再生履歴の記録")
	do("動きを減らす")
	do("192MB")
	if st := a.settings(); st.History || !st.ReduceMotion || st.ImageCacheMB != 192 || st.Radio {
		t.Errorf("%+v", st)
	}
	if !tt.Checked("動きを減らす") || tt.Checked("再生履歴の記録") {
		t.Error("スイッチの表示が合わない")
	}
	if !tt.HasText("スクロブルに必要です") || !tt.HasText(listenBrainz) {
		t.Error("ListenBrainzの状態がない")
	}
	a.setSetting("listenbrainz_token", "x")
	tt.Advance(time.Second)
	if !tt.HasText("設定済みです") {
		t.Error("トークンの状態が変わらない")
	}
	images.setLimit(96 << 20)
	show(a, Route{Kind: KindPlaylist, ID: "p"}, &Collection{Kind: KindPlaylist, Tracks: []Track{{ID: "v", Title: "動画の曲", Video: true}, {ID: "s", Title: "音源の曲"}}})
	tt.Advance(time.Second)
	if !tt.HasText("動画の曲") {
		t.Fatal("動画がない")
	}
	a.setSetting("hide_videos", true)
	tt.Advance(time.Second)
	if tt.HasText("動画の曲") || !tt.HasText("音源の曲") {
		t.Error("動画が隠れない")
	}
	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("追従しない読み取り: %v", u)
	}
}

func TestScrobble(t *testing.T) {
	got := make(chan string, 10)
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		var body struct {
			Type    string `json:"listen_type"`
			Payload []struct {
				At   int64 `json:"listened_at"`
				Meta struct {
					Artist string `json:"artist_name"`
					Track  string `json:"track_name"`
				} `json:"track_metadata"`
			}
		}
		if r.Method == "GET" {
			fmt.Fprintf(w, `{"valid":%v,"user_name":"u"}`, r.Header.Get("Authorization") == "Token tok")
			return
		}
		if err := json.NewDecoder(r.Body).Decode(&body); err != nil {
			t.Error(err)
		}
		p := body.Payload[0]
		got <- fmt.Sprint(r.URL.Path, " ", r.Header.Get("Authorization"), " ", body.Type, " ", p.Meta.Artist, " ", p.Meta.Track, " ", p.At > 0)
	}))
	defer server.Close()

	a := newApp()
	offline(a)
	ui.NewTester(a.view, 1280, 820)
	a.setSetting("listenbrainz_url", server.URL)
	a.q.replace(tracks("a"), 0)
	a.sync()
	a.dur.Set(4)
	listen := func() {
		a.listened = 0
		for range 6 {
			a.countListened(0.5)
		}
	}
	listen()
	a.setSetting("listenbrainz_token", "tok")
	a.setSetting("scrobble", false)
	listen()
	a.setSetting("scrobble", true)
	listen()
	seen := map[string]bool{}
	for range 2 {
		select {
		case g := <-got:
			seen[g] = true
		case <-time.After(5 * time.Second):
			t.Fatal("送信されない")
		}
	}
	for _, want := range []string{"playing_now YOASOBI 曲a false", "single YOASOBI 曲a true"} {
		if !seen["/1/submit-listens Token tok "+want] {
			t.Errorf("%sがない: %v", want, seen)
		}
	}
	time.Sleep(200 * time.Millisecond)
	if len(got) > 0 {
		t.Errorf("余分な送信: %s", <-got)
	}
	acc, _ := a.settings().account()
	if user, err := acc.validate(t.Context()); user != "u" || err != nil {
		t.Error(user, err)
	}
	acc.token = "bad"
	if _, err := acc.validate(t.Context()); err == nil {
		t.Error("無効なトークンが通る")
	}
}

func TestNormalizeServer(t *testing.T) {
	for in, want := range map[string]string{
		" ": listenBrainz, "example.com/apis/listenbrainz/1/": "https://example.com/apis/listenbrainz", "http://localhost:4110/": "http://localhost:4110",
	} {
		if got, err := normalizeServer(in); got != want || err != nil {
			t.Error(in, got, err)
		}
	}
	if _, err := normalizeServer("ftp://example.com"); err == nil {
		t.Error("ftpが通る")
	}
}

func TestImageCache(t *testing.T) {
	c := &imageCache{byURL: map[string]*cachedImage{}, limit: 1000}
	for _, url := range []string{"a", "b"} {
		c.put(url, ui.NewBitmap(image.NewRGBA(image.Rect(0, 0, 10, 10))))
	}
	c.get("a")
	c.put("c", ui.NewBitmap(image.NewRGBA(image.Rect(0, 0, 10, 10))))
	if c.get("b") != nil || c.get("a") == nil || c.get("c") == nil || c.total != 800 {
		t.Errorf("%v %d", c.byURL, c.total)
	}
}

func TestFindHash(t *testing.T) {
	x, y := strings.Repeat("a", 64), strings.Repeat("B", 64)
	if got := findHash(y+"  yt-dlp\n"+x+"  yt-dlp_linux\n", "yt-dlp_linux"); got != x {
		t.Error(got)
	}
	if got := findHash("\nAlgorithm : SHA256\nHash      : "+y+"\nPath      : C:\\x.zip\n", "x.zip"); got != strings.ToLower(y) {
		t.Error(got)
	}
	if got := findHash("", "x.zip"); got != "" {
		t.Error(got)
	}
}

func TestOnlineTools(t *testing.T) {
	online(t)
	dir := t.TempDir()
	ytdlp, deno, err := installTools(dir, false, true, true)
	if err != nil {
		t.Fatal(err)
	}
	for _, path := range []string{ytdlp, deno} {
		out, err := exec.Command(path, "--version").Output()
		t.Logf("%s %v", bytes.TrimSpace(out), err)
		if err != nil {
			t.Error(err)
		}
	}
	start := time.Now()
	if _, _, err := installTools(dir, true, true, true); err != nil || time.Since(start) > 10*time.Second {
		t.Error("最新なのに取得し直した", err)
	}
}

func TestOnlinePlainLyrics(t *testing.T) {
	online(t)
	lines, plain, err := findLyrics(t.Context(), Track{ID: "dQw4w9WgXcQ"}, false)
	if err != nil || len(lines) > 0 || !strings.Contains(plain, "strangers to love") {
		t.Errorf("%d行 %.40q %v", len(lines), plain, err)
	}
}
