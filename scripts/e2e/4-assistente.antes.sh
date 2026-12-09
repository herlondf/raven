# Liga a IA apontando para um provedor falso (compatível com OpenAI) antes de o app subir.
mkdir -p "$XDG_CONFIG_HOME/com.herlondf.raven"
python3 - "$XDG_CONFIG_HOME/com.herlondf.raven/settings.json" <<'PY'
import json, os, sys
p = sys.argv[1]
s = json.load(open(p)) if os.path.exists(p) else {}
s["ai"] = {"enabled": True, "provider": "local", "local_kind": "openai",
           "local_url": "http://127.0.0.1:7799/v1", "local_model": "modelo-falso"}
json.dump(s, open(p, "w"))
PY
python3 scripts/e2e/fake-ai.py 7799 &
FAKE_AI=$!
trap 'kill $FAKE_AI 2>/dev/null || true' EXIT
