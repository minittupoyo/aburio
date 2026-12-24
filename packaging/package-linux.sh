#!/bin/sh
# ビルド済みのバイナリから dist/ にdebとrpmを作る
set -eu
cd "$(dirname "$0")/.."
mkdir -p dist
cargo deb --locked --no-build --output dist/
cargo generate-rpm --output dist/
