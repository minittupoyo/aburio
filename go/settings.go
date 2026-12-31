package main

import (
	"encoding/json"
	"log"

	"github.com/egoist/mygo"
)

// Settings の項目名はRust版と同じ。扱わない項目はLibrary.Settingsに残る
type Settings struct {
	Appearance    string `json:"appearance"`
	ReduceMotion  bool   `json:"reduce_motion"`
	Radio         bool   `json:"radio"`
	History       bool   `json:"history"`
	ArtworkColor  bool   `json:"artwork_color"`
	LRCLIB        bool   `json:"lrclib"`
	ReshuffleHome bool   `json:"reshuffle_home"`
	HideVideos    bool   `json:"hide_videos"`
	ImageCacheMB  int    `json:"image_cache_mb"`
	Scrobble      bool   `json:"scrobble"`
	CheckUpdates  bool   `json:"check_updates"`
	// 空ならスクロブルしない
	Token string `json:"listenbrainz_token"`
	// 空なら公式サーバー
	Server string `json:"listenbrainz_url"`
}

func (l *Library) settings() Settings {
	st := Settings{
		Appearance: "System", Radio: true, History: true, ArtworkColor: true, LRCLIB: true, ImageCacheMB: 96, Scrobble: true, CheckUpdates: true,
	}
	if len(l.Settings) > 0 {
		if err := json.Unmarshal(l.Settings, &st); err != nil {
			log.Printf("設定を読み込めません: %v", err)
		}
	}
	return st
}

// set は1項目だけを書き換え、ほかの項目を残す
func (l *Library) set(key string, value any) error {
	all := map[string]json.RawMessage{}
	if len(l.Settings) > 0 {
		if err := json.Unmarshal(l.Settings, &all); err != nil {
			return err
		}
	}
	data, err := json.Marshal(value)
	if err != nil {
		return err
	}
	all[key] = data
	l.Settings, err = json.Marshal(all)
	return err
}

func (a *App) settings() Settings { return a.lib.Peek().settings() }

// setSetting は保存し、再生中の曲にもすぐ反映する
func (a *App) setSetting(key string, value any) {
	a.edit(func(l *Library) {
		if err := l.set(key, value); err != nil {
			a.toast("設定を変更できません: " + err.Error())
		}
	})
	st := a.settings()
	switch key {
	case "appearance":
		a.applyAppearance()
	case "hide_videos":
		a.cache.drop(Route{Kind: KindHome})
		a.extendQueue()
	case "radio":
		a.extendQueue()
	case "artwork_color":
		if !st.ArtworkColor {
			a.schemes.Set(defaultSchemes())
		} else if t, ok := a.q.current(); ok {
			go a.loadCover(a.trackCtx, t, true)
		}
	case "lrclib":
		if t, ok := a.q.current(); ok {
			a.loadLyrics(t)
		}
	}
}

func (a *App) applyAppearance() {
	source := map[string]mygo.ThemeSource{"Light": mygo.ThemeLight, "Dark": mygo.ThemeDark}[a.settings().Appearance]
	if source == "" {
		source = mygo.ThemeSystem
	}
	mygo.Theme.SetSource(source)
}

func (a *App) updateTools() {
	a.toast("yt-dlpとDenoの更新を確認しています")
	go func() {
		_, _, err := ensureTools(true)
		a.post(func() {
			if err != nil {
				a.toast("更新できません: " + err.Error())
				return
			}
			a.toast("yt-dlpとDenoは最新です")
		})
	}()
}
