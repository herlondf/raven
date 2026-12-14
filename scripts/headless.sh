#!/usr/bin/env bash
# Roda o Raven num Wayland headless (cage) e executa um roteiro de wtype/grim.
# Não usa a tela do host. Rodar no container: dev rust scripts/headless.sh <roteiro.sh> [binário]
# O roteiro roda com WAYLAND_DISPLAY do cage; use `shot nome` para salvar target/shots/nome.png.
set -euo pipefail
script="${1:?uso: headless.sh <roteiro.sh> [binário]}"
bin="${2:-target/debug/raven}"

export XDG_RUNTIME_DIR=/tmp/raven-headless
rm -rf "$XDG_RUNTIME_DIR"; mkdir -p -m 700 "$XDG_RUNTIME_DIR"
unset WAYLAND_DISPLAY DISPLAY
export GDK_BACKEND=wayland WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
export WEBKIT_DISABLE_DMABUF_RENDERER=1 LIBGL_ALWAYS_SOFTWARE=1
# Idioma do "sistema" que o app vê (RAVEN_E2E_LANG=en para a tela em inglês).
if [ "${RAVEN_E2E_LANG:-pt}" = en ]; then export LANG=en_US.UTF-8 LANGUAGE=en_US RAVEN_LANG=en; else export LANG=pt_BR.UTF-8 LANGUAGE=pt_BR RAVEN_LANG=pt; fi
export RAVEN_NO_SETUP="${RAVEN_NO_SETUP:-1}"
# Os roteiros começam na tela inicial, sem o workspace padrão.
export RAVEN_NO_DEFAULT_WORKSPACE="${RAVEN_NO_DEFAULT_WORKSPACE:-1}"
mkdir -p target/shots

cage -s -- "$bin" > target/shots/app.log 2>&1 &
cage_pid=$!
# Ao sair, fecha o compositor (e o app junto) e espera, para a próxima execução
# achar as portas livres.
trap 'kill $cage_pid 2>/dev/null || true; wait $cage_pid 2>/dev/null || true; pkill -f "^$bin" 2>/dev/null || true; sleep 0.5' EXIT
for _ in $(seq 1 50); do
    sock=$(ls "$XDG_RUNTIME_DIR" 2>/dev/null | grep -E '^wayland-[0-9]+$' | head -1 || true)
    [[ -n "$sock" ]] && break
    sleep 0.2
done
export WAYLAND_DISPLAY="${sock:?cage não subiu}"

shot() { grim "target/shots/$1.png"; }
key() { wtype "$@"; sleep 0.3; }
export -f shot key
sleep "${RAVEN_BOOT_WAIT:-4}"
# O primeiro evento do teclado virtual só dá foco à janela: aquece com um Shift.
wtype -k Shift_L; sleep 0.3
bash "$script"
