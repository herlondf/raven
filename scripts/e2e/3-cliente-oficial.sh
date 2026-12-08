# Valida o MCP com um cliente independente: o MCP Inspector oficial (SDK TypeScript).
# Precisa de rede para o npx baixar o Inspector na primeira vez.
source scripts/e2e/lib.sh
wait_mcp
I=(npx -y @modelcontextprotocol/inspector@latest --cli "$MCP" --transport http --header "Authorization: Bearer $TOKEN")
rm -rf /tmp/e2e-insp && mkdir -p /tmp/e2e-insp

"${I[@]}" --method tools/list --strict > "$LAST" 2>/tmp/insp.err
check 'len(r["tools"]) == 35' "Inspector lista 35 ferramentas"
check 'True' "$(grep -qiE 'warning|error' /tmp/insp.err && echo "ERRO Inspector reclamou do schema: $(head -c 200 /tmp/insp.err)" || echo schemas sem aviso no modo strict)"

ins() { "${I[@]}" --method tools/call --tool-name "$@" > "$LAST" 2>/dev/null; python3 -c '
import json,sys; p=sys.argv[1]; r=json.load(open(p)); json.dump(r.get("structuredContent",{}),open(p,"w"))
print(("ERRO " if r.get("isError") else "ok   ")+"inspector: "+sys.argv[2])' "$LAST" "$1"; }

ins create_workspace --tool-arg path=/tmp/e2e-insp --tool-arg name=Inspector
ins create_request --tool-arg 'request={"name":"Saúde","url":"{{base_url}}/health","examples":[{"name":"ok","status":200,"body":"{\"ok\":true}"}],"scripts":{"post":"test(\"ok\", () => expect(res.json().ok).toBe(true));"}}'
ins start_mock --tool-arg port=7721
ins set_variable --tool-arg environment=local --tool-arg key=base_url --tool-arg value=http://127.0.0.1:7721
ins set_environment --tool-arg name=local
ins send_request --tool-arg path=saude.yaml
check 'r["response"]["status"] == 200 and r["passed"]' "envio pelo Inspector com teste passando"
ins run_collection
check 'r["report"]["passed"]' "runner pelo Inspector"
sleep 1; shot 30-cliente-oficial
