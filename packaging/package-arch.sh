#!/bin/sh
# tar.gzのあるディレクトリに、Arch Linuxのパッケージとリポジトリのデータベースを作る
# 使い方: package-arch.sh <バージョン> <ディレクトリ> [PKGBUILD]
set -eu
version=$1
assets=$(cd "$2" && pwd)
pkgbuild=$(realpath "${3:-$(dirname "$0")/aur/PKGBUILD}")

# makepkgはrootで実行できない
if [ "$(id -u)" = 0 ]; then
    useradd -m build
    work=$(runuser -u build -- mktemp -d)
    run() { runuser -u build -- "$@"; }
else
    work=$(mktemp -d)
    run() { "$@"; }
fi
trap 'rm -rf "$work"' EXIT

sed "s/^pkgver=.*/pkgver=$version/" "$pkgbuild" > "$work/PKGBUILD"
cp "$assets"/aburio-"$version"-linux-*.tar.gz "$work/"
chmod a+r "$work"/*
cd "$work"
for arch in x86_64 aarch64; do
    sed "s/^CARCH=.*/CARCH=$arch/" /etc/makepkg.conf > "$arch.conf"
    # ビルドはせず配置だけなので、別のアーキテクチャ向けも作れる
    run env PKGDEST="$work" SRCDEST="$work" BUILDDIR="$work/build-$arch" \
        makepkg --config "$work/$arch.conf" --nodeps --skipchecksums
done
run repo-add aburio.db.tar.gz ./*-x86_64.pkg.tar.zst
cp ./*.pkg.tar.zst "$assets/"
cp -L aburio.db "$assets/"
