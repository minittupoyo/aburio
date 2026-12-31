#!/bin/sh
# mygo buildの.appから dist/ にpkgを作る
set -eu
cd "$(dirname "$0")/../.."
version=$(plutil -extract version raw go/mygo.json)
id=io.github.minittupoyo.aburio
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/root" dist
cp -R go/build/darwin-arm64/aburio.app "$work/root/"
codesign --verify --strict "$work/root/aburio.app"

# 別の場所にある同じアプリを上書きせず、常に/Applicationsへ入れる
pkgbuild --analyze --root "$work/root" "$work/component.plist"
plutil -replace 0.BundleIsRelocatable -bool NO "$work/component.plist"
pkgbuild --root "$work/root" --component-plist "$work/component.plist" \
    --identifier "$id" --version "$version" --install-location /Applications \
    "$work/aburio.pkg"

cat > "$work/distribution.xml" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
    <title>aburio</title>
    <options customize="never" require-scripts="false" hostArchitectures="arm64"/>
    <volume-check><allowed-os-versions><os-version min="13.0"/></allowed-os-versions></volume-check>
    <choices-outline><line choice="default"/></choices-outline>
    <choice id="default" title="aburio"><pkg-ref id="$id"/></choice>
    <pkg-ref id="$id" version="$version">aburio.pkg</pkg-ref>
</installer-gui-script>
EOF
productbuild --distribution "$work/distribution.xml" --package-path "$work" \
    "dist/aburio-$version-macos-aarch64.pkg"
