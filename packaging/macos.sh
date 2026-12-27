#!/usr/bin/env bash
# Builds MeeTube for macOS into target/dist: MeeTube.app with libmpv in it, in a disk image. Not signed by
# Apple: the first start has to be allowed in System Settings.
# For this Mac's kind, or the one named: arm64 or x86_64. Apple silicon needs Rosetta to try the Intel one.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(tr -d '\r' < Cargo.toml | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)
arch=${1:-$(uname -m)}
# libmpv and all it needs, as the IINA player ships them: Homebrew has none for Intel any more. IINA keeps only
# the newest, under the same address, so they come out of our own 0.1.6, which stays as it is. The sums are its
# disk images'.
case "$arch" in
    arm64) target=aarch64-apple-darwin sum=a40215aaaf9be1b8e6c0c073a71af4a6dd2d8a0823a9a0f3119fc924e0978fbc ;;
    x86_64) target=x86_64-apple-darwin sum=9369753075bb37486bb6bb053af1fadc1e4bc56bbcec0b39256db9c0085a4efb ;;
    *) echo "no such Mac: $arch" >&2; exit 1 ;;
esac
# What those libraries are made for.
export MACOSX_DEPLOYMENT_TARGET=12.0
name=MeeTube-$version-macos-$arch
dist=target/dist
app=$dist/image/MeeTube.app/Contents
rm -rf "$dist/image" "$dist/icon.iconset" "$dist/$name".*
mkdir -p "$app/MacOS" "$app/Frameworks" "$app/Resources"

# Not in dist: what is there goes onto the release.
libs=target/libs-$arch
mkdir -p "$libs"
curl -fsSL --retry 5 -o "$libs.dmg" "https://github.com/yashoncode/meetube-desktop/releases/download/v0.1.6/MeeTube-0.1.6-macos-$arch.dmg"
echo "$sum  $libs.dmg" | shasum -a 256 -c -
hdiutil attach -readonly -nobrowse -noautoopen -mountpoint "$libs" "$libs.dmg"
cp "$libs/MeeTube.app/Contents/Frameworks/"*.dylib "$app/Frameworks/"
hdiutil detach "$libs" || hdiutil detach -force "$libs"

rustup target add "$target"
cargo build --release --locked --target "$target"
cp "target/$target/release/meetube" "$app/MacOS/"
cp LICENSE THIRD_PARTY.md assets/fonts/OFL.txt "$app/Resources/"

icons=$dist/icon.iconset
mkdir "$icons"
for s in 16 32 128 256 512; do
    sips -z $s $s assets/icon.png --out "$icons/icon_${s}x$s.png" > /dev/null
    sips -z $((s * 2)) $((s * 2)) assets/icon.png --out "$icons/icon_${s}x$s@2x.png" > /dev/null
done
iconutil -c icns "$icons" -o "$app/Resources/icon.icns"

cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>MeeTube</string>
<key>CFBundleIdentifier</key><string>io.github.yashoncode.meetube</string>
<key>CFBundleExecutable</key><string>meetube</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST

# Apple silicon runs nothing without at least this.
codesign --force --deep --sign - "$dist/image/MeeTube.app"
codesign --verify --deep "$dist/image/MeeTube.app"
# The player has to load from inside the app.
cc -arch "$arch" -x c -o "$dist/load" - <<'C'
#include <dlfcn.h>
#include <stdio.h>
int main(int n, char **a) {
    if (n == 2 && dlopen(a[1], RTLD_NOW)) return 0;
    fprintf(stderr, "%s\n", dlerror());
    return 1;
}
C
"$dist/load" "$PWD/$app/Frameworks/libmpv.2.dylib"
ln -s /Applications "$dist/image/Applications"
# On GitHub's machines it is sometimes busy.
for i in 1 2 3 4 5; do
    hdiutil create -volname MeeTube -srcfolder "$dist/image" -ov -format UDZO "$dist/$name.dmg" && break
    [ "$i" = 5 ] && exit 1
    sleep 5
done
cd "$dist"
shasum -a 256 "$name.dmg" > "$name.dmg.sha256"
