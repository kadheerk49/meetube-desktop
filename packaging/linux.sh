#!/usr/bin/env bash
# Builds MeeTube for Linux into target/dist: the program, its sign-in window and its licences. libmpv and
# WebKitGTK are the system's.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(tr -d '\r' < Cargo.toml | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)
name=MeeTube-$version-linux-$(uname -m)
dist=target/dist
rm -rf "$dist"
mkdir -p "$dist/$name"
cargo build --release --locked --workspace
cp target/release/meetube target/release/meetube-signin LICENSE README.md THIRD_PARTY.md assets/icon.png "$dist/$name"
cp assets/fonts/OFL.txt "$dist/$name/SchibstedGrotesk-OFL.txt"
cd "$dist"
tar czf "$name.tar.gz" "$name"
sha256sum "$name.tar.gz" > "$name.tar.gz.sha256"
