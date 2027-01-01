#!/usr/bin/env bash
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
[[ "$(uname -s)-$(uname -m)" == Linux-x86_64 ]]
cargo build --release --locked
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
name="browser-mcp-$version-linux-x86_64"
dir="artifacts/$name"
mkdir -p "$dir/skills/browser" "$dir/contracts" "$dir/extension/icons" "$dir/assets" "$dir/benches"
cp extension/{manifest.json,background.js,marker.js,popup.html,popup.js} "$dir/extension/"
cp extension/icons/{16,32,48,128}.png "$dir/extension/icons/"
install -m 755 target/release/browser-mcp "$dir/"
cp assets/tabcrab-demo.gif assets/tabcrab-tour.mp4 assets/architecture.svg assets/benchmark.svg assets/three-clients.svg assets/tabcrab.png "$dir/assets/"
cp benches/README.md "$dir/benches/"
cp README.md COMPATIBILITY.md LICENSE "$dir/"
cp contracts/browser.json contracts/SHA256SUMS "$dir/contracts/"
cp skills/browser/SKILL.md "$dir/skills/browser/"
python3 scripts/notices.py > "$dir/THIRD_PARTY_NOTICES.txt"
cd artifacts
tar -czf "$name.tar.gz" "$name/extension/manifest.json" "$name/extension/background.js" "$name/extension/marker.js" \
    "$name/extension/popup.html" "$name/extension/popup.js" \
    "$name/assets/tabcrab-demo.gif" "$name/assets/tabcrab-tour.mp4" \
    "$name/assets/tabcrab.png" "$name/extension/icons/"{16,32,48,128}.png \
    "$name/assets/architecture.svg" "$name/assets/three-clients.svg" "$name/assets/benchmark.svg" "$name/benches/README.md" \
    "$name/browser-mcp" "$name/LICENSE" "$name/README.md" "$name/COMPATIBILITY.md" \
    "$name/skills/browser/SKILL.md" "$name/THIRD_PARTY_NOTICES.txt" "$name/contracts/browser.json" "$name/contracts/SHA256SUMS"
sha256sum "$name.tar.gz" > "$name.tar.gz.sha256"
sha256sum -c "$name.tar.gz.sha256"
