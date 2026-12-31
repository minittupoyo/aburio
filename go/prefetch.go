package main

import "context"

type audioData struct {
	id   string
	data []byte
}

// prefetch は裏で取得している次の曲。data とerrはdoneが閉じてから読む
type prefetch struct {
	audioData
	err    error
	done   chan struct{}
	cancel context.CancelFunc
}

// prefetchNext は次の曲を取得しておく。キューの変更で次の曲が変われば取り直す
func (a *App) prefetchNext() {
	now, _ := a.q.current()
	t, ok := a.q.upcoming()
	if !ok || t.ID == now.ID || a.ahead != nil && a.ahead.id == t.ID {
		return
	}
	a.dropPrefetch()
	ctx, cancel := context.WithCancel(context.Background())
	p := &prefetch{audioData: audioData{id: t.ID}, done: make(chan struct{}), cancel: cancel}
	a.ahead = p
	go func() {
		p.data, p.err = a.fetch(ctx, t.ID)
		close(p.done)
	}()
}

func (a *App) dropPrefetch() {
	if a.ahead != nil {
		a.ahead.cancel()
		a.ahead = nil
	}
}

// audioFor は手元か先読みの音声を使い、なければ取得する関数を返す
func (a *App) audioFor(id string) func(context.Context) ([]byte, error) {
	if a.audio.id == id {
		data := a.audio.data
		return func(context.Context) ([]byte, error) { return data, nil }
	}
	p := a.ahead
	if p == nil || p.id != id {
		a.dropPrefetch()
		return func(ctx context.Context) ([]byte, error) { return a.fetch(ctx, id) }
	}
	a.ahead = nil
	return func(ctx context.Context) ([]byte, error) {
		defer p.cancel()
		select {
		case <-p.done:
			if p.err == nil {
				return p.data, nil
			}
			// 先読みに失敗していたら取り直す
			return a.fetch(ctx, id)
		case <-ctx.Done():
			return nil, ctx.Err()
		}
	}
}
