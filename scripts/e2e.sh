#!/usr/bin/env bash
# Teste de ponta a ponta: o app de verdade num Wayland headless (sem tocar na
# tela do host), controlado pelo MCP e pelo teclado. Prints em target/shots/.
# Rodar da raiz do repositório, no container: dev rust scripts/e2e.sh
set -euo pipefail
cd "$(dirname "$0")/.."
(cd app && npx tauri build --debug --no-bundle > /dev/null 2>&1) || { echo "falha no build"; exit 2; }
export XDG_CONFIG_HOME XDG_DATA_HOME
XDG_CONFIG_HOME=$(mktemp -d)
XDG_DATA_HOME=$(mktemp -d)
export RAVEN_MCP=1 RAVEN_MCP_PORT=7717 RAVEN_MCP_TOKEN=teste-e2e RAVEN_BOOT_WAIT=3
rm -rf target/shots
log=$(mktemp)
for r in scripts/e2e/[0-9]*.sh; do
    [[ "$r" == *.antes.sh ]] && continue
    echo "== $r"
    # <roteiro>.antes.sh prepara o que o app precisa já na partida (ex.: IA falsa).
    pre="${r%.sh}.antes.sh"
    if [[ -f "$pre" ]]; then source "$pre"; fi
    scripts/headless.sh "$r" 2>&1 | grep -E '^(ok|ERRO)|não subiu|cage' | sed 's/^\([^oE]\)/ERRO \1/' | tee -a "$log" || true
done
total=$(grep -c '' "$log")
fails=$(grep -c '^ERRO' "$log" || true)
echo
echo "$((total - fails))/$total passos ok. Prints em target/shots/."
[[ "$fails" == 0 ]]
