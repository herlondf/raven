#!/usr/bin/env bash
# Versão do app (fonte: app/src-tauri/tauri.conf.json).
cd "$(dirname "$0")/.."
sed -n 's/^  "version": "\(.*\)",$/\1/p' app/src-tauri/tauri.conf.json
