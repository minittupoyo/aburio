package main

import (
	"cmp"
	"context"
	"encoding/json"
	"fmt"
	"log"
	"math"
	"net/http"
	"net/url"
	"slices"
	"sort"
	"strconv"
	"strings"
)

type Line struct {
	Time float64
	Text string
}

// 同じ音源とみなす長さの差(秒)
const lyricsTolerance = 3.0

func parseLRC(lrc string) []Line {
	var lines []Line
	for rest := range strings.Lines(lrc) {
		rest = strings.TrimSpace(rest)
		var times []float64
		for strings.HasPrefix(rest, "[") {
			tag, after, ok := strings.Cut(rest[1:], "]")
			if !ok {
				break
			}
			min, sec, _ := strings.Cut(tag, ":")
			m, err1 := strconv.Atoi(min)
			s, err2 := strconv.ParseFloat(sec, 64)
			if err1 != nil || err2 != nil {
				break
			}
			times = append(times, float64(m)*60+s)
			rest = strings.TrimSpace(after)
		}
		for _, t := range times {
			lines = append(lines, Line{t, rest})
		}
	}
	slices.SortStableFunc(lines, func(a, b Line) int { return cmp.Compare(a.Time, b.Time) })
	return lines
}

// currentLine は再生位置の行。最初の行より前は-1
func currentLine(lines []Line, pos float64) int {
	return sort.Search(len(lines), func(i int) bool { return lines[i].Time > pos }) - 1
}

// youtubeLyrics は時刻のない歌詞を返す。なければ空
func youtubeLyrics(ctx context.Context, id string) (string, error) {
	v, err := call(ctx, "next", map[string]any{"videoId": id, "isAudioOnly": true})
	if err != nil {
		return "", err
	}
	for _, nav := range collect(v, "browseEndpoint") {
		if page := str(nav, "browseId"); strings.HasPrefix(page, "MPLY") {
			if v, err = call(ctx, "browse", map[string]any{"browseId": page}); err != nil {
				return "", err
			}
			for _, shelf := range collect(v, "musicDescriptionShelfRenderer") {
				return runsText(at(shelf, "description")), nil
			}
		}
	}
	return "", nil
}

// findLyrics は同期歌詞を優先し、なければYouTube Musicの歌詞を返す
func findLyrics(ctx context.Context, t Track, lrclib bool) (lines []Line, plain string, err error) {
	if lrclib {
		lines, err := fetchLyrics(ctx, t)
		if ctx.Err() != nil {
			return nil, "", ctx.Err()
		}
		if err != nil {
			log.Printf("LRCLIBから取得できません: %v", err)
		}
		if len(lines) > 0 {
			return lines, "", nil
		}
	}
	plain, err = youtubeLyrics(ctx, t.ID)
	return nil, plain, err
}

// fetchLyrics はLRCLIBの同期歌詞を返す。Rust版の表記ゆれの照合は省いている
func fetchLyrics(ctx context.Context, t Track) ([]Line, error) {
	q := url.Values{"track_name": {t.Title}}
	if len(t.Artists) > 0 {
		q.Set("artist_name", t.Artists[0].Name)
	}
	req, err := http.NewRequestWithContext(ctx, "GET", "https://lrclib.net/api/search?"+q.Encode(), nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("User-Agent", "aburio")
	res, err := httpClient.Do(req)
	if err != nil {
		return nil, err
	}
	defer res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("LRCLIB: %s", res.Status)
	}
	var records []struct {
		Duration     float64
		SyncedLyrics string
	}
	if err := json.NewDecoder(res.Body).Decode(&records); err != nil {
		return nil, err
	}
	best, diff := "", lyricsTolerance
	for _, r := range records {
		if d := math.Abs(r.Duration - float64(t.Duration)); r.SyncedLyrics != "" && d <= diff {
			best, diff = r.SyncedLyrics, d
		}
	}
	return parseLRC(best), nil
}
