# aburio(Go版)

Rust版と同じ機能を[MyGo](https://mygo.run/)のネイティブUIで作り直したもの。`library.json`は初回に読み込むだけで、以降は同じフォルダの`library-go.json`に保存する。

## 動作環境

- Windows 10以降、macOS 13以降
- Linux: GTK 4.14以降(Ubuntu 24.04、Debian 13など)

## ビルド

Go 1.27.5以降が必要。cgoは使わないので、どの環境からでも全環境向けにビルドできる。

```sh
go run .
go test .
ABURIO_ONLINE=1 go test .  # YouTube Musicなどに接続するテストも行う
```

## 配布ファイル

GitHub Actions(`.github/workflows/go.yml`)が全環境分を作り、`release-assets`として保存する。手元では次のとおり。出力先は`dist/`。

```sh
go tool mygo build -skip-installer -platform windows/amd64,linux/amd64,linux/arm64
./packaging/package.sh        # Linuxで実行。makensisとpython3が必要
go tool mygo build -skip-dmg -platform darwin/arm64
./packaging/package-macos.sh  # macOSで実行
```

バージョンは`mygo.json`で管理する。ファイル名と署名の鍵はRust版と共通で、Rust版のアプリからもそのまま更新できる。
