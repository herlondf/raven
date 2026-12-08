#!/usr/bin/env bash
# Troca a versão em todo lugar. O próximo push no main vira release vX.Y.Z.
# Uso (da raiz, no container): dev rust scripts/bump-version.sh 0.2.0
set -euo pipefail
cd "$(dirname "$0")/.."
new="${1:?uso: scripts/bump-version.sh X.Y.Z}"
[[ "$new" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "versão inválida: $new"; exit 1; }
old=$(scripts/version.sh)
sed -i "s/^  \"version\": \"$old\",$/  \"version\": \"$new\",/" app/src-tauri/tauri.conf.json
sed -i "0,/^version = \"$old\"$/s//version = \"$new\"/" app/src-tauri/Cargo.toml crates/*/Cargo.toml
(cd app && npm version --no-git-tag-version --allow-same-version "$new" >/dev/null)
cargo update --workspace --offline -q
echo "$old -> $new"
git status --short
