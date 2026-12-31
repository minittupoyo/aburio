# aburio

GPUI製のYouTube Musicデスクトップクライアント。デザインはMaterial Design 3 Expressive。

## 動作環境

システムに必要なのは、デスクトップ環境に通常含まれる次のものだけ。

- Linux: glibc 2.35以降、ALSA(`libasound`)、`libxcb`、`libxkbcommon`、`libxkbcommon-x11`、Vulkanドライバ
- Windows、macOS: 追加の導入は不要(macOSは実機で動作を確認。WindowsはCIでビルドのみ確認し、動作は未確認)

yt-dlpとDenoは初回起動時に公式のリリースから取得し、SHA-256を検証してアプリのデータフォルダ(Linuxは`~/.local/share/aburio/bin`)に置く。合計約190MB。yt-dlpは自動で更新する。手元のものを使う場合は環境変数`ABURIO_YTDLP`、`ABURIO_DENO`で指定する。

## アップデート

起動時に新しいリリースがあるか確認する(設定の「起動時に更新を確認」でオフにできる)。適用は設定の「アップデート」から行う。`SHA256SUMS`の署名とファイルのハッシュを検証してから適用する。

| 導入方法 | 動作 |
| --- | --- |
| Windows(NSIS、zip)、Linux(tar.gz) | ダウンロードして入れ替え、起動し直す |
| macOS(pkg) | インストーラーを開いてアプリを終了する |
| deb、rpm、書き込めない場所 | リリースページを開く |
| Arch Linux | `pacman`で更新する |

## インストール(Arch Linux)

x86_64では、`/etc/pacman.conf`に次を追記して`sudo pacman -Syu aburio-bin`を実行します。以降の更新は`pacman -Syu`で届きます。

```ini
[aburio]
SigLevel = Optional TrustAll
Server = https://github.com/minittupoyo/aburio/releases/latest/download
```

パッケージには署名していません。`SigLevel = Optional TrustAll`は署名を検証せずに導入する設定です。

リポジトリを追加しない場合やaarch64では、[リリース](https://github.com/minittupoyo/aburio/releases/latest)の`.pkg.tar.zst`を`sudo pacman -U <ファイル>`で導入します。

## ビルド

```sh
cargo run --release
```

Rust 1.100以降が必要。

ビルドに必要なパッケージ(Ubuntu/Debian)は`packaging/linux-deps.sh`を参照。

### インストーラー

GitHub Actions(`.github/workflows/build.yml`)が、各環境のインストーラーを`aburio-<環境>-installer`として生成する。

| 環境 | 形式 | 手元で作る場合 |
| --- | --- | --- |
| Linux | deb、rpm | `./packaging/build-linux.sh`(要Docker) |
| Windows | NSIS | `makensis -DVERSION=<バージョン> packaging/windows.nsi` |
| macOS(Apple Silicon) | pkg | `./packaging/package-macos.sh <バージョン>` |

- 出力先は`dist/`。WindowsとmacOSは先にリリースビルドが必要(macOSは`--target aarch64-apple-darwin`)
- WindowsとmacOSのインストーラーは署名していないため、初回に警告が出る
- アンインストールしても、プレイリストなどのデータは残る

deb、rpm、Arch Linuxのパッケージを使わないLinuxでは、`aburio`をPATHの通った場所に置いて次を実行すると、アプリ一覧に登録される。

```sh
install -Dm644 packaging/aburio.desktop ~/.local/share/applications/aburio.desktop
install -Dm644 assets/app/aburio.svg ~/.local/share/icons/hicolor/scalable/apps/aburio.svg
```

## リリース

`Cargo.toml`と`Cargo.lock`のバージョンを更新してコミットし、同じバージョンのタグをpushする。

```sh
git tag v<バージョン>
git push origin main v<バージョン>
```

`.github/workflows/release.yml`が各環境をビルドし、インストーラー、Linuxのtar.gz、Arch Linuxのパッケージとリポジトリのデータベース、Windowsのzip、`SHA256SUMS`を付けたリリースを下書きで作る。内容を確認してから公開する。`SHA256SUMS`の署名には、シークレット`UPDATE_SIGNING_KEY`にEd25519の秘密鍵(PEM)が必要。鍵を変えると`src/update.rs`の公開鍵も変える必要があり、配布済みのアプリは自動で更新できなくなる。Actionsの画面から手動で実行すると、リリースは作らず添付ファイルの生成だけを確認できる。

## 歌詞

[LRCLIB](https://lrclib.net)の同期歌詞を表示し、行を押すとその位置へ移動する。見つからない場合はYouTube Musicの歌詞を表示する。歌詞パネルを開くと、曲名、アーティスト名、アルバム名、曲の長さをLRCLIBへ送る。

## スクロブル

設定の「ListenBrainz」にユーザートークンを入力すると、再生中の曲と、半分か4分以上聞いた曲を[ListenBrainz](https://listenbrainz.org)へ送信する。曲名、アーティスト名、アルバム名、曲の長さ、YouTube MusicのURLを送る。「スクロブル」をオフにすると、トークンとインスタンスを残したまま送信を止める。

「インスタンス」にAPIのURLを指定すると、互換サーバーを使える(MalojaとKoitoは`https://<ホスト>/apis/listenbrainz`)。トークンは`library.json`に平文で保存する。送信に失敗した曲は再送しない。

## 操作

下部のプレイヤーのジャケットを押すと再生中画面を開き、左にジャケットと曲の情報、右にキューか歌詞を表示する。この画面では下部のプレイヤーの代わりに、ジャケットの下で操作する。Escか左上の×で閉じる。

左の「設定」で、関連曲の自動追加、再生履歴、配色、歌詞の取得元、キャッシュなどを変更できる。

アーティストのページから再生すると、表示している人気曲だけでなく、そのアーティストの曲(最大約100曲)がキューに入る。

曲を右クリックすると、次に再生、キューやプレイリストへの追加、アルバムやアーティストへの移動などを選べる。

アーティストのページでお気に入りに追加すると、ライブラリに表示される。再生履歴には30秒以上(60秒未満の曲は半分以上)聞いた曲を記録し、ライブラリから1曲ずつ削除できる。

ライブラリの「インポート」にYouTubeかYouTube MusicのプレイリストのURLを入力すると、その曲(最大約5000曲)を入れたプレイリストを作成する。「動画を非表示」がオンの場合、動画は取り込まない。

設定の「動画を非表示」をオンにすると、検索結果、アーティストやプレイリストのページ、自動追加する曲などから動画を除き、ホームのチャートを隠す。お気に入り、再生履歴、自分のプレイリストの曲はそのまま表示する。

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
