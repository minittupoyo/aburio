# 第三者の著作物

## リポジトリに含むもの

| 対象 | 著作権者 | ライセンス |
| --- | --- | --- |
| `assets/icons/`([Material Symbols](https://github.com/google/material-design-icons)) | Google LLC | [Apache-2.0](assets/LICENSE-material-symbols) |
| `assets/fonts/GoogleSansFlex-*`([Google Sans Flex](https://github.com/googlefonts/googlesans-flex)。可変フォントからRegular、Medium、Boldを切り出したもの) | The Google Sans Flex Authors | [OFL-1.1](assets/fonts/LICENSE-GoogleSansFlex) |
| `assets/fonts/NotoSansJP-*`([Noto Sans JP](https://github.com/notofonts/noto-cjk)) | Adobe | [OFL-1.1](assets/fonts/LICENSE-NotoSansJP) |
| `vendor/rustypipe/`([rustypipe](https://codeberg.org/ThetaDev/rustypipe) 0.11.4を改変。曲が再生不可かを取得できるようにした) | ThetaDev | [GPL-3.0](vendor/rustypipe/LICENSE) |
| `src/input.rs`([GPUI](https://github.com/zed-industries/zed)のinput exampleを改変) | Zed Industries, Inc. | [Apache-2.0](assets/LICENSE-material-symbols)(本文は共通) |

"Google Sans Flex"はGoogle LLCの商標。

## ビルド時に取得するもの

依存するcrateは`Cargo.lock`、Go版(`go/`)のモジュールは`go/go.mod`を参照。[rustypipe](https://codeberg.org/ThetaDev/rustypipe)がGPL-3.0のため、本アプリもGPL-3.0で配布する。

## 実行時に取得するもの

[yt-dlp](https://github.com/yt-dlp/yt-dlp)と[Deno](https://github.com/denoland/deno)は公式のリリースから取得する。本アプリには同梱していない。
