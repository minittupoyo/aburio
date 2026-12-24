#!/bin/sh
# ビルド済みのバイナリから dist/ にpkgを作る
set -eu
cd "$(dirname "$0")/.."
version=$1
binary=target/aarch64-apple-darwin/release/aburio
id=io.github.minittupoyo.aburio
work=target/pkg
app=$work/root/aburio.app

rm -rf "$work"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses" dist
cp "$binary" "$app/Contents/MacOS/"
cp assets/app/aburio.icns "$app/Contents/Resources/"
cp LICENSE THIRD_PARTY.md assets/LICENSE-material-symbols assets/fonts/LICENSE-* \
    "$app/Contents/Resources/licenses/"
sed "s/@VERSION@/$version/g" packaging/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"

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
    <volume-check><allowed-os-versions><os-version min="11.0"/></allowed-os-versions></volume-check>
    <choices-outline><line choice="default"/></choices-outline>
    <choice id="default" title="aburio"><pkg-ref id="$id"/></choice>
    <pkg-ref id="$id" version="$version">aburio.pkg</pkg-ref>
</installer-gui-script>
EOF
productbuild --distribution "$work/distribution.xml" --package-path "$work" \
    "dist/aburio-$version-macos-aarch64.pkg"
