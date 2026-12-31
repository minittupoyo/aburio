#!/bin/sh
# mygo buildの結果から、macOS以外の配布ファイルを dist/ に作る(要makensis、python3)
# ファイル名は配布済みのアプリが更新に使うので変えない
set -eu
cd "$(dirname "$0")/../.."
version=$(python3 -c 'import json; print(json.load(open("go/mygo.json"))["version"])')
build=${BUILD:-go/build}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p dist

# 実行ファイルとライセンスを、展開後のフォルダの形に並べる
stage() {
    mkdir -p "$work/$1/assets/fonts"
    cp LICENSE THIRD_PARTY.md "$work/$1/"
    cp assets/LICENSE-material-symbols "$work/$1/assets/"
    cp assets/fonts/LICENSE-* "$work/$1/assets/fonts/"
}

for target in amd64:x86_64 arm64:aarch64; do
    dir=$build/linux-${target%:*}
    name=aburio-$version-linux-${target#*:}
    cp "$dir"/*.deb "$dir"/*.rpm dist/
    stage "$name"
    mkdir -p "$work/$name/packaging" "$work/$name/assets/app"
    install -m755 "$dir/aburio" "$work/$name/aburio"
    cp packaging/aburio.desktop "$work/$name/packaging/"
    cp assets/app/aburio.svg "$work/$name/assets/app/"
    tar -C "$work" --owner=0 --group=0 -czf "dist/$name.tar.gz" "$name"
done

name=aburio-$version-windows-x86_64
stage "$name"
cp "$build/windows-amd64/aburio.exe" "$work/$name/"
(cd "$work" && python3 -m zipfile -c "$name.zip" "$name/")
mv "$work/$name.zip" dist/
makensis -V2 -WX "-DVERSION=$version" "-DEXE=$(realpath "$build/windows-amd64/aburio.exe")" packaging/windows.nsi
