#!/usr/bin/env bash
# Verificações da CI: formatação, lints, testes e checagem da tela.
# Roda na imagem ci/Containerfile (ver .github/workflows/ci.yml).
set -euo pipefail
cd "$(dirname "$0")/.."
(cd app && npm ci --no-audit --no-fund && npm run build && npm run check)
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
