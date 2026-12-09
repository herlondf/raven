#!/usr/bin/env bash
# Gera em dist/ os instaladores do Linux (.deb, .rpm e AppImage) e a raven-cli dos dois
# sistemas, e em dist-windows/ o raven.exe e a raven-cli.exe (compilação cruzada com
# cargo-xwin) de onde a CI monta o instalador do Windows com o Inno Setup, num runner
# Windows (packaging/windows/raven.iss). O SHA256SUMS sai no fim, na CI, com tudo junto.
# Roda na imagem ci/Containerfile:
#   podman build -t raven-ci ci/
#   podman run --rm -v "$PWD:$PWD" -w "$PWD" -v raven-ci-cache:/cache raven-ci scripts/package.sh
set -euo pipefail
cd "$(dirname "$0")/.."
v=$(scripts/version.sh)
target="${CARGO_TARGET_DIR:-target}"
win=x86_64-pc-windows-msvc
rm -rf dist dist-windows && mkdir dist dist-windows

(cd app && npm ci --no-audit --no-fund)
(cd app && npx tauri build --ci --bundles deb,rpm,appimage)
(cd app && npx tauri build --ci --runner cargo-xwin --target "$win" --no-bundle)
cargo build --release --locked -p raven-cli
cargo xwin build --release --locked -p raven-cli --target "$win"

b="$target/release/bundle"
cp "$b/deb/Raven_${v}_amd64.deb" "$b/rpm/Raven-${v}-1.x86_64.rpm" "$b/appimage/Raven_${v}_amd64.AppImage" dist/
cp "$target/$win/release/raven.exe" "$target/$win/release/raven-cli.exe" dist-windows/
tar -C "$target/release" -czf "dist/raven-cli-${v}-linux-x86_64.tar.gz" raven-cli
(cd "$target/$win/release" && zip -q "$OLDPWD/dist/raven-cli-${v}-windows-x86_64.zip" raven-cli.exe)
ls -la dist dist-windows
