package main

import (
	"archive/tar"
	"archive/zip"
	"bytes"
	"compress/gzip"
	"crypto/ed25519"
	_ "embed"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"slices"
	"strconv"
	"strings"

	"github.com/egoist/mygo"
)

//go:embed mygo.json
var manifest []byte

var version = func() string {
	var m struct{ Version string }
	if err := json.Unmarshal(manifest, &m); err != nil {
		panic(err)
	}
	return m.Version
}()

const (
	releasesURL = "https://github.com/minittupoyo/aburio/releases"
	// SHA256SUMS.sigを検証する公開鍵。Rust版と共通
	updateKey = "dce2f4c0b0543a1e8f5b93e72a10406fca203601417750ae464c772b31a7cf2b"
)

// installKind は導入方法。更新の当て方が変わる
type installKind int

const (
	// 自分では置き換えられないので通知だけする
	installManual installKind = iota
	installSetup
	// zipやtar.gzから展開した実行ファイル
	installPortable
	installMacPkg
	// パッケージマネージャーが更新する
	installManaged
)

type release struct {
	version string
	// 署名を検証済みのSHA256SUMS
	sums string
}

type updater struct {
	releases, current string
	key               ed25519.PublicKey
	exe, dir          string
	kind              installKind
	start             func(name string, args ...string) error
}

func newUpdater() *updater {
	key, err := hex.DecodeString(updateKey)
	if err != nil {
		panic(err)
	}
	u := &updater{releases: releasesURL, current: version, key: key,
		start: func(name string, args ...string) error { return exec.Command(name, args...).Start() }}
	exe, err := os.Executable()
	if err != nil {
		return u
	}
	if real, err := filepath.EvalSymlinks(exe); err == nil {
		exe = real
	}
	data, err := dataDir()
	if err != nil {
		return u
	}
	u.exe, u.dir, u.kind = exe, filepath.Join(data, "aburio", "update"), kindOf(exe)
	return u
}

func kindOf(exe string) installKind {
	under := func(dir string) bool { return strings.HasPrefix(exe, dir+"/") }
	switch {
	case runtime.GOOS == "windows":
		if _, err := os.Stat(filepath.Join(filepath.Dir(exe), "uninstall.exe")); err == nil {
			return installSetup
		}
	case runtime.GOOS == "darwin":
		if under("/Applications/aburio.app") {
			return installMacPkg
		}
		return installManual
	case under("/opt") || under("/usr") && !under("/usr/local"):
		if st, err := os.Stat("/var/lib/pacman/local"); err == nil && st.IsDir() {
			return installManaged
		}
		return installManual
	}
	// 同じフォルダに書き込めなければ置き換えられない
	probe, err := os.CreateTemp(filepath.Dir(exe), ".aburio-probe-*")
	if err != nil {
		return installManual
	}
	probe.Close()
	os.Remove(probe.Name())
	return installPortable
}

// cleanUp は前回の更新で残ったファイルを消す
func (u *updater) cleanUp() {
	if u.dir != "" {
		os.RemoveAll(u.dir)
	}
	if u.kind == installPortable && runtime.GOOS == "windows" {
		os.Remove(u.exe + ".old")
	}
}

func parseVersion(v string) ([]int, error) {
	var out []int
	for part := range strings.SplitSeq(v, ".") {
		n, err := strconv.ParseUint(part, 10, 31)
		if err != nil {
			return nil, fmt.Errorf("バージョンが不正です: %q", v)
		}
		out = append(out, int(n))
	}
	if len(out) != 3 {
		return nil, fmt.Errorf("バージョンが不正です: %q", v)
	}
	return out, nil
}

func releaseVersion(sums string) string {
	for word := range strings.FieldsSeq(sums) {
		if v, ok := strings.CutPrefix(strings.TrimPrefix(word, "*"), "aburio-"); ok {
			if v, ok := strings.CutSuffix(v, "-linux-x86_64.tar.gz"); ok {
				return v
			}
		}
	}
	return ""
}

// check は今より新しいリリースがあれば返す
func (u *updater) check() (*release, error) {
	base := u.releases + "/latest/download/SHA256SUMS"
	sums, err := getTool(base)
	if err != nil {
		return nil, err
	}
	sig, err := getTool(base + ".sig")
	if err != nil {
		return nil, fmt.Errorf("署名がありません: %w", err)
	}
	if !ed25519.Verify(u.key, sums, sig) {
		return nil, errors.New("署名が一致しません")
	}
	r := &release{version: releaseVersion(string(sums)), sums: string(sums)}
	latest, err := parseVersion(r.version)
	if err != nil {
		return nil, err
	}
	current, err := parseVersion(u.current)
	if err != nil {
		return nil, err
	}
	if slices.Compare(latest, current) <= 0 {
		return nil, nil
	}
	return r, nil
}

func (u *updater) asset(version string) (string, error) {
	arch := map[string]string{"amd64": "x86_64", "arm64": "aarch64"}[runtime.GOARCH]
	switch {
	case u.kind == installSetup:
		return fmt.Sprintf("aburio-%s-windows-%s-setup.exe", version, arch), nil
	case u.kind == installMacPkg:
		return fmt.Sprintf("aburio-%s-macos-%s.pkg", version, arch), nil
	case u.kind == installPortable && runtime.GOOS == "windows":
		return fmt.Sprintf("aburio-%s-windows-%s.zip", version, arch), nil
	case u.kind == installPortable && runtime.GOOS == "linux":
		return fmt.Sprintf("aburio-%s-linux-%s.tar.gz", version, arch), nil
	}
	return "", errors.New("この環境は自動で更新できません")
}

// apply は更新を当てる。restartならアプリが自分で起動し直す
func (u *updater) apply(r *release) (restart bool, err error) {
	name, err := u.asset(r.version)
	if err != nil {
		return false, err
	}
	data, err := getVerified(fmt.Sprintf("%s/download/v%s/%s", u.releases, r.version, name), r.sums, name)
	if err != nil {
		return false, err
	}
	if u.kind == installPortable {
		stem := strings.TrimSuffix(strings.TrimSuffix(name, ".zip"), ".tar.gz")
		read, member := untarFile, stem+"/aburio"
		if strings.HasSuffix(name, ".zip") {
			read, member = unzipFile, member+".exe"
		}
		program, err := read(data, member)
		if err != nil {
			return false, fmt.Errorf("展開できません: %w", err)
		}
		return true, replaceFile(u.exe, program)
	}
	if err := os.MkdirAll(u.dir, 0o755); err != nil {
		return false, err
	}
	file := filepath.Join(u.dir, name)
	if err := os.WriteFile(file, data, 0o755); err != nil {
		return false, err
	}
	if u.kind == installMacPkg {
		return false, u.start("open", file)
	}
	// インストーラーが終了を待ち、入れ替えてから起動し直す
	return false, u.start(file, "/S", "/UPDATE")
}

func unzipFile(data []byte, member string) ([]byte, error) {
	archive, err := zip.NewReader(bytes.NewReader(data), int64(len(data)))
	if err != nil {
		return nil, err
	}
	f, err := archive.Open(member)
	if err != nil {
		return nil, err
	}
	defer f.Close()
	return io.ReadAll(f)
}

func untarFile(data []byte, member string) ([]byte, error) {
	gz, err := gzip.NewReader(bytes.NewReader(data))
	if err != nil {
		return nil, err
	}
	for archive := tar.NewReader(gz); ; {
		h, err := archive.Next()
		if err != nil {
			return nil, fmt.Errorf("%s: %w", member, err)
		}
		if h.Name == member && h.Typeflag == tar.TypeReg {
			return io.ReadAll(archive)
		}
	}
}

// replaceFile は別名で書いてから入れ替える。Windowsは実行中のファイルの改名だけができる
func replaceFile(path string, data []byte) error {
	next, old := path+".new", path+".old"
	if err := os.WriteFile(next, data, 0o755); err != nil {
		return err
	}
	if runtime.GOOS != "windows" {
		return os.Rename(next, path)
	}
	os.Remove(old)
	if err := os.Rename(path, old); err != nil {
		return err
	}
	if err := os.Rename(next, path); err != nil {
		return errors.Join(err, os.Rename(old, path))
	}
	return nil
}

type updatePhase int

const (
	updateIdle updatePhase = iota
	updateChecking
	updateLatest
	updateAvailable
	updateApplying
)

type updateState struct {
	phase   updatePhase
	release *release
}

func (st updateState) busy() bool { return st.phase == updateChecking || st.phase == updateApplying }

// checkUpdate はmanualでなければ、更新があるときだけ知らせる
func (a *App) checkUpdate(manual bool) {
	if a.updater.kind == installManaged || a.update.Peek().busy() {
		return
	}
	a.update.Set(updateState{phase: updateChecking})
	go func() {
		r, err := a.updater.check()
		a.post(func() {
			switch {
			case err != nil:
				a.update.Set(updateState{})
				if manual {
					a.toast("更新を確認できません: " + err.Error())
				} else {
					log.Printf("更新を確認できません: %v", err)
				}
			case r == nil:
				a.update.Set(updateState{phase: updateLatest})
			default:
				a.update.Set(updateState{updateAvailable, r})
				if !manual {
					a.toast("aburio " + r.version + "が利用できます。設定から更新できます")
				}
			}
		})
	}()
}

func (a *App) applyUpdate() {
	r := a.update.Peek().release
	if a.updater.kind == installManual {
		if err := mygo.Shell.OpenExternal(releasesURL + "/tag/v" + r.version); err != nil {
			a.toast("ページを開けません: " + err.Error())
		}
		return
	}
	a.update.Set(updateState{updateApplying, r})
	go func() {
		restart, err := a.updater.apply(r)
		a.post(func() {
			if err != nil {
				a.update.Set(updateState{updateAvailable, r})
				a.toast("更新できません: " + err.Error())
				return
			}
			a.quit(restart)
		})
	}()
}

func quitApp(restart bool) {
	if restart {
		mygo.App.Relaunch()
		return
	}
	mygo.App.Quit()
}

// updateButton は状態に応じて確認か適用をする
func (a *App) updateButton() {
	switch st := a.update.Peek(); {
	case st.busy():
	case st.phase == updateAvailable:
		a.applyUpdate()
	default:
		a.checkUpdate(true)
	}
}

func (a *App) updateNote() string {
	st := a.update.Get()
	switch st.phase {
	case updateChecking:
		return "確認しています"
	case updateLatest:
		return version + "は最新です"
	case updateApplying:
		return st.release.version + "をダウンロードしています"
	case updateAvailable:
		switch a.updater.kind {
		case installMacPkg:
			return st.release.version + "があります。アプリを終了してインストーラーを開きます"
		case installManual:
			return st.release.version + "があります"
		}
		return st.release.version + "があります。更新後に起動し直します"
	}
	return "現在のバージョンは" + version + "です"
}

func (a *App) updateLabel() string {
	if st := a.update.Get(); st.phase != updateAvailable && st.phase != updateApplying {
		return "更新を確認"
	}
	if a.updater.kind == installManual {
		return "ダウンロードページ"
	}
	return "更新する"
}
