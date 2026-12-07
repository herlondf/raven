# Funções dos roteiros E2E. `shot` e `key` vêm do headless.sh.
MCP="http://127.0.0.1:${RAVEN_MCP_PORT:-7717}/mcp"
TOKEN="${RAVEN_MCP_TOKEN:-teste-e2e}"
LAST=/tmp/raven-e2e-last.json

rpc() {
    curl -s -X POST "$MCP" -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" -d "$1"
}

# tool <nome> <json-args>: chama a ferramenta, guarda o resultado em $LAST, falha se isError.
tool() {
    rpc "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"$1\",\"arguments\":$2}}" > "$LAST"
    python3 - "$1" "$LAST" <<'PY'
import json, sys
name, path = sys.argv[1], sys.argv[2]
r = json.load(open(path))["result"]
json.dump(r.get("structuredContent", {}), open(path, "w"))
print(("ERRO " if r["isError"] else "ok   ") + name)
PY
}

# check '<expressão python sobre r>' '<descrição>': confere o último resultado.
check() {
    python3 - "$1" "$2" "$LAST" <<'PY'
import json, sys
expr, desc, path = sys.argv[1], sys.argv[2], sys.argv[3]
r = json.load(open(path))
ok = False
try:
    ok = bool(eval(expr))
except Exception as e:
    desc += f" ({e})"
print(("ok   " if ok else "ERRO ") + "confere: " + desc)
PY
}

wait_mcp() {
    for _ in $(seq 1 50); do
        curl -s -o /dev/null "$MCP" && return 0
        sleep 0.3
    done
    echo "ERRO MCP não subiu"
}
