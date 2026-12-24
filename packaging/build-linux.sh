#!/bin/sh
# dist/ にバイナリ、deb、rpmを作る(要Docker)
set -eu
cd "$(dirname "$0")/.."
docker build -f packaging/linux.Dockerfile --output dist .
