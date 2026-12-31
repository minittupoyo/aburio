package main

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"time"
)

// Link はIDがあればページを開ける名前
type Link struct {
	ID   string `json:"id,omitzero"`
	Name string `json:"name"`
}

type Track struct {
	ID       string `json:"id"`
	Title    string `json:"title"`
	Artists  []Link `json:"artists"`
	Album    Link   `json:"album,omitzero"`
	Duration int    `json:"duration,omitzero"`
	Thumb    string `json:"thumb"`
	Video    bool   `json:"video"`
	// Premium限定などで再生できない
	Unavailable bool `json:"unavailable"`
}

// MarshalJSON はRust版が読めるように、artistsをnullにしない
func (t Track) MarshalJSON() ([]byte, error) {
	type plain Track
	if t.Artists == nil {
		t.Artists = []Link{}
	}
	return json.Marshal(plain(t))
}

func (t Track) url() string { return "https://music.youtube.com/watch?v=" + t.ID }

func (t Track) ArtistNames() string { return joinNames(t.Artists) }

func joinNames(links []Link) string {
	names := make([]string, len(links))
	for i, l := range links {
		names[i] = l.Name
	}
	return strings.Join(names, "、")
}

const (
	innertube       = "https://music.youtube.com/youtubei/v1/"
	clientVersion   = "1.20241216.01.00"
	filterSongs     = "EgWKAQIIAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D"
	filterAlbums    = "EgWKAQIYAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D"
	filterArtists   = "EgWKAQIgAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D"
	filterPlaylists = "EgeKAQQoADgBahIQAxAEEAkQDhAKEAUQERAQEBU%3D"

	pageArtist      = "MUSIC_PAGE_TYPE_ARTIST"
	pageUserChannel = "MUSIC_PAGE_TYPE_USER_CHANNEL"
	pageAlbum       = "MUSIC_PAGE_TYPE_ALBUM"
	pagePlaylist    = "MUSIC_PAGE_TYPE_PLAYLIST"
	videoTypeSong   = "MUSIC_VIDEO_TYPE_ATV"
)

var httpClient = &http.Client{Timeout: 30 * time.Second}

func call(ctx context.Context, endpoint string, body map[string]any) (any, error) {
	body["context"] = map[string]any{"client": map[string]any{
		"clientName": "WEB_REMIX", "clientVersion": clientVersion, "hl": "ja", "gl": "JP",
	}}
	data, err := json.Marshal(body)
	if err != nil {
		return nil, err
	}
	req, err := http.NewRequestWithContext(ctx, "POST", innertube+endpoint+"?prettyPrint=false", bytes.NewReader(data))
	if err != nil {
		return nil, err
	}
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("Origin", "https://music.youtube.com")
	res, err := httpClient.Do(req)
	if err != nil {
		return nil, err
	}
	defer res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("YouTube Music: %s", res.Status)
	}
	var v any
	return v, json.NewDecoder(res.Body).Decode(&v)
}

// at はJSONを辿る。途中になければnil
func at(v any, path ...any) any {
	for _, p := range path {
		switch p := p.(type) {
		case string:
			m, _ := v.(map[string]any)
			v = m[p]
		case int:
			l, _ := v.([]any)
			if p >= len(l) {
				return nil
			}
			v = l[p]
		}
	}
	return v
}

func str(v any, path ...any) string {
	s, _ := at(v, path...).(string)
	return s
}

func list(v any, path ...any) []any {
	l, _ := at(v, path...).([]any)
	return l
}

// collect は名前が一致するオブジェクトを配列の順に集める
func collect(v any, key string) []any {
	var out []any
	switch v := v.(type) {
	case map[string]any:
		if found, ok := v[key]; ok {
			return []any{found}
		}
		for _, child := range v {
			out = append(out, collect(child, key)...)
		}
	case []any:
		for _, child := range v {
			out = append(out, collect(child, key)...)
		}
	}
	return out
}

func thumb(v any) string {
	best, width := "", -1.0
	for _, t := range list(v, "thumbnails") {
		if w, _ := at(t, "width").(float64); w > width {
			best, width = str(t, "url"), w
		}
	}
	return best
}

var googleSize = regexp.MustCompile(`=w\d+-h\d+`)

func resizeThumb(url string, size int) string {
	return googleSize.ReplaceAllString(url, fmt.Sprintf("=w%d-h%d", size, size))
}

func parseTime(s string) (int, bool) {
	parts := strings.Split(s, ":")
	if len(parts) < 2 {
		return 0, false
	}
	total := 0
	for _, p := range parts {
		n, err := strconv.Atoi(p)
		if err != nil {
			return 0, false
		}
		total = total*60 + n
	}
	return total, true
}

func browseID(v any) string { return str(v, "browseEndpoint", "browseId") }

func pageType(v any) string {
	return str(v, "browseEndpoint", "browseEndpointContextSupportedConfigs", "browseEndpointContextMusicConfig", "pageType")
}

func videoType(v any) string {
	return str(v, "watchEndpoint", "watchEndpointMusicSupportedConfigs", "watchEndpointMusicConfig", "musicVideoType")
}

func runsText(v any) string {
	var b strings.Builder
	for _, r := range list(v, "runs") {
		b.WriteString(str(r, "text"))
	}
	return b.String()
}

// byline は「アーティスト • アルバム • 長さ」の並びを読む
func (t *Track) byline(runs []any) {
	for _, r := range runs {
		text, nav := str(r, "text"), at(r, "navigationEndpoint")
		switch pageType(nav) {
		case pageArtist, pageUserChannel:
			t.Artists = append(t.Artists, Link{browseID(nav), text})
		case pageAlbum:
			t.Album = Link{browseID(nav), text}
		default:
			if secs, ok := parseTime(text); ok {
				t.Duration = secs
			}
		}
	}
}

// plainArtist はリンクのないアーティスト。先頭に名前だけが入る
func plainArtist(runs []any) []Link {
	if name := str(runs, 0, "text"); name != "" {
		return []Link{{Name: name}}
	}
	return nil
}

var videoThumb = regexp.MustCompile(`/vi(?:_webp)?/([\w-]{11})/`)

// parseTracks は検索結果、アルバム、プレイリストの曲の行を読む
func parseTracks(items []any) []Track {
	var out []Track
	for _, item := range items {
		item = at(item, "musicResponsiveListItemRenderer")
		if item == nil {
			continue
		}
		column := func(kind, name string, i int) []any {
			return list(item, kind, i, name, "text", "runs")
		}
		flex := func(i int) []any { return column("flexColumns", "musicResponsiveListItemFlexColumnRenderer", i) }
		t := Track{
			ID:          str(item, "playlistItemData", "videoId"),
			Title:       runsText(at(item, "flexColumns", 0, "musicResponsiveListItemFlexColumnRenderer", "text")),
			Thumb:       thumb(at(item, "thumbnail", "musicThumbnailRenderer", "thumbnail")),
			Unavailable: str(item, "musicItemRendererDisplayPolicy") == "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT",
		}
		if m := videoThumb.FindStringSubmatch(t.Thumb); t.ID == "" && m != nil {
			t.ID = m[1]
		}
		if t.ID == "" {
			continue
		}
		if kind := videoType(at(flex(0), 0, "navigationEndpoint")); kind != "" {
			t.Video = kind != videoTypeSong
		} else {
			t.Video = strings.Contains(t.Thumb, "ytimg.com/")
		}
		for i := 1; i < len(list(item, "flexColumns")); i++ {
			t.byline(flex(i))
		}
		if len(t.Artists) == 0 {
			t.Artists = plainArtist(flex(1))
		}
		if d, ok := parseTime(str(column("fixedColumns", "musicResponsiveListItemFixedColumnRenderer", 0), 0, "text")); ok {
			t.Duration = d
		}
		out = append(out, t)
	}
	return out
}

func parseRadio(v any) []Track {
	var out []Track
	for _, item := range collect(v, "playlistPanelVideoRenderer") {
		t := Track{
			ID:    str(item, "videoId"),
			Title: runsText(at(item, "title")),
			Thumb: thumb(at(item, "thumbnail")),
			Video: videoType(at(item, "navigationEndpoint")) != videoTypeSong,
		}
		runs := list(item, "longBylineText", "runs")
		t.byline(runs)
		if len(t.Artists) == 0 {
			t.Artists = plainArtist(runs)
		}
		t.Duration, _ = parseTime(str(item, "lengthText", "runs", 0, "text"))
		if t.ID != "" {
			out = append(out, t)
		}
	}
	return out
}

func radio(ctx context.Context, id string) ([]Track, error) {
	v, err := call(ctx, "next", map[string]any{
		"playlistId": "RDAMVM" + id, "isAudioOnly": true, "enablePersistentPlaylistPanel": true,
	})
	return parseRadio(v), err
}

func formatTime(secs int) string {
	if h := secs / 3600; h > 0 {
		return fmt.Sprintf("%d:%02d:%02d", h, secs/60%60, secs%60)
	}
	return fmt.Sprintf("%d:%02d", secs/60, secs%60)
}

func withoutVideos(tracks []Track) []Track {
	return slices.DeleteFunc(slices.Clone(tracks), func(t Track) bool { return t.Video })
}

// radioFor は続けて再生する関連曲を返す
func radioFor(ctx context.Context, seed Track, hideVideos bool) ([]Track, error) {
	list, err := radio(ctx, seed.ID)
	if err != nil || !hideVideos {
		return list, err
	}
	if list = withoutVideos(list); len(list) > 0 {
		return list, nil
	}
	// 動画のラジオは動画だけになるので、同じ曲の音源を起点にし直す
	v, err := call(ctx, "search", map[string]any{"query": seed.Title + " " + seed.ArtistNames(), "params": filterSongs})
	if err != nil {
		return nil, err
	}
	songs := parseTracks(shelfItems(searchBody(v)))
	if len(songs) == 0 {
		return nil, nil
	}
	list, err = radio(ctx, songs[0].ID)
	return without(withoutVideos(list), songs[0].ID), err
}
