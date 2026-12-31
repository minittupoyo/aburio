package main

import (
	"bytes"
	"context"
	"fmt"
	"io"
	"log"
	"math"
	"math/rand/v2"
	"net/http"
	"slices"
	"time"

	"github.com/egoist/mygo"
	"github.com/egoist/mygo/audio"
	_ "github.com/egoist/mygo/audio/aac"
	"github.com/egoist/mygo/ui"
)

const (
	panelQueue = iota
	panelLyrics
	panelClosed
)

// App の状態はメインスレッドだけで読み書きする
type App struct {
	post  func(func())
	toast func(string)

	query *ui.Signal[string]
	pages *ui.Signal[[]*Page]
	cache pageCache

	lib     *ui.Signal[*Library]
	libPath string
	// 起動時に知らせること
	notice string
	dialog *ui.Signal[*dialog]

	q Queue
	// qの表示用の写し。syncで更新する
	queue   *ui.Signal[[]Track]
	index   *ui.Signal[int]
	repeat  *ui.Signal[Repeat]
	shuffle *ui.Signal[bool]

	playing *ui.Signal[bool]
	loading *ui.Signal[bool]
	playErr *ui.Signal[string]

	pos, dur, volume *ui.Signal[float64]

	lyrics      *ui.Signal[[]Line]
	lyricsState *ui.Signal[string]
	// 時刻のない歌詞
	plain *ui.Signal[string]
	panel *ui.Signal[int]
	// 再生中画面を開いているかと、そのタブ
	now     *ui.Signal[bool]
	nowTab  *ui.Signal[int]
	muted   *ui.Signal[bool]
	schemes *ui.Signal[Schemes]

	updater *updater
	update  *ui.Signal[updateState]
	quit    func(restart bool)
	// 画面ができた後に1回だけ行うこと
	started func()

	player       *audio.Player
	seeking      bool
	ticked       float64
	cancelTrack  context.CancelFunc
	cancelRadio  context.CancelFunc
	cancelLyrics context.CancelFunc
	// 再生中の曲が変わると取り消される
	trackCtx  context.Context
	fetch     func(context.Context, string) ([]byte, error)
	audio     audioData
	ahead     *prefetch
	startedAt int64
	failures  int
	listened  float64
}

func newApp() *App {
	a := &App{
		toast:        func(m string) { log.Print(m) },
		lib:          ui.NewSignal(newLibrary()),
		dialog:       ui.NewSignal[*dialog](nil),
		repeat:       ui.NewSignal(RepeatOff),
		shuffle:      ui.NewSignal(false),
		query:        ui.NewSignal(""),
		pages:        ui.NewSignalFunc[[]*Page](nil, nil),
		queue:        ui.NewSignalFunc[[]Track](nil, nil),
		index:        ui.NewSignal(0),
		playing:      ui.NewSignal(false),
		loading:      ui.NewSignal(false),
		playErr:      ui.NewSignal(""),
		pos:          ui.NewSignal(0.0),
		dur:          ui.NewSignal(0.0),
		volume:       ui.NewSignal(0.8),
		lyrics:       ui.NewSignalFunc[[]Line](nil, slices.Equal),
		lyricsState:  ui.NewSignal(""),
		plain:        ui.NewSignal(""),
		fetch:        fetchAudio,
		trackCtx:     context.Background(),
		cancelLyrics: func() {},
		panel:        ui.NewSignal(panelQueue),
		now:          ui.NewSignal(false),
		nowTab:       ui.NewSignal(panelQueue),
		muted:        ui.NewSignal(false),
		updater:      &updater{current: version},
		update:       ui.NewSignal(updateState{}),
		quit:         quitApp,
		started:      func() {},
		schemes:      ui.NewSignal(defaultSchemes()),

		cancelTrack: func() {},
		cancelRadio: func() {},
	}
	a.showRoot(Route{Kind: KindLibrary})
	return a
}

// edit はライブラリの写しを変更して保存する
func (a *App) edit(fn func(*Library)) {
	l := *a.lib.Peek()
	fn(&l)
	a.lib.Set(&l)
	a.save()
}

func (a *App) save() {
	if a.libPath == "" {
		return
	}
	l := *a.lib.Peek()
	l.Volume = a.volume.Peek()
	if err := l.save(a.libPath); err != nil {
		a.toast("ライブラリを保存できません: " + err.Error())
	}
}

func (a *App) sync() {
	a.queue.Set(a.q.Tracks)
	a.index.Set(a.q.Index)
	a.repeat.Set(a.q.Repeat)
	a.shuffle.Set(a.q.Shuffle)
}

func (a *App) current() Track {
	if q, i := a.queue.Get(), a.index.Get(); i < len(q) {
		return q[i]
	}
	return Track{}
}

const unavailable = "この曲は再生できません(Premium限定など)"

// playTracks は再生できない曲を除いてキューを入れ替える
func (a *App) playTracks(tracks []Track, index int) {
	var queue []Track
	start := 0
	for i, t := range tracks {
		if t.Unavailable {
			continue
		}
		if i < index {
			start++
		}
		queue = append(queue, t)
	}
	if len(queue) == 0 {
		a.toast(unavailable)
		return
	}
	a.q.replace(queue, start%len(queue))
	a.failures = 0
	a.playCurrent()
}

func (a *App) playAll(tracks []Track) {
	a.q.Shuffle = false
	a.playTracks(tracks, 0)
}

func (a *App) shuffleAll(tracks []Track) {
	a.q.Shuffle = true
	a.playTracks(tracks, rand.IntN(len(tracks)))
}

// playNext は何も再生していなければそのまま再生する
func (a *App) playNext(t Track) {
	switch {
	case t.Unavailable:
		a.toast(unavailable)
	case len(a.q.Tracks) == 0:
		a.playTracks([]Track{t}, 0)
	default:
		a.q.playNext(t)
		a.sync()
		a.toast("次に再生します")
	}
}

func (a *App) enqueue(t Track) {
	switch {
	case t.Unavailable:
		a.toast(unavailable)
	case len(a.q.Tracks) == 0:
		a.playTracks([]Track{t}, 0)
	case indexOf(a.q.Tracks, t.ID) >= 0:
		a.toast("キューに追加済みです")
	default:
		a.q.append(t)
		a.sync()
		a.toast("キューに追加しました")
	}
}

func (a *App) dequeue(i int) {
	a.q.remove(i)
	a.sync()
}

func (a *App) moveInQueue(from, to int) {
	a.q.move(from, to)
	a.sync()
}

func (a *App) toggleShuffle() {
	a.q.toggleShuffle()
	a.sync()
}

func (a *App) cycleRepeat() {
	a.q.Repeat = (a.q.Repeat + 1) % (RepeatOne + 1)
	a.sync()
}

// extendQueue は残りが少なければ関連曲を足す。リピート中は範囲を変えない
func (a *App) extendQueue() {
	a.cancelRadio()
	seed, ok := a.q.current()
	st := a.settings()
	if !ok || !st.Radio || a.q.Repeat != RepeatOff || len(a.q.Tracks) > a.q.Index+2 {
		return
	}
	ctx, cancel := context.WithCancel(context.Background())
	a.cancelRadio = cancel
	go func() {
		more, err := radioFor(ctx, seed, st.HideVideos)
		a.post(func() {
			switch {
			case ctx.Err() != nil:
			case err != nil:
				a.toast("ラジオを取得できません: " + err.Error())
			default:
				a.q.append(more...)
				a.sync()
			}
		})
	}()
}

func (a *App) playAt(i int) {
	if i < 0 || i >= len(a.q.Tracks) {
		return
	}
	a.failures = 0
	a.q.Index = i
	a.playCurrent()
}

func (a *App) playCurrent() {
	a.sync()
	t, ok := a.q.current()
	if !ok {
		return
	}
	a.cancelTrack()
	ctx, cancel := context.WithCancel(context.Background())
	a.cancelTrack, a.trackCtx = cancel, ctx
	a.closePlayer()

	a.listened = 0
	a.loading.Set(true)
	a.playing.Set(false)
	a.playErr.Set("")
	a.setPos(0)
	a.dur.Set(float64(t.Duration))
	a.lyrics.Set(nil)
	a.plain.Set("")
	a.lyricsState.Set("読み込み中…")

	load := a.audioFor(t.ID)
	go func() {
		data, err := load(ctx)
		var p *audio.Player
		if err == nil {
			p, err = audio.OpenStream(bytes.NewReader(data))
		}
		a.post(func() {
			if ctx.Err() != nil {
				if p != nil {
					p.Close()
				}
				return
			}
			a.loading.Set(false)
			if err != nil {
				a.failed(err)
				return
			}
			a.audio = audioData{t.ID, data}
			a.start(p)
			if t.Duration == 0 {
				t.Duration = int(math.Round(a.dur.Peek()))
				a.loadLyrics(t)
			}
		})
	}()
	a.extendQueue()
	st := a.settings()
	go a.loadCover(ctx, t, st.ArtworkColor)
	// 長さが分からない曲は、読み込みが終わってから照合する
	if t.Duration > 0 {
		a.loadLyrics(t)
	}
}

func (a *App) loadLyrics(t Track) {
	a.cancelLyrics()
	ctx, cancel := context.WithCancel(a.trackCtx)
	a.cancelLyrics = cancel
	a.lyrics.Set(nil)
	a.plain.Set("")
	a.lyricsState.Set("読み込み中…")
	lrclib := a.settings().LRCLIB
	go func() {
		lines, plain, err := findLyrics(ctx, t, lrclib)
		a.post(func() {
			if ctx.Err() != nil {
				return
			}
			switch {
			case err != nil:
				a.lyricsState.Set("歌詞を取得できません")
			case len(lines) == 0 && plain == "":
				a.lyricsState.Set("歌詞が見つかりません")
			default:
				a.lyrics.Set(lines)
				a.plain.Set(plain)
				a.lyricsState.Set("")
			}
		})
	}()
}

// failed は次の曲へ進む。続けて失敗する場合は飛ばし続けない
func (a *App) failed(err error) {
	msg := "再生できません: " + err.Error()
	a.failures++
	if a.failures < 3 && a.q.advance(false) {
		a.toast(msg)
		a.playCurrent()
		return
	}
	a.playErr.Set(msg)
	a.lyricsState.Set("")
}

func (a *App) start(p *audio.Player) {
	a.player = p
	a.failures = 0
	a.applyVolume()
	p.SetPrimary(true)
	p.OnEnd(func() {
		a.post(func() {
			if a.player == p {
				a.ended()
			}
		})
	})
	if d := p.Duration(); d > 0 {
		a.dur.Set(d.Seconds())
	}
	p.Play()
	a.playing.Set(true)
	info, _ := mygo.NowPlaying.Info()
	info.Duration, info.State = p.Duration(), mygo.PlaybackPlaying
	info.Position = 0
	mygo.NowPlaying.Set(info)
}

// loadCover はジャケットから配色を作り、OSの再生中表示にも渡す
func (a *App) loadCover(ctx context.Context, t Track, color bool) {
	names := make([]string, len(t.Artists))
	for i, artist := range t.Artists {
		names[i] = artist.Name
	}
	info := mygo.NowPlayingInfo{
		Title: t.Title, Artists: names, Album: t.Album.Name,
		Duration: time.Duration(t.Duration) * time.Second,
		State:    mygo.PlaybackPaused,
		Commands: mygo.MediaPlay | mygo.MediaPause | mygo.MediaNext | mygo.MediaPrevious | mygo.MediaSeek,
	}
	data, err := fetchBytes(ctx, resizeThumb(t.Thumb, 544))
	var c Schemes
	if err == nil {
		info.Artwork = data
		if color {
			c, err = schemesFromImage(data)
		}
	}
	a.post(func() {
		if ctx.Err() != nil {
			return
		}
		if err == nil && color {
			a.schemes.Set(c)
		}
		if a.player != nil {
			info.Position = a.player.Position()
			if a.player.Playing() {
				info.State = mygo.PlaybackPlaying
			}
		}
		mygo.NowPlaying.Set(info)
	})
}

func (a *App) closePlayer() {
	if a.player != nil {
		a.player.Close()
		a.player = nil
	}
}

func (a *App) setPlaying(on bool) {
	if a.player == nil {
		return
	}
	state := mygo.PlaybackPaused
	if on {
		a.player.Play()
		state = mygo.PlaybackPlaying
	} else {
		a.player.Pause()
	}
	a.playing.Set(on)
	mygo.NowPlaying.SetPlayback(state, a.player.Position())
}

func (a *App) togglePlay() { a.setPlaying(!a.playing.Peek()) }

func (a *App) ended() {
	index := a.q.Index
	switch {
	case !a.q.advance(true):
		a.playing.Set(false)
		mygo.NowPlaying.SetPlayback(mygo.PlaybackPaused, 0)
	case a.q.Index == index:
		// 同じ曲の繰り返しは取得し直さない
		a.listened = 0
		a.seek(0)
		a.setPlaying(true)
	default:
		a.playCurrent()
	}
}

func (a *App) next() {
	a.failures = 0
	if a.q.advance(false) {
		a.playCurrent()
	}
}

func (a *App) previous() {
	a.failures = 0
	if a.pos.Peek() > 3 || !a.q.back() {
		a.seek(0)
		return
	}
	a.playCurrent()
}

func (a *App) seek(secs float64) {
	if a.player == nil {
		return
	}
	secs = min(max(secs, 0), max(a.dur.Peek()-0.5, 0))
	to := time.Duration(secs * float64(time.Second))
	a.player.Seek(to)
	a.setPos(secs)
	state := mygo.PlaybackPaused
	if a.playing.Peek() {
		state = mygo.PlaybackPlaying
	}
	mygo.NowPlaying.SetPlayback(state, to)
}

// applyVolume は知覚に合わせて3乗カーブで適用する
func (a *App) applyVolume() {
	if a.player != nil {
		v := a.volume.Peek()
		if a.muted.Peek() {
			v = 0
		}
		a.player.SetVolume(v * v * v)
	}
}

// setPos は再生による更新。スライダーの操作と区別するため値を覚える
func (a *App) setPos(secs float64) {
	a.ticked = secs
	a.pos.Set(secs)
}

func (a *App) tick() {
	if a.player != nil {
		a.prefetchNext()
	}
	if a.player != nil && !a.seeking {
		pos := a.player.Position().Seconds()
		a.countListened(pos - a.pos.Peek())
		a.setPos(pos)
	}
}

// countListened は十分に聞いた時点で履歴に記録する
func (a *App) countListened(delta float64) {
	// 大きな差はシークによるもの
	if delta <= 0 || delta >= 1 {
		return
	}
	before := a.listened
	a.listened += delta
	crossed := func(limit float64) bool { return before < limit && a.listened >= limit }
	if before == 0 {
		a.startedAt = time.Now().Unix()
		a.scrobble(0)
	}
	if crossed(scrobbleThreshold(a.dur.Peek())) {
		a.scrobble(a.startedAt)
	}
	if crossed(listenThreshold(a.dur.Peek())) && a.settings().History {
		if t, ok := a.q.current(); ok {
			a.edit(func(l *Library) { l.record(t) })
		}
	}
}

func (a *App) onMedia(cmd mygo.MediaCommand, pos time.Duration) {
	switch cmd {
	case mygo.MediaPlay:
		a.setPlaying(true)
	case mygo.MediaPause:
		a.setPlaying(false)
	case mygo.MediaNext:
		a.next()
	case mygo.MediaPrevious:
		a.previous()
	case mygo.MediaSeek:
		a.seek(pos.Seconds())
	}
}

func fetchBytes(ctx context.Context, url string) ([]byte, error) {
	req, err := http.NewRequestWithContext(ctx, "GET", url, nil)
	if err != nil {
		return nil, err
	}
	res, err := httpClient.Do(req)
	if err != nil {
		return nil, err
	}
	defer res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("画像: %s", res.Status)
	}
	return io.ReadAll(res.Body)
}
