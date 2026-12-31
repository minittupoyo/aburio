package main

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/netip"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"time"
)

const (
	chunkSize   = 1 << 20
	audioFormat = "bestaudio[acodec=mp4a.40.2]/bestaudio[ext=m4a]/18"
	fastClient  = "youtube:player_client=visionos;skip=hls,dash,translated_subs"
)

type stream struct {
	URL         string            `json:"url"`
	Headers     map[string]string `json:"http_headers"`
	AvailableAt float64           `json:"available_at"`
}

func dataDir() (string, error) {
	if runtime.GOOS != "linux" {
		return os.UserConfigDir()
	}
	if dir := os.Getenv("XDG_DATA_HOME"); dir != "" {
		return dir, nil
	}
	home, err := os.UserHomeDir()
	return filepath.Join(home, ".local", "share"), err
}

func resolve(ctx context.Context, id string, fast bool) (*stream, error) {
	ytdlp, deno, err := ensureTools(false)
	if err != nil {
		return nil, err
	}
	ctx, cancel := context.WithTimeout(ctx, time.Minute)
	defer cancel()
	args := []string{"--ignore-config", "--no-playlist", "-J", "-f", audioFormat, "--js-runtimes", "deno:" + deno}
	if fast {
		args = append(args, "--extractor-args", fastClient)
	}
	args = append(args, "--", "https://music.youtube.com/watch?v="+id)
	cmd := exec.CommandContext(ctx, ytdlp, args...)
	hideConsole(cmd)
	out, err := cmd.Output()
	if err != nil {
		var exit *exec.ExitError
		if errors.As(err, &exit) {
			lines := strings.Split(strings.TrimSpace(string(exit.Stderr)), "\n")
			return nil, errors.New(lines[len(lines)-1])
		}
		return nil, err
	}
	var s stream
	return &s, json.Unmarshal(out, &s)
}

// streamClient はURLを発行した時と同じIPv4/IPv6で接続する。違うと拒否される
func streamClient(rawURL string) *http.Client {
	network := "tcp"
	if u, err := url.Parse(rawURL); err == nil {
		if ip, err := netip.ParseAddr(u.Query().Get("ip")); err == nil {
			network = "tcp6"
			if ip.Is4() {
				network = "tcp4"
			}
		}
	}
	dialer := &net.Dialer{Timeout: 20 * time.Second}
	return &http.Client{Timeout: 30 * time.Second, Transport: &http.Transport{
		Proxy: http.ProxyFromEnvironment,
		DialContext: func(ctx context.Context, _, addr string) (net.Conn, error) {
			return dialer.DialContext(ctx, network, addr)
		},
	}}
}

// download は分割して取得する。一括取得は帯域を絞られる
func download(ctx context.Context, s *stream) ([]byte, error) {
	if wait := time.Until(time.UnixMilli(int64(s.AvailableAt*1000) + 500)); wait > 0 {
		select {
		case <-time.After(min(wait, 30*time.Second)):
		case <-ctx.Done():
			return nil, ctx.Err()
		}
	}
	client := streamClient(s.URL)
	defer client.CloseIdleConnections()
	var data bytes.Buffer
	for {
		req, err := http.NewRequestWithContext(ctx, "GET", s.URL, nil)
		if err != nil {
			return nil, err
		}
		for k, v := range s.Headers {
			req.Header.Set(k, v)
		}
		req.Header.Set("Range", fmt.Sprintf("bytes=%d-%d", data.Len(), data.Len()+chunkSize-1))
		res, err := client.Do(req)
		if err != nil {
			return nil, err
		}
		n, err := io.Copy(&data, res.Body)
		res.Body.Close()
		if err != nil {
			return nil, err
		}
		if res.StatusCode == http.StatusOK {
			return data.Bytes(), nil
		}
		if res.StatusCode != http.StatusPartialContent {
			return nil, fmt.Errorf("音声の取得に失敗しました: %s", res.Status)
		}
		_, size, _ := strings.Cut(res.Header.Get("Content-Range"), "/")
		total, err := strconv.Atoi(size)
		if n == 0 || (err == nil && data.Len() >= total) || (err != nil && n < chunkSize) {
			return data.Bytes(), nil
		}
	}
}

func fetchAudio(ctx context.Context, id string) (data []byte, err error) {
	// 速いクライアントの403は取り直すと通ることが多い
	for _, fast := range []bool{true, true, false} {
		var s *stream
		if s, err = resolve(ctx, id, fast); err == nil {
			if data, err = download(ctx, s); err == nil {
				return data, nil
			}
		}
		if ctx.Err() != nil {
			return nil, ctx.Err()
		}
	}
	return nil, err
}
