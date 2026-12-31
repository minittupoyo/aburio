package main

import (
	"context"
	"log"
	"math/rand/v2"
	"strings"
	"sync"
)

const (
	quickSeeds     = 4
	quickRecent    = 30
	quickSize      = 10
	quickPerArtist = 2
	newAlbums      = "新着アルバム"
)

type Genre struct {
	ID, Name string
	Color    uint32
}

func mainArtist(t Track) string {
	if len(t.Artists) > 0 {
		return t.Artists[0].Name
	}
	return t.ID
}

// quickSeedTracks は最近の再生とお気に入りから、アーティストが重ならないように起点の曲を選ぶ
func quickSeedTracks(l *Library, hideVideos bool) []Track {
	var pool, seeds []Track
	recent := l.History[:min(quickRecent, len(l.History))]
	for _, list := range [][]Track{recent, l.Likes} {
		for _, t := range list {
			if !(hideVideos && t.Video) && indexOf(pool, t.ID) < 0 {
				pool = append(pool, t)
			}
		}
	}
	artists := map[string]bool{}
	for _, i := range rand.Perm(len(pool)) {
		if t := pool[i]; len(seeds) < quickSeeds && !artists[mainArtist(t)] {
			artists[mainArtist(t)] = true
			seeds = append(seeds, t)
		}
	}
	return seeds
}

// quickMix は各ラジオから1曲ずつ順に取る。起点の曲は除く
func quickMix(radios [][]Track, seeds []Track) []Track {
	used, artists := map[string]bool{}, map[string]int{}
	for _, t := range seeds {
		used[t.ID] = true
	}
	var mixed []Track
	next := make([]int, len(radios))
	for taken := true; taken; {
		taken = false
		for i, radio := range radios {
			for next[i] < len(radio) {
				t := radio[next[i]]
				next[i]++
				if used[t.ID] || t.Unavailable || artists[mainArtist(t)] >= quickPerArtist {
					continue
				}
				used[t.ID], taken = true, true
				artists[mainArtist(t)]++
				if mixed = append(mixed, t); len(mixed) == quickSize {
					return mixed
				}
				break
			}
		}
	}
	return mixed
}

func ofKind(cards []Card, kind Kind) []Card {
	var out []Card
	for _, c := range cards {
		if c.Kind == kind {
			out = append(out, c)
		}
	}
	return out
}

func fetchNewAlbums(ctx context.Context) ([]Card, error) {
	v, err := browse(ctx, "FEmusic_new_releases_albums", "")
	if err != nil {
		return nil, err
	}
	_, body := sections(v)
	for _, s := range body {
		if cards := parseCards(list(s, "gridRenderer", "items")); len(cards) > 0 {
			return cards, nil
		}
	}
	return nil, nil
}

func fetchCharts(ctx context.Context) ([]Card, error) {
	v, err := call(ctx, "browse", map[string]any{
		"browseId": "FEmusic_charts", "params": "sgYPRkVtdXNpY19leHBsb3Jl",
		"formData": map[string]any{"selectedValues": []string{"JP"}},
	})
	if err != nil {
		return nil, err
	}
	var cards []Card
	_, body := sections(v)
	for _, s := range body {
		cards = append(cards, parseCards(list(s, "musicCarouselShelfRenderer", "contents"))...)
	}
	return cards, nil
}

// fetchHome のseedsはクイックピックの起点にする曲
func fetchHome(ctx context.Context, seeds []Track, hideVideos bool) (*Collection, error) {
	var charts, albums []Card
	var chartsErr, albumsErr error
	radios, failed := make([][]Track, len(seeds)), make([]bool, len(seeds))
	var wg sync.WaitGroup
	wg.Go(func() { charts, chartsErr = fetchCharts(ctx) })
	wg.Go(func() { albums, albumsErr = fetchNewAlbums(ctx) })
	for i, seed := range seeds {
		wg.Go(func() {
			tracks, err := radio(ctx, seed.ID)
			if err != nil {
				// 取得に失敗したラジオは除いて混ぜる
				log.Printf("クイックピックの一部を取得できません: %v", err)
				failed[i] = true
			}
			if hideVideos {
				tracks = withoutVideos(tracks)
			}
			radios[i] = tracks
		})
	}
	wg.Wait()
	if chartsErr != nil {
		return nil, chartsErr
	}
	if albumsErr != nil {
		return nil, albumsErr
	}
	c := &Collection{Kind: KindHome, Tracks: quickMix(radios, seeds)}
	for _, f := range failed {
		c.partial = c.partial || f
	}
	playlists := ofKind(charts, KindPlaylist)
	// チャートのプレイリストは動画が中心
	if !hideVideos {
		if len(c.Tracks) == 0 && len(playlists) > 0 {
			top, err := fetchPlaylist(ctx, playlists[0].ID, quickSize)
			if err != nil {
				return nil, err
			}
			c.Tracks = top.Tracks
		}
		c.Shelves = addShelf(c.Shelves, "チャート", playlists, shelfSize)
	}
	c.Shelves = addShelf(c.Shelves, newAlbums, albums, shelfSize)
	c.Shelves = addShelf(c.Shelves, "人気のアーティスト", ofKind(charts, KindArtist), shelfSize)
	return c, nil
}

func fetchExplore(ctx context.Context) (*Collection, error) {
	var albums []Card
	var albumsErr error
	var wg sync.WaitGroup
	wg.Go(func() { albums, albumsErr = fetchNewAlbums(ctx) })
	v, err := browse(ctx, "FEmusic_moods_and_genres", "")
	wg.Wait()
	if err != nil {
		return nil, err
	}
	if albumsErr != nil {
		return nil, albumsErr
	}
	c := &Collection{Kind: KindExplore}
	_, body := sections(v)
	// 最後の2つより前は、利用者ごとのおすすめで重複する
	for _, s := range body[max(0, len(body)-2):] {
		for _, item := range list(s, "gridRenderer", "items") {
			b := at(item, "musicNavigationButtonRenderer")
			color, _ := at(b, "solid", "leftStripeColor").(float64)
			g := Genre{str(b, "clickCommand", "browseEndpoint", "params"), runsText(at(b, "buttonText")), uint32(color)}
			if g.ID != "" {
				c.Genres = append(c.Genres, g)
			}
		}
	}
	c.Shelves = addShelf(c.Shelves, newAlbums, albums, shelfSize)
	return c, nil
}

func fetchGenre(ctx context.Context, id, name string) (*Collection, error) {
	v, err := browse(ctx, "FEmusic_moods_and_genres_category", id)
	if err != nil {
		return nil, err
	}
	c := &Collection{Kind: KindGenre, ID: id, Title: name}
	_, body := sections(v)
	for _, s := range body {
		title := runsText(at(s, "musicCarouselShelfRenderer", "header", "musicCarouselShelfBasicHeaderRenderer", "title"))
		items := list(s, "musicCarouselShelfRenderer", "contents")
		if grid := at(s, "gridRenderer"); grid != nil {
			title, items = runsText(at(grid, "header", "gridHeaderRenderer", "title")), list(grid, "items")
		}
		c.Shelves = addShelf(c.Shelves, strings.TrimSpace(title), ofKind(parseCards(items), KindPlaylist), shelfSize)
	}
	return c, nil
}
