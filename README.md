# aburio

GPUI製のYouTube Musicデスクトップクライアント。デザインはMaterial Design 3 Expressive。

## 動作環境

システムに必要なのは、デスクトップ環境に通常含まれる次のものだけ。

- Linux: glibc 2.35以降、ALSA(`libasound`)、`libxcb`、`libxkbcommon`、`libxkbcommon-x11`、Vulkanドライバ
- Windows、macOS: 追加の導入は不要(macOSは実機で動作を確認。WindowsはCIでビルドのみ確認し、動作は未確認)

yt-dlpとDenoは初回起動時に公式のリリースから取得し、SHA-256を検証してアプリのデータフォルダ(Linuxは`~/.local/share/aburio/bin`)に置く。合計約190MB。yt-dlpは自動で更新する。手元のものを使う場合は環境変数`ABURIO_YTDLP`、`ABURIO_DENO`で指定する。

## ビルド

```sh
cargo run --release
```

Rust 1.100以降が必要。

ビルドに必要なパッケージ(Ubuntu/Debian)は`packaging/linux-deps.sh`を参照。

配布用のLinuxバイナリは、Dockerで`./packaging/build-linux.sh`を実行すると`dist/aburio`にできる。Windows、macOSを含む各環境のビルドはGitHub Actions(`.github/workflows/build.yml`)で行う。

## 歌詞

[LRCLIB](https://lrclib.net)の同期歌詞を表示し、行を押すとその位置へ移動する。見つからない場合はYouTube Musicの歌詞を表示する。歌詞パネルを開くと、曲名、アーティスト名、アルバム名、曲の長さをLRCLIBへ送る。

## 操作

左の「設定」で、関連曲の自動追加、再生履歴、配色、歌詞の取得元、キャッシュなどを変更できる。

曲を右クリックすると、次に再生、キューやプレイリストへの追加、アルバムやアーティストへの移動などを選べる。

OSの「再生中」表示とメディアキーに対応する(LinuxはMPRIS、WindowsはSMTC、macOSはNow Playing)。ウィンドウ内のキー操作は次のとおり。

| キー | 動作 |
| --- | --- |
| Space | 再生/一時停止 |
| ← / → | 5秒戻る/進む |
| Ctrl+← / Ctrl+→ | 前の曲/次の曲 |
| / または Ctrl+F | 検索 |
| Esc | 戻る |

## 制限

- ログインには未対応。プレイリストはこのアプリ内にのみ作成され、YouTube Musicとは同期しない。プレイリスト、お気に入り、再生履歴は`~/.local/share/aburio/library.json`に保存する
- 非公式APIを使うため、YouTube側の変更で動かなくなることがある

## ライセンス

[GPL-3.0-only](LICENSE)。第三者の著作物は[THIRD_PARTY.md](THIRD_PARTY.md)を参照。

YouTube、YouTube MusicはGoogle LLCの商標。このアプリはGoogleとは関係のない非公式のクライアント。
