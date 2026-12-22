#!/bin/sh
# dist/aburio を作る(要Docker)
set -eu
cd "$(dirname "$0")/.."
docker build -f packaging/linux.Dockerfile --output dist .
