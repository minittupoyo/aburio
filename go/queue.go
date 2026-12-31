package main

import (
	"math/rand/v2"
	"slices"

	"github.com/egoist/mygo/ui"
)

type Repeat int

const (
	RepeatOff Repeat = iota
	RepeatAll
	RepeatOne
)

// Queue の操作はTracksを書き換えず、新しいスライスに置き換える
type Queue struct {
	Tracks  []Track
	Index   int
	Repeat  Repeat
	Shuffle bool
	// シャッフル前の並び。シャッフル中だけ持つ
	original []Track
}

func (q *Queue) current() (Track, bool) {
	if q.Index < len(q.Tracks) {
		return q.Tracks[q.Index], true
	}
	return Track{}, false
}

func indexOf(tracks []Track, id string) int {
	return slices.IndexFunc(tracks, func(t Track) bool { return t.ID == id })
}

func (q *Queue) replace(tracks []Track, index int) {
	q.Tracks, q.Index, q.original = slices.Clone(tracks), max(min(index, len(tracks)-1), 0), nil
	if q.Shuffle && len(tracks) > 0 {
		q.original = slices.Clone(tracks)
		// 開始曲より前の曲も再生されるように、先頭へ移してから混ぜる
		q.Tracks, q.Index = ui.MoveItems(q.Tracks, []int{q.Index}, 0), 0
		q.shuffleUpcoming()
	}
}

func (q *Queue) shuffleUpcoming() {
	rest := q.Tracks[min(q.Index+1, len(q.Tracks)):]
	rand.Shuffle(len(rest), func(i, j int) { rest[i], rest[j] = rest[j], rest[i] })
}

func (q *Queue) toggleShuffle() {
	q.Shuffle = !q.Shuffle
	if q.Shuffle {
		q.original, q.Tracks = q.Tracks, slices.Clone(q.Tracks)
		q.shuffleUpcoming()
		return
	}
	if t, ok := q.current(); ok {
		q.Tracks, q.Index = q.original, max(indexOf(q.original, t.ID), 0)
	}
	q.original = nil
}

// append はキューにない曲だけを足す
func (q *Queue) append(tracks ...Track) {
	q.Tracks = slices.Clone(q.Tracks)
	for _, t := range tracks {
		if t.Unavailable || indexOf(q.Tracks, t.ID) >= 0 {
			continue
		}
		q.Tracks = append(q.Tracks, t)
		if q.Shuffle {
			q.original = append(q.original, t)
		}
	}
}

func (q *Queue) playNext(t Track) {
	if now, ok := q.current(); ok && q.Shuffle {
		q.original = slices.Insert(slices.Clone(q.original), indexOf(q.original, now.ID)+1, t)
	}
	q.Tracks = slices.Insert(slices.Clone(q.Tracks), min(q.Index+1, len(q.Tracks)), t)
}

// remove は再生中の曲以外を外す
func (q *Queue) remove(at int) {
	if at < 0 || at >= len(q.Tracks) || at == q.Index {
		return
	}
	if i := indexOf(q.original, q.Tracks[at].ID); i >= 0 {
		q.original = slices.Delete(slices.Clone(q.original), i, i+1)
	}
	q.Tracks = slices.Delete(slices.Clone(q.Tracks), at, at+1)
	if at < q.Index {
		q.Index--
	}
}

// move は曲を、位置toにある曲の前へ移す
func (q *Queue) move(from, to int) {
	order := make([]int, len(q.Tracks))
	for i := range order {
		order[i] = i
	}
	q.Index = slices.Index(ui.MoveItems(order, []int{from}, to), q.Index)
	q.Tracks = ui.MoveItems(q.Tracks, []int{from}, to)
}

// upcoming は曲が終わった後に再生する曲
func (q *Queue) upcoming() (Track, bool) {
	next := *q
	if !next.advance(true) {
		return Track{}, false
	}
	return next.current()
}

// advance のautoは曲の終了による遷移。進めない場合はfalse
func (q *Queue) advance(auto bool) bool {
	switch {
	case len(q.Tracks) == 0:
		return false
	case auto && q.Repeat == RepeatOne:
	case q.Index+1 < len(q.Tracks):
		q.Index++
	case q.Repeat == RepeatAll:
		q.Index = 0
	default:
		return false
	}
	return true
}

func (q *Queue) back() bool {
	switch {
	case q.Index > 0:
		q.Index--
	case q.Repeat == RepeatAll && len(q.Tracks) > 0:
		q.Index = len(q.Tracks) - 1
	default:
		return false
	}
	return true
}
