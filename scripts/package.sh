#!/usr/bin/env bash
# Gera os instaladores em dist/: .deb, .rpm e AppImage (Linux), -setup.exe (Windows,
# por compilação cruzada com cargo-xwin) e a raven-cli dos dois, com SHA256SUMS.
# Roda na imagem ci/Containerfile:
#   podman build -t raven-ci ci/
#   podman run --rm -v "$PWD:$PWD" -w "$PWD" -v raven-ci-cache:/cache raven-ci scripts/package.sh
set -euo pipefail
cd "$(dirname "$0")/.."
v=$(scripts/version.sh)
target="${CARGO_TARGET_DIR:-target}"
win=x86_64-pc-windows-msvc
rm -rf dist && mkdir dist

(cd app && npm ci --no-audit --no-fund)
(cd app && npx tauri build --ci --bundles deb,rpm,appimage)
(cd app && npx tauri build --ci --runner cargo-xwin --target "$win" --bundles nsis)
cargo build --release --locked -p raven-cli
cargo xwin build --release --locked -p raven-cli --target "$win"

b="$target/release/bundle"
cp "$b/deb/Raven_${v}_amd64.deb" "$b/rpm/Raven-${v}-1.x86_64.rpm" "$b/appimage/Raven_${v}_amd64.AppImage" dist/
cp "$target/$win/release/bundle/nsis/Raven_${v}_x64-setup.exe" dist/
tar -C "$target/release" -czf "dist/raven-cli-${v}-linux-x86_64.tar.gz" raven-cli
(cd "$target/$win/release" && zip -q "$OLDPWD/dist/raven-cli-${v}-windows-x86_64.zip" raven-cli.exe)
(cd dist && sha256sum -- * > SHA256SUMS)
ls -la dist
