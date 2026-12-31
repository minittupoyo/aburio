package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
)

const (
	historyLimit = 100
	// 履歴に記録するまでの再生秒数
	listenSecs = 30
)

type Playlist struct {
	ID     uint64  `json:"id"`
	Name   string  `json:"name"`
	Tracks []Track `json:"tracks"`
}

func (p *Playlist) cover() string {
	if len(p.Tracks) > 0 {
		return p.Tracks[0].Thumb
	}
	return ""
}

type Artist struct {
	ID    string `json:"id"`
	Name  string `json:"name"`
	Thumb string `json:"thumb"`
}

// Library の形式はRust版のlibrary.jsonと同じ。値は書き換えず、App.editで置き換える
type Library struct {
	// まだ扱わない項目も失わないように、そのまま保存する
	Settings  json.RawMessage `json:"settings,omitempty"`
	Likes     []Track         `json:"likes,omitempty"`
	History   []Track         `json:"history,omitempty"`
	Artists   []Artist        `json:"artists,omitempty"`
	Volume    float64         `json:"volume"`
	Playlists []Playlist      `json:"playlists,omitempty"`
}

func newLibrary() *Library { return &Library{Volume: 0.8} }

func (l *Library) liked(id string) bool { return indexOf(l.Likes, id) >= 0 }

func (l *Library) favorite(id string) bool {
	return slices.ContainsFunc(l.Artists, func(a Artist) bool { return a.ID == id })
}

func (l *Library) playlist(id uint64) *Playlist {
	for i := range l.Playlists {
		if l.Playlists[i].ID == id {
			return &l.Playlists[i]
		}
	}
	return nil
}

func without(tracks []Track, id string) []Track {
	return slices.DeleteFunc(slices.Clone(tracks), func(t Track) bool { return t.ID == id })
}

func (l *Library) toggleLike(t Track) {
	if l.liked(t.ID) {
		l.Likes = without(l.Likes, t.ID)
	} else {
		l.Likes = append([]Track{t}, l.Likes...)
	}
}

func (l *Library) toggleArtist(artist Artist) {
	if l.favorite(artist.ID) {
		l.Artists = slices.DeleteFunc(slices.Clone(l.Artists), func(a Artist) bool { return a.ID == artist.ID })
	} else {
		l.Artists = append([]Artist{artist}, l.Artists...)
	}
}

func (l *Library) record(t Track) {
	history := append([]Track{t}, without(l.History, t.ID)...)
	l.History = history[:min(historyLimit, len(history))]
}

func (l *Library) createPlaylist(name string, tracks []Track) *Playlist {
	id := uint64(1)
	for _, p := range l.Playlists {
		id = max(id, p.ID+1)
	}
	p := Playlist{ID: id, Name: name, Tracks: []Track{}}
	for _, t := range tracks {
		if indexOf(p.Tracks, t.ID) < 0 {
			p.Tracks = append(p.Tracks, t)
		}
	}
	l.Playlists = append(slices.Clone(l.Playlists), p)
	return &l.Playlists[len(l.Playlists)-1]
}

// updatePlaylist のfnには書き換えてよい写しを渡す
func (l *Library) updatePlaylist(id uint64, fn func(*Playlist)) {
	l.Playlists = slices.Clone(l.Playlists)
	if p := l.playlist(id); p != nil {
		p.Tracks = append([]Track{}, p.Tracks...)
		fn(p)
	}
}

func (l *Library) save(path string) error {
	data, err := json.Marshal(l)
	if err != nil {
		return err
	}
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return err
	}
	tmp := path + ".tmp"
	if err := os.WriteFile(tmp, data, 0o600); err != nil {
		return err
	}
	return os.Rename(tmp, path)
}

func readLibrary(path string) (*Library, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	l := newLibrary()
	if err := json.Unmarshal(data, l); err != nil {
		return nil, err
	}
	return l, nil
}

// loadLibrary は初回だけRust版のデータを引き継ぐ。Rust版のファイルには書き込まない。
// エラーの場合、上書きで失わないように保存先は空になる
func loadLibrary(dir string) (*Library, string, error) {
	path := filepath.Join(dir, "library-go.json")
	l, err := readLibrary(path)
	if errors.Is(err, fs.ErrNotExist) {
		l, err = readLibrary(filepath.Join(dir, "library.json"))
		if errors.Is(err, fs.ErrNotExist) {
			return newLibrary(), path, nil
		}
	}
	if err != nil {
		return newLibrary(), "", fmt.Errorf("ライブラリを読み込めないため、変更は保存されません: %w", err)
	}
	return l, path, nil
}

// listenThreshold は短い曲なら半分。長さが0なら不明とみなす
func listenThreshold(duration float64) float64 {
	if duration > 0 {
		return min(listenSecs, duration/2)
	}
	return listenSecs
}
