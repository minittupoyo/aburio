package main

import (
	"context"
	"sync"

	"github.com/egoist/mygo/ui"
)

type cachedImage struct {
	bitmap *ui.Bitmap
	bytes  int
	used   int
}

// imageCache は展開後の合計が上限を超えたら、最後に使ったのが古いものから捨てる
type imageCache struct {
	sync.Mutex
	byURL        map[string]*cachedImage
	limit, total int
	clock        int
	// 棚を開いたときの同時取得を抑える
	slots chan struct{}
}

var images = &imageCache{byURL: map[string]*cachedImage{}, limit: 96 << 20, slots: make(chan struct{}, 8)}

func (c *imageCache) get(url string) *ui.Bitmap {
	c.Lock()
	defer c.Unlock()
	e := c.byURL[url]
	if e == nil {
		return nil
	}
	c.clock++
	e.used = c.clock
	return e.bitmap
}

func (c *imageCache) put(url string, b *ui.Bitmap) {
	c.Lock()
	defer c.Unlock()
	if old := c.byURL[url]; old != nil {
		c.total -= old.bytes
	}
	w, h := b.Size()
	c.clock++
	c.byURL[url] = &cachedImage{b, w * h * 4, c.clock}
	c.total += w * h * 4
	c.trim()
}

func (c *imageCache) setLimit(bytes int) {
	c.Lock()
	defer c.Unlock()
	c.limit = bytes
	c.trim()
}

func (c *imageCache) trim() {
	for c.total > c.limit && len(c.byURL) > 1 {
		oldest := ""
		for url, e := range c.byURL {
			if oldest == "" || e.used < c.byURL[oldest].used {
				oldest = url
			}
		}
		c.total -= c.byURL[oldest].bytes
		delete(c.byURL, oldest)
	}
}

func loadImage(ctx context.Context, url string, side int) (ui.ImageSource, error) {
	if b := images.get(url); b != nil {
		return b, nil
	}
	select {
	case images.slots <- struct{}{}:
		defer func() { <-images.slots }()
	case <-ctx.Done():
		return nil, ctx.Err()
	}
	data, err := fetchBytes(ctx, url)
	if err != nil {
		return nil, err
	}
	b, err := ui.DecodeBitmapScaled(data, side)
	if err != nil {
		return nil, err
	}
	images.put(url, b)
	return b, nil
}
