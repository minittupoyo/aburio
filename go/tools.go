package main

import (
	"archive/zip"
	"bytes"
	"cmp"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"log"
	"net/http"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"time"
)

const (
	ytdlpRelease = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/"
	denoRelease  = "https://github.com/denoland/deno/releases/latest/download/"
	toolsMaxAge  = 3 * 24 * time.Hour
)

var (
	toolsClient = &http.Client{Timeout: 10 * time.Minute}
	toolsLock   sync.Mutex
)

// ensureTools はyt-dlpとDenoを用意する。置き場所と形式はRust版と共通。
// updateはyt-dlpの更新を強制的に確認する
func ensureTools(update bool) (ytdlp, deno string, err error) {
	ytdlp, deno = os.Getenv("ABURIO_YTDLP"), os.Getenv("ABURIO_DENO")
	if ytdlp != "" && deno != "" {
		return ytdlp, deno, nil
	}
	data, err := dataDir()
	if err != nil {
		return "", "", err
	}
	y, d, err := installTools(filepath.Join(data, "aburio", "bin"), update, ytdlp == "", deno == "")
	return cmp.Or(ytdlp, y), cmp.Or(deno, d), err
}

func installTools(bin string, update, needYtdlp, needDeno bool) (ytdlp, deno string, err error) {
	toolsLock.Lock()
	defer toolsLock.Unlock()
	if needYtdlp {
		dir := filepath.Join(bin, "yt-dlp-dist")
		if _, err := installedYtdlp(dir); err != nil {
			if err := installYtdlp(dir); err != nil {
				return "", "", fmt.Errorf("yt-dlpの取得に失敗しました: %w", err)
			}
		} else if update || stale(filepath.Join(dir, ".installed")) {
			if err := installYtdlp(dir); err != nil {
				if update {
					return "", "", err
				}
				// 更新できなくても手元の版で続行する
				log.Printf("yt-dlpを更新できません: %v", err)
			}
		}
		if ytdlp, err = installedYtdlp(dir); err != nil {
			return "", "", err
		}
	}
	if needDeno {
		deno = filepath.Join(bin, exeName("deno"))
		if _, err := os.Stat(deno); errors.Is(err, fs.ErrNotExist) {
			if err := installDeno(deno); err != nil {
				return "", "", fmt.Errorf("Denoの取得に失敗しました: %w", err)
			}
		}
	}
	return ytdlp, deno, nil
}

func exeName(name string) string {
	if runtime.GOOS == "windows" {
		return name + ".exe"
	}
	return name
}

func stale(path string) bool {
	info, err := os.Stat(path)
	return err != nil || time.Since(info.ModTime()) > toolsMaxAge
}

// installedYtdlp が読む.installedには、zipのハッシュと実行ファイル名が入っている
func installedYtdlp(dir string) (string, error) {
	marker, err := os.ReadFile(filepath.Join(dir, ".installed"))
	if err != nil {
		return "", err
	}
	lines := strings.Split(strings.TrimSpace(string(marker)), "\n")
	if len(lines) < 2 {
		return "", errors.New("yt-dlpの記録が壊れています")
	}
	path := filepath.Join(dir, strings.TrimSpace(lines[1]))
	_, err = os.Stat(path)
	return path, err
}

func installYtdlp(dir string) error {
	name := map[string]string{
		"linux/amd64": "yt-dlp_linux.zip", "linux/arm64": "yt-dlp_linux_aarch64.zip",
		"windows/amd64": "yt-dlp_win.zip", "windows/arm64": "yt-dlp_win_arm64.zip",
		"darwin/amd64": "yt-dlp_macos.zip", "darwin/arm64": "yt-dlp_macos.zip",
	}[runtime.GOOS+"/"+runtime.GOARCH]
	if name == "" {
		return errors.New("未対応の環境です")
	}
	sums, err := getTool(ytdlpRelease + "SHA2-256SUMS")
	if err != nil {
		return err
	}
	marker := filepath.Join(dir, ".installed")
	if current, err := os.ReadFile(marker); err == nil {
		if hash, _, _ := strings.Cut(string(current), "\n"); hash == findHash(string(sums), name) {
			// 最新なので確認日時だけ更新する
			return os.Chtimes(marker, time.Now(), time.Now())
		}
	}
	data, err := getVerified(ytdlpRelease+name, string(sums), name)
	if err != nil {
		return err
	}
	tmp, old := dir+".tmp", dir+".old"
	for _, path := range []string{tmp, old} {
		if err := os.RemoveAll(path); err != nil {
			return err
		}
	}
	program, err := unzip(data, tmp)
	if err != nil {
		return err
	}
	sum := sha256.Sum256(data)
	if err := os.WriteFile(filepath.Join(tmp, ".installed"), []byte(hex.EncodeToString(sum[:])+"\n"+program+"\n"), 0o644); err != nil {
		return err
	}
	if err := os.Rename(dir, old); err != nil && !errors.Is(err, fs.ErrNotExist) {
		return err
	}
	if err := os.Rename(tmp, dir); err != nil {
		return errors.Join(err, os.Rename(old, dir))
	}
	return os.RemoveAll(old)
}

func installDeno(path string) error {
	arch := map[string]string{"amd64": "x86_64", "arm64": "aarch64"}[runtime.GOARCH]
	system := map[string]string{
		"linux": "unknown-linux-gnu", "windows": "pc-windows-msvc", "darwin": "apple-darwin",
	}[runtime.GOOS]
	if arch == "" || system == "" {
		return errors.New("未対応の環境です")
	}
	name := "deno-" + arch + "-" + system + ".zip"
	sums, err := getTool(denoRelease + name + ".sha256sum")
	if err != nil {
		return err
	}
	data, err := getVerified(denoRelease+name, string(sums), name)
	if err != nil {
		return err
	}
	archive, err := zip.NewReader(bytes.NewReader(data), int64(len(data)))
	if err != nil {
		return err
	}
	program, err := fs.ReadFile(archive, exeName("deno"))
	if err != nil {
		return err
	}
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return err
	}
	if err := os.WriteFile(path+".tmp", program, 0o755); err != nil {
		return err
	}
	return os.Rename(path+".tmp", path)
}

func getTool(url string) ([]byte, error) {
	res, err := toolsClient.Get(url)
	if err != nil {
		return nil, err
	}
	defer res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("%s: %s", url, res.Status)
	}
	return io.ReadAll(res.Body)
}

func getVerified(url, sums, name string) ([]byte, error) {
	want := findHash(sums, name)
	if want == "" {
		return nil, errors.New("チェックサムがありません")
	}
	data, err := getTool(url)
	if err != nil {
		return nil, err
	}
	if sum := sha256.Sum256(data); hex.EncodeToString(sum[:]) != want {
		return nil, errors.New(name + "のチェックサムが一致しません")
	}
	return data, nil
}

// findHash は「ハッシュ ファイル名」とPowerShellの「Hash : …」の形式に対応する
func findHash(sums, name string) string {
	valid := func(h string) string {
		if _, err := hex.DecodeString(h); err != nil || len(h) != 64 {
			return ""
		}
		return strings.ToLower(h)
	}
	fallback := ""
	for line := range strings.Lines(sums) {
		words := strings.Fields(line)
		if len(words) < 2 {
			continue
		}
		if strings.TrimPrefix(words[1], "*") == name {
			return valid(words[0])
		}
		if words[0] == "Hash" && fallback == "" {
			fallback = valid(words[len(words)-1])
		}
	}
	return fallback
}

// unzip は展開し、最上位にある実行ファイルの名前を返す
func unzip(data []byte, dir string) (program string, err error) {
	archive, err := zip.NewReader(bytes.NewReader(data), int64(len(data)))
	if err != nil {
		return "", err
	}
	for _, f := range archive.File {
		if !filepath.IsLocal(f.Name) {
			return "", fmt.Errorf("不正なパスです: %s", f.Name)
		}
		if f.FileInfo().IsDir() {
			continue
		}
		if program == "" && !strings.Contains(f.Name, "/") {
			program = f.Name
		}
		if err := extract(f, dir); err != nil {
			return "", err
		}
	}
	if program == "" {
		return "", errors.New("実行ファイルがありません")
	}
	return program, nil
}

func extract(f *zip.File, dir string) error {
	path := filepath.Join(dir, f.Name)
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return err
	}
	in, err := f.Open()
	if err != nil {
		return err
	}
	defer in.Close()
	data, err := io.ReadAll(in)
	if err != nil {
		return err
	}
	if f.Mode()&fs.ModeSymlink != 0 {
		if !filepath.IsLocal(filepath.Join(filepath.Dir(f.Name), string(data))) {
			return fmt.Errorf("不正なリンクです: %s", f.Name)
		}
		return os.Symlink(string(data), path)
	}
	return os.WriteFile(path, data, f.Mode().Perm()|0o600)
}
