package main

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"math"
	"net/http"
	"net/url"
	"strings"
	"time"
)

const listenBrainz = "https://api.listenbrainz.org"

// scrobbleThreshold は曲の半分か4分の短い方。長さが0なら不明とみなす
func scrobbleThreshold(duration float64) float64 {
	if duration > 0 {
		return min(240, duration/2)
	}
	return 240
}

// normalizeServer は入力をAPIのルートに揃える。空なら公式サーバー
func normalizeServer(input string) (string, error) {
	// /1まで入力しても使えるようにする
	input = strings.TrimSuffix(strings.TrimRight(strings.TrimSpace(input), "/"), "/1")
	if input == "" {
		return listenBrainz, nil
	}
	if !strings.Contains(input, "://") {
		input = "https://" + input
	}
	u, err := url.Parse(input)
	if err != nil {
		return "", err
	}
	if u.Scheme != "http" && u.Scheme != "https" || u.Host == "" {
		return "", errors.New("httpかhttpsのURLを指定してください")
	}
	return input, nil
}

type account struct{ server, token string }

func (s Settings) account() (account, bool) {
	server, err := normalizeServer(s.Server)
	return account{server, s.Token}, err == nil && s.Token != ""
}

func (a account) do(ctx context.Context, method, path string, body, out any) error {
	ctx, cancel := context.WithTimeout(ctx, 20*time.Second)
	defer cancel()
	var data []byte
	if body != nil {
		var err error
		if data, err = json.Marshal(body); err != nil {
			return err
		}
	}
	req, err := http.NewRequestWithContext(ctx, method, a.server+"/1/"+path, bytes.NewReader(data))
	if err != nil {
		return err
	}
	req.Header.Set("Authorization", "Token "+a.token)
	req.Header.Set("User-Agent", "aburio/"+version)
	if body != nil {
		req.Header.Set("Content-Type", "application/json")
	}
	res, err := httpClient.Do(req)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	if res.StatusCode/100 != 2 {
		return fmt.Errorf("サーバーの応答: %s", res.Status)
	}
	if out == nil {
		return nil
	}
	return json.NewDecoder(res.Body).Decode(out)
}

// validate はトークンを確認してユーザー名を返す
func (a account) validate(ctx context.Context) (string, error) {
	var result struct {
		Valid bool   `json:"valid"`
		User  string `json:"user_name"`
	}
	if err := a.do(ctx, "GET", "validate-token", nil, &result); err != nil {
		return "", err
	}
	if !result.Valid {
		return "", errors.New("トークンが無効です")
	}
	return result.User, nil
}

// listenPayload のlistenedAtが0なら再生中の通知
func listenPayload(t Track, duration float64, listenedAt int64) map[string]any {
	names := make([]string, len(t.Artists))
	for i, a := range t.Artists {
		names[i] = a.Name
	}
	info := map[string]any{
		"artist_names": names, "media_player": "aburio", "submission_client": "aburio",
		"submission_client_version": version, "music_service": "music.youtube.com", "origin_url": t.url(),
	}
	if duration > 0 {
		info["duration_ms"] = int(math.Round(duration * 1000))
	}
	meta := map[string]any{"artist_name": strings.Join(names, ", "), "track_name": t.Title, "additional_info": info}
	if t.Album.Name != "" {
		meta["release_name"] = t.Album.Name
	}
	listen, kind := map[string]any{"track_metadata": meta}, "playing_now"
	if listenedAt > 0 {
		listen["listened_at"], kind = listenedAt, "single"
	}
	return map[string]any{"listen_type": kind, "payload": []any{listen}}
}

func (a *App) scrobble(listenedAt int64) {
	st := a.settings()
	acc, ok := st.account()
	t, playing := a.q.current()
	// アーティスト名は必須
	if !ok || !st.Scrobble || !playing || len(t.Artists) == 0 {
		return
	}
	body := listenPayload(t, a.dur.Peek(), listenedAt)
	go func() {
		err := acc.do(context.Background(), "POST", "submit-listens", body, nil)
		if err == nil {
			return
		}
		log.Printf("ListenBrainzに送信できません: %v", err)
		// 再生中の通知の失敗は表示しない
		if listenedAt > 0 {
			a.post(func() { a.toast("スクロブルできません: " + err.Error()) })
		}
	}()
}

func (a *App) checkAccount() {
	acc, ok := a.settings().account()
	if !ok {
		return
	}
	go func() {
		user, err := acc.validate(context.Background())
		a.post(func() {
			if err != nil {
				a.toast("ListenBrainzに接続できません: " + err.Error())
				return
			}
			a.toast("ListenBrainzに接続しました: " + user)
		})
	}()
}

func (a *App) saveToken(token string) {
	a.setSetting("listenbrainz_token", token)
	a.closeDialog()
	a.checkAccount()
}

func (a *App) saveServer(input string) {
	server, err := normalizeServer(input)
	if err != nil {
		a.toast("URLが正しくありません: " + err.Error())
		return
	}
	if server == listenBrainz {
		server = ""
	}
	a.setSetting("listenbrainz_url", server)
	a.closeDialog()
	a.checkAccount()
}
