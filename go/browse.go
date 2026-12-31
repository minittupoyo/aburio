package main

import (
	"context"
	"encoding/base64"
	"errors"
	"log"
	"net/url"
	"regexp"
	"slices"
	"strings"
	"sync"
	"time"
)

type Kind int

const (
	KindSearch Kind = iota
	KindAlbum
	KindPlaylist
	KindArtist
	KindLibrary
	KindLocal
	KindSettings
	KindHome
	KindExplore
	KindGenre
)

// Card はアルバム、プレイリスト、アーティストへの入口
type Card struct {
	Kind      Kind
	ID, Title string
	Artists   []Link
	Subtitle  string
	Thumb     string
	Single    bool
}

type Shelf struct {
	Title string
	Cards []Card
}

type Collection struct {
	Kind        Kind
	ID, Title   string
	Artists     []Link
	Subtitle    string
	Description string
	Thumb       string
	Tracks      []Track
	// 再生時のキュー。表示している曲と異なる場合のみ入れる
	Queue []Track
	// アーティストの全曲プレイリストのID
	AllSongs string
	Shelves  []Shelf
	Genres   []Genre
	// 一部の取得に失敗したので、次の表示で取り直す
	partial bool
}

func (c *Collection) playable() []Track {
	if len(c.Queue) > 0 {
		return c.Queue
	}
	return c.Tracks
}

const (
	maxTracks      = 500
	shelfSize      = 12
	searchSongs    = 8
	shelfAlbums    = "アルバム"
	shelfSingles   = "シングルとEP"
	otherVersions  = "他のバージョン"
	discography    = "MPAD"
	newestFirst    = "ggMIegYQARoCAQI%3D"
	collectionTTL  = 10 * time.Minute
	homeTTL        = 30 * time.Minute
	collectionsMax = 20
)

func browse(ctx context.Context, id, params string) (any, error) {
	body := map[string]any{"browseId": id}
	if params != "" {
		body["params"] = params
	}
	v, err := call(ctx, "browse", body)
	if err == nil && at(v, "contents") == nil {
		err = errors.New("ページが見つかりません")
	}
	return v, err
}

var yearText = regexp.MustCompile(`^(\d{4})年?$`)

// year は「シングル • 2026年」のような並びから年を取り出す
func year(runs []any) string {
	for _, r := range runs {
		if m := yearText.FindStringSubmatch(str(r, "text")); m != nil {
			return m[1]
		}
	}
	return ""
}

// parseCard はタイル型と検索結果の行型のどちらも読む。対象外ならfalse
func parseCard(item any) (Card, bool) {
	var title, thumbnail any
	var runs []any
	if tile := at(item, "musicTwoRowItemRenderer"); tile != nil {
		item, title = tile, at(tile, "title")
		runs = list(tile, "subtitle", "runs")
		thumbnail = at(tile, "thumbnailRenderer")
	} else {
		item = at(item, "musicResponsiveListItemRenderer")
		column := func(i int) any {
			return at(item, "flexColumns", i, "musicResponsiveListItemFlexColumnRenderer", "text")
		}
		title, runs = column(0), list(column(1), "runs")
		thumbnail = at(item, "thumbnail")
	}
	nav := at(item, "navigationEndpoint")
	c := Card{
		ID: browseID(nav), Title: runsText(title),
		Thumb: thumb(at(thumbnail, "musicThumbnailRenderer", "thumbnail")),
	}
	switch pageType(nav) {
	case pageAlbum:
		c.Kind, c.Subtitle = KindAlbum, year(runs)
		c.Single = str(runs, 0, "text") != shelfAlbums
		var t Track
		t.byline(runs)
		c.Artists = t.Artists
	case pagePlaylist:
		c.Kind = KindPlaylist
		c.ID = strings.TrimPrefix(c.ID, "VL")
		c.Subtitle = "プレイリスト"
		// 「プレイリスト • 作成者 • 再生回数」か「作成者 • 再生回数」
		for _, r := range runs {
			if text := str(r, "text"); text != "プレイリスト" && strings.TrimSpace(text) != "•" {
				c.Subtitle = text
				break
			}
		}
	case pageArtist:
		c.Kind, c.Subtitle = KindArtist, "アーティスト"
	default:
		return c, false
	}
	return c, true
}

func parseCards(items []any) []Card {
	var out []Card
	for _, item := range items {
		if c, ok := parseCard(item); ok {
			out = append(out, c)
		}
	}
	return out
}

// parseVideos は「動画」や「ライブ」の棚のタイルを曲として読む
func parseVideos(items []any) []Track {
	var out []Track
	for _, item := range items {
		item = at(item, "musicTwoRowItemRenderer")
		nav := at(item, "navigationEndpoint")
		t := Track{
			ID: str(nav, "watchEndpoint", "videoId"), Title: runsText(at(item, "title")),
			Thumb: thumb(at(item, "thumbnailRenderer", "musicThumbnailRenderer", "thumbnail")),
			Video: videoType(nav) != videoTypeSong,
		}
		if t.ID == "" {
			continue
		}
		runs := list(item, "subtitle", "runs")
		if t.byline(runs); len(t.Artists) == 0 {
			t.Artists = plainArtist(runs)
		}
		out = append(out, t)
	}
	return out
}

func addShelf(shelves []Shelf, title string, cards []Card, limit int) []Shelf {
	if len(cards) == 0 {
		return shelves
	}
	if limit > 0 {
		cards = cards[:min(limit, len(cards))]
	}
	return append(shelves, Shelf{title, cards})
}

func albumShelves(cards []Card) []Shelf {
	var albums, singles []Card
	for _, c := range cards {
		if c.Single {
			singles = append(singles, c)
		} else {
			albums = append(albums, c)
		}
	}
	return addShelf(addShelf(nil, shelfAlbums, albums, 0), shelfSingles, singles, 0)
}

// sections はページの本文と見出しを返す
func sections(v any) (header any, body []any) {
	tab := []any{"tabs", 0, "tabRenderer", "content", "sectionListRenderer", "contents"}
	if two := at(v, "contents", "twoColumnBrowseResultsRenderer"); two != nil {
		return at(two, append(tab, 0, "musicResponsiveHeaderRenderer")...),
			list(two, "secondaryContents", "sectionListRenderer", "contents")
	}
	if h, _ := at(v, "header").(map[string]any); h != nil {
		for _, header = range h {
			break
		}
	}
	return header, list(at(v, "contents", "singleColumnBrowseResultsRenderer"), tab...)
}

func headerThumb(h any) string {
	return thumb(at(h, "thumbnail", "musicThumbnailRenderer", "thumbnail"))
}

func shelfItems(body []any) []any {
	for _, s := range body {
		for _, name := range []string{"musicPlaylistShelfRenderer", "musicShelfRenderer"} {
			if items := list(s, name, "contents"); items != nil {
				return items
			}
		}
	}
	return nil
}

func continuation(items []any) string {
	if len(items) == 0 {
		return ""
	}
	return str(items[len(items)-1], "continuationItemRenderer", "continuationEndpoint", "continuationCommand", "token")
}

func fetchPlaylist(ctx context.Context, id string, limit int) (*Collection, error) {
	v, err := browse(ctx, "VL"+id, "")
	if err != nil {
		return nil, err
	}
	header, body := sections(v)
	items := shelfItems(body)
	c := &Collection{
		Kind: KindPlaylist, ID: id,
		Title:    runsText(at(header, "title")),
		Subtitle: str(header, "facepile", "avatarStackViewModel", "text", "content"),
		Thumb:    headerThumb(header),
		Tracks:   parseTracks(items),
	}
	if c.Subtitle == "" {
		c.Subtitle = runsText(at(header, "straplineTextOne"))
	}
	for token := continuation(items); token != "" && len(c.Tracks) < limit; token = continuation(items) {
		v, err := call(ctx, "browse", map[string]any{"continuation": token})
		if err != nil {
			return nil, err
		}
		items = list(v, "onResponseReceivedActions", 0, "appendContinuationItemsAction", "continuationItems")
		c.Tracks = append(c.Tracks, parseTracks(items)...)
	}
	c.Tracks = c.Tracks[:min(limit, len(c.Tracks))]
	return c, nil
}

func fetchAlbum(ctx context.Context, id string) (*Collection, error) {
	v, err := browse(ctx, id, "")
	if err != nil {
		return nil, err
	}
	header, body := sections(v)
	c := &Collection{
		Kind: KindAlbum, ID: id,
		Title:    runsText(at(header, "title")),
		Subtitle: year(list(header, "subtitle", "runs")),
		Thumb:    headerThumb(header),
		Tracks:   parseTracks(shelfItems(body)),
	}
	strapline := list(header, "straplineTextOne", "runs")
	var by Track
	by.byline(strapline)
	if c.Artists = by.Artists; len(c.Artists) == 0 {
		c.Artists = plainArtist(strapline)
	}
	for _, s := range body {
		shelf := at(s, "musicCarouselShelfRenderer")
		if runsText(at(shelf, "header", "musicCarouselShelfBasicHeaderRenderer", "title")) == otherVersions {
			c.Shelves = addShelf(c.Shelves, otherVersions, parseCards(list(shelf, "contents")), shelfSize)
		}
	}
	if err := restoreSongs(ctx, c, header); err != nil {
		log.Printf("アルバムの音源を取得できません: %v", err)
	}
	for i := range c.Tracks {
		t := &c.Tracks[i]
		t.Album = Link{id, c.Title}
		if t.Thumb == "" || t.Video {
			t.Thumb = c.Thumb
		}
		if len(t.Artists) == 0 {
			t.Artists = c.Artists
		}
	}
	return c, nil
}

var trackCount = regexp.MustCompile(`^([\d,]+) ?曲`)

// restoreSongs はMVに差し替えられた曲を元の音源に戻し、省かれた曲を補う。
// アルバムをプレイリストとして取得すると元の音源が得られる
func restoreSongs(ctx context.Context, c *Collection, header any) error {
	total := 0
	if m := trackCount.FindStringSubmatch(str(header, "secondSubtitle", "runs", 0, "text")); m != nil {
		for _, d := range strings.ReplaceAll(m[1], ",", "") {
			total = total*10 + int(d-'0')
		}
	}
	replaced := slices.ContainsFunc(c.Tracks, func(t Track) bool { return t.Video })
	playlist := albumPlaylist(header)
	if playlist == "" || !replaced && len(c.Tracks) >= total {
		return nil
	}
	p, err := fetchPlaylist(ctx, playlist, max(total, len(c.Tracks)))
	if err != nil {
		return err
	}
	for i := range c.Tracks {
		t := &c.Tracks[i]
		if !t.Video {
			continue
		}
		at := slices.IndexFunc(p.Tracks, func(s Track) bool { return s.Title == t.Title && !s.Video && !s.Unavailable })
		if at >= 0 {
			t.ID, t.Video = p.Tracks[at].ID, false
			if d := p.Tracks[at].Duration; d > 0 {
				t.Duration = d
			}
		}
	}
	if n := len(c.Tracks); n < len(p.Tracks) {
		c.Tracks = append(c.Tracks, p.Tracks[n:]...)
	}
	return nil
}

func albumPlaylist(header any) string {
	for _, key := range []string{"watchPlaylistEndpoint", "watchEndpoint"} {
		for _, e := range collect(header, key) {
			if id := str(e, "playlistId"); strings.HasPrefix(id, "OLAK5uy_") {
				return id
			}
		}
	}
	return ""
}

var channelID = regexp.MustCompile(`UC[\w-]{22}`)

// sharedChannel は共有用のIDに入っている正規のチャンネルID
func sharedChannel(header any) string {
	encoded, err := url.QueryUnescape(str(header, "shareEndpoint", "shareEntityEndpoint", "serializedShareEntity"))
	if err != nil {
		return ""
	}
	encoded = strings.NewReplacer("-", "+", "_", "/").Replace(strings.TrimRight(encoded, "="))
	data, err := base64.RawStdEncoding.DecodeString(encoded)
	if err != nil {
		return ""
	}
	return string(channelID.Find(data))
}

// fetchArtist は人気の曲と棚を返す。棚のアルバムは一部だけなので、全件はfetchAlbumsで取る
func fetchArtist(ctx context.Context, id string) (*Collection, error) {
	v, err := browse(ctx, id, "")
	if err != nil {
		return nil, err
	}
	header, body := sections(v)
	if shared := sharedChannel(header); shared != "" && shared != id {
		id = shared
		if v, err = browse(ctx, id, ""); err != nil {
			return nil, err
		}
		header, body = sections(v)
	}
	c := &Collection{
		Kind: KindArtist, ID: id,
		Title:       runsText(at(header, "title")),
		Description: runsText(at(header, "description")),
		Thumb:       headerThumb(header),
	}
	if n := runsText(at(header, "subscriptionButton", "subscribeButtonRenderer", "subscriberCountText")); n != "" {
		c.Subtitle = "チャンネル登録者" + n + "人"
	}
	self := []Link{{id, c.Title}}
	var albums, playlists, artists []Card
	for _, s := range body {
		if shelf := at(s, "musicShelfRenderer"); shelf != nil {
			if nav := at(shelf, "bottomEndpoint"); c.AllSongs == "" && pageType(nav) == pagePlaylist {
				c.AllSongs = strings.TrimPrefix(browseID(nav), "VL")
			}
			c.Tracks = append(c.Tracks, parseTracks(list(shelf, "contents"))...)
			continue
		}
		shelf := at(s, "musicCarouselShelfRenderer")
		title := runsText(at(shelf, "header", "musicCarouselShelfBasicHeaderRenderer", "title"))
		c.Tracks = append(c.Tracks, parseVideos(list(shelf, "contents"))...)
		for _, card := range parseCards(list(shelf, "contents")) {
			switch card.Kind {
			case KindAlbum:
				// 「アルバム」の棚のカードには種類が書かれていない
				card.Single = card.Single && title != shelfAlbums
				if len(card.Artists) == 0 {
					card.Artists = self
				}
				albums = append(albums, card)
			case KindPlaylist:
				playlists = append(playlists, card)
			case KindArtist:
				artists = append(artists, card)
			}
		}
	}
	c.Shelves = albumShelves(albums)
	c.Shelves = addShelf(c.Shelves, "プレイリスト", playlists, shelfSize)
	c.Shelves = addShelf(c.Shelves, "似ているアーティスト", artists, shelfSize)
	if c.AllSongs != "" {
		// ページには人気の曲しかないので、全曲のプレイリストをキューに使う
		if p, err := fetchPlaylist(ctx, c.AllSongs, 100); err != nil {
			log.Printf("アーティストの全曲を取得できません: %v", err)
		} else {
			c.Queue = p.Tracks
			for _, t := range c.Tracks {
				if !slices.ContainsFunc(c.Queue, func(q Track) bool { return q.ID == t.ID }) {
					c.Queue = append(c.Queue, t)
				}
			}
		}
	}
	return c, nil
}

// fetchAlbums はアルバムの棚を全件に差し替えたものを返す
func fetchAlbums(ctx context.Context, artist *Collection) (*Collection, error) {
	v, err := browse(ctx, discography+artist.ID, newestFirst)
	if err != nil {
		return nil, err
	}
	var cards []Card
	_, body := sections(v)
	for _, s := range body {
		grid := at(s, "gridRenderer")
		cards = append(cards, parseCards(list(grid, "items"))...)
		for token := str(grid, "continuations", 0, "nextContinuationData", "continuation"); token != ""; {
			v, err := call(ctx, "browse", map[string]any{"continuation": token})
			if err != nil {
				return nil, err
			}
			grid := at(v, "continuationContents", "gridContinuation")
			more := parseCards(list(grid, "items"))
			if len(more) == 0 {
				break
			}
			cards = append(cards, more...)
			token = str(grid, "continuations", 0, "nextContinuationData", "continuation")
		}
	}
	for i := range cards {
		if len(cards[i].Artists) == 0 {
			cards[i].Artists = []Link{{artist.ID, artist.Title}}
		}
	}
	if len(cards) == 0 {
		return artist, nil
	}
	full := *artist
	rest := slices.DeleteFunc(slices.Clone(artist.Shelves), func(s Shelf) bool {
		return s.Title == shelfAlbums || s.Title == shelfSingles
	})
	full.Shelves = append(albumShelves(cards), rest...)
	return &full, nil
}

// searchBody には結果の棚のほかに、別の検索への案内が入ることがある
func searchBody(v any) []any {
	return list(v, "contents", "tabbedSearchResultsRenderer", "tabs", 0, "tabRenderer", "content", "sectionListRenderer", "contents")
}

func search(ctx context.Context, query string) (*Collection, error) {
	filters := []string{filterSongs, filterArtists, filterAlbums, filterPlaylists}
	found := make([][]any, len(filters))
	errs := make([]error, len(filters))
	var wg sync.WaitGroup
	for i, filter := range filters {
		wg.Go(func() {
			v, err := call(ctx, "search", map[string]any{"query": query, "params": filter})
			errs[i] = err
			found[i] = shelfItems(searchBody(v))
		})
	}
	wg.Wait()
	if err := errors.Join(errs...); err != nil {
		return nil, err
	}
	c := &Collection{Kind: KindSearch, Title: query, Tracks: parseTracks(found[0])}
	c.Tracks = c.Tracks[:min(searchSongs, len(c.Tracks))]
	c.Shelves = addShelf(c.Shelves, "アーティスト", parseCards(found[1]), shelfSize)
	c.Shelves = addShelf(c.Shelves, shelfAlbums, parseCards(found[2]), shelfSize)
	c.Shelves = addShelf(c.Shelves, "プレイリスト", parseCards(found[3]), shelfSize)
	return c, nil
}

type cached struct {
	*Collection
	at time.Time
}

// pageCache は開いたページを短い間だけ覚える
type pageCache struct {
	mu    sync.Mutex
	pages map[Route]cached
}

func (p *pageCache) get(r Route) *Collection {
	p.mu.Lock()
	defer p.mu.Unlock()
	if c, ok := p.pages[r]; ok && time.Since(c.at) < r.ttl() {
		return c.Collection
	}
	return nil
}

func (r Route) ttl() time.Duration {
	if r.Kind == KindHome || r.Kind == KindExplore || r.Kind == KindGenre {
		return homeTTL
	}
	return collectionTTL
}

func (p *pageCache) drop(r Route) {
	p.mu.Lock()
	defer p.mu.Unlock()
	delete(p.pages, r)
}

func (p *pageCache) clear() {
	p.mu.Lock()
	defer p.mu.Unlock()
	clear(p.pages)
}

func (p *pageCache) put(r Route, c *Collection) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.pages == nil {
		p.pages = map[Route]cached{}
	}
	if len(p.pages) >= collectionsMax {
		var oldest Route
		for r, c := range p.pages {
			if o, ok := p.pages[oldest]; !ok || c.at.Before(o.at) {
				oldest = r
			}
		}
		delete(p.pages, oldest)
	}
	p.pages[r] = cached{c, time.Now()}
}

func (k Kind) url(id string) string {
	path := map[Kind]string{KindAlbum: "browse/", KindPlaylist: "playlist?list=", KindArtist: "channel/"}[k]
	return "https://music.youtube.com/" + path + id
}

// playlistID はYouTubeのURLからプレイリストのIDを取り出す
func playlistID(text string) string {
	text = strings.TrimSpace(text)
	if !strings.Contains(text, "://") {
		text = "https://" + text
	}
	u, err := url.Parse(text)
	if err != nil {
		return ""
	}
	switch u.Hostname() {
	case "youtube.com", "www.youtube.com", "m.youtube.com", "music.youtube.com", "youtu.be":
		return u.Query().Get("list")
	}
	return ""
}
