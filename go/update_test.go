package main

import (
	"archive/tar"
	"archive/zip"
	"bytes"
	"compress/gzip"
	"crypto/ed25519"
	"crypto/sha256"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/egoist/mygo/ui"
)

func TestVersions(t *testing.T) {
	a, _ := parseVersion("0.10.0")
	b, _ := parseVersion("0.9.9")
	if slices.Compare(a, b) <= 0 {
		t.Error("数値で比較していない")
	}
	for _, v := range []string{"", "1.2", "1.2.3.4", "1.2.x", "1.-2.3", version + "-go"} {
		if _, err := parseVersion(v); err == nil {
			t.Errorf("%qが通る", v)
		}
	}
	if _, err := parseVersion(version); err != nil {
		t.Error(err)
	}
}

// fakeReleases は9.9.9を公開しているリリースページ
func fakeReleases(t *testing.T, u *updater, files map[string][]byte) (tamper func()) {
	public, private, _ := ed25519.GenerateKey(nil)
	sums := fmt.Sprintf("%064d  aburio-9.9.9-linux-x86_64.tar.gz\n", 0)
	for name, data := range files {
		sums = fmt.Sprintf("%x  %s\n", sha256.Sum256(data), name) + sums
	}
	sig := ed25519.Sign(private, []byte(sums))
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch name := filepath.Base(r.URL.Path); {
		case r.URL.Path == "/latest/download/SHA256SUMS":
			w.Write([]byte(sums))
		case r.URL.Path == "/latest/download/SHA256SUMS.sig":
			w.Write(sig)
		case r.URL.Path == "/download/v9.9.9/"+name && files[name] != nil:
			w.Write(files[name])
		default:
			http.NotFound(w, r)
		}
	}))
	t.Cleanup(server.Close)
	u.releases, u.key, u.current = server.URL, public, "0.3.0"
	return func() { sums = strings.Replace(sums, "9.9.9", "9.9.8", 1) }
}

func portableAsset(t *testing.T, u *updater, program string) (string, []byte) {
	name, err := u.asset("9.9.9")
	if err != nil {
		t.Skip(err)
	}
	var b bytes.Buffer
	if runtime.GOOS == "windows" {
		z := zip.NewWriter(&b)
		w, _ := z.Create("aburio-9.9.9-windows-x86_64/aburio.exe")
		w.Write([]byte(program))
		z.Close()
		return name, b.Bytes()
	}
	gz := gzip.NewWriter(&b)
	w := tar.NewWriter(gz)
	w.WriteHeader(&tar.Header{Name: strings.TrimSuffix(name, ".tar.gz") + "/aburio", Size: int64(len(program)), Mode: 0o755})
	w.Write([]byte(program))
	w.Close()
	gz.Close()
	return name, b.Bytes()
}

func TestUpdatePortable(t *testing.T) {
	dir := t.TempDir()
	u := &updater{exe: filepath.Join(dir, "aburio.exe"), dir: filepath.Join(dir, "update"), kind: installPortable}
	os.WriteFile(u.exe, []byte("古い"), 0o755)
	name, data := portableAsset(t, u, "新しい")
	files := map[string][]byte{name: data}
	tamper := fakeReleases(t, u, files)

	r, err := u.check()
	if err != nil || r == nil || r.version != "9.9.9" {
		t.Fatal(r, err)
	}
	if restart, err := u.apply(r); !restart || err != nil {
		t.Fatal(restart, err)
	}
	if got, _ := os.ReadFile(u.exe); string(got) != "新しい" {
		t.Errorf("入れ替わらない: %s", got)
	}
	u.cleanUp()
	if left, _ := os.ReadDir(dir); len(left) != 1 {
		t.Errorf("残ったファイル: %v", left)
	}

	files[name] = append(slices.Clone(data), 0)
	if _, err := u.apply(r); err == nil {
		t.Error("改ざんされたファイルが通る")
	}
	u.current = "9.9.9"
	if r, err := u.check(); r != nil || err != nil {
		t.Error("同じ版を新しいとみなす", err)
	}
	u.current = "0.3.0"
	tamper()
	if _, err := u.check(); err == nil {
		t.Error("改ざんされた一覧が通る")
	}
}

func TestUpdateSetup(t *testing.T) {
	dir := t.TempDir()
	var ran []string
	u := &updater{dir: filepath.Join(dir, "update"), kind: installSetup, start: func(name string, args ...string) error {
		data, err := os.ReadFile(name)
		ran = append([]string{string(data)}, args...)
		return err
	}}
	name, _ := u.asset("9.9.9")
	fakeReleases(t, u, map[string][]byte{name: []byte("setup")})
	r, err := u.check()
	if err != nil {
		t.Fatal(err)
	}
	if restart, err := u.apply(r); restart || err != nil || !slices.Equal(ran, []string{"setup", "/S", "/UPDATE"}) {
		t.Error(restart, err, ran)
	}
}

func TestInstallKind(t *testing.T) {
	dir := t.TempDir()
	exe := filepath.Join(dir, "aburio.exe")
	if runtime.GOOS == "windows" {
		if k := kindOf(exe); k != installPortable {
			t.Error(k)
		}
		os.WriteFile(filepath.Join(dir, "uninstall.exe"), nil, 0o644)
		if k := kindOf(exe); k != installSetup {
			t.Error(k)
		}
	}
	if k := kindOf(filepath.Join(dir, "ない", "aburio")); k != installManual {
		t.Error(k)
	}
}

func TestUpdateView(t *testing.T) {
	a := newApp()
	offline(a)
	dir := t.TempDir()
	a.updater = &updater{exe: filepath.Join(dir, "aburio.exe"), dir: filepath.Join(dir, "update"), kind: installPortable}
	os.WriteFile(a.updater.exe, []byte("古い"), 0o755)
	name, data := portableAsset(t, a.updater, "新しい")
	fakeReleases(t, a.updater, map[string][]byte{name: data})
	quit := 0
	a.quit = func(restart bool) {
		if restart {
			quit++
		}
	}
	tt := ui.NewTester(a.view, 1280, 2600)
	a.showRoot(Route{Kind: KindSettings})
	tt.Advance(time.Second)
	// yt-dlpの更新にも同じ名前のボタンがあるので、直接呼ぶ
	a.updateButton()
	waitFor(t, tt, "更新の表示", func() bool { return tt.HasText("9.9.9があります。更新後に起動し直します") })
	if err := tt.Click("更新する"); err != nil {
		t.Fatal(err)
	}
	waitFor(t, tt, "再起動", func() bool { return quit == 1 })
	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("追従しない読み取り: %v", u)
	}
}

func TestOnlineUpdate(t *testing.T) {
	online(t)
	u := newUpdater()
	u.current = "0.0.1"
	r, err := u.check()
	if err != nil || r == nil {
		t.Fatal(r, err)
	}
	for _, kind := range []installKind{installSetup, installPortable} {
		u.kind = kind
		name, err := u.asset(r.version)
		t.Log(name, err)
		if err != nil || findHash(r.sums, name) == "" {
			t.Errorf("%sが公開されていない", name)
		}
	}
}
