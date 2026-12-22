# aburio

GPUI製のYouTube Musicデスクトップクライアント。デザインはMaterial Design 3 Expressive。

## 動作環境

システムに必要なのは、デスクトップ環境に通常含まれる次のものだけ。

- Linux: glibc 2.35以降、ALSA(`libasound`)、`libxcb`、`libxkbcommon`、`libxkbcommon-x11`、Vulkanドライバ
- Windows、macOS: 追加の導入は不要(ビルドと動作は未確認)

yt-dlpとDenoは初回起動時に公式のリリースから取得し、SHA-256を検証してアプリのデータフォルダ(Linuxは`~/.local/share/aburio/bin`)に置く。合計約140MB。yt-dlpは自動で更新する。手元のものを使う場合は環境変数`ABURIO_YTDLP`、`ABURIO_DENO`で指定する。

## ビルド

```sh
cargo run --release
```

ビルドに必要なパッケージ(Ubuntu/Debian)は`packaging/linux-deps.sh`を参照。

配布用のLinuxバイナリは、Dockerで`./packaging/build-linux.sh`を実行すると`dist/aburio`にできる。Windows、macOSを含む各環境のビルドはGitHub Actions(`.github/workflows/build.yml`)で行う。

## 操作

| キー | 動作 |
| --- | --- |
| Space | 再生/一時停止 |
| ← / → | 5秒戻る/進む |
| Ctrl+← / Ctrl+→ | 前の曲/次の曲 |
| / または Ctrl+F | 検索 |
| Esc | 戻る |

## 制限

- ログインには未対応。お気に入りと再生履歴は`~/.local/share/aburio/library.json`に保存する
- 非公式APIを使うため、YouTube側の変更で動かなくなることがある

同梱物: [Material Symbols](https://github.com/google/material-design-icons)(Apache-2.0)、[Google Sans Flex](https://fonts.google.com/specimen/Google+Sans+Flex)、[Noto Sans JP](https://github.com/notofonts/noto-cjk)(いずれもOFL-1.1)。
