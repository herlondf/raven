# A IA controla o app pelo MCP; a tela acompanha. Prints em target/shots/.
source scripts/e2e/lib.sh
wait_mcp
shot 01-boas-vindas

rpc '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"e2e","version":"1"}}}' > "$LAST"
check 'r["result"]["protocolVersion"] == "2025-06-18"' "handshake MCP"
rpc '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' > "$LAST"
check 'len(r["result"]["tools"]) >= 47' "lista de ferramentas"

rm -rf /tmp/e2e-demo && mkdir -p /tmp/e2e-demo
tool create_workspace '{"path":"/tmp/e2e-demo","name":"Loja Demo"}'
tool create_folder '{"name":"Usuários"}'
tool create_request '{"folder":"usuarios","request":{"name":"Buscar usuário","method":"GET","url":"{{base_url}}/users/:id"}}'
check 'r["path"] == "usuarios/buscar-usuario.yaml"' "caminho da requisição"
tool save_example '{"path":"usuarios/buscar-usuario.yaml","name":"ok","status":200,"headers":{"Content-Type":"application/json"},"body":"{\"id\": 7, \"name\": \"Ana\", \"plano\": \"pro\"}"}'
tool create_request '{"folder":"usuarios","request":{"name":"Criar usuário","method":"POST","url":"{{base_url}}/users","body":{"json":"{\n  \"name\": \"Bia\"\n}"}}}'
tool save_example '{"path":"usuarios/criar-usuario.yaml","name":"criado","status":201,"body":"{\"id\": 8, \"name\": \"Bia\", \"token\": \"tok-123\"}"}'
tool start_mock '{"port":7719}'
check 'r["mock"]["running"] and len(r["mock"]["routes"]) == 2' "mock com 2 rotas"
tool save_example '{"path":"usuarios/criar-usuario.yaml","name":"vip","status":202,"when":{"body":"\"vip\": true"},"delay_ms":150,"body":"{\"id\": \"{{$uuid}}\", \"name\": \"{{request.body.name}}\", \"vip\": true}"}'
VIP=$(curl -s -w ' %{http_code}' -X POST http://127.0.0.1:7719/users -H 'Content-Type: application/json' -d '{"name": "Zé", "vip": true}')
NORMAL=$(curl -s -w ' %{http_code}' -X POST http://127.0.0.1:7719/users -H 'Content-Type: application/json' -d '{"name": "Bia"}')
VIP="$VIP" NORMAL="$NORMAL" python3 -c 'import os,sys,json; json.dump({"vip": os.environ["VIP"], "normal": os.environ["NORMAL"]}, open(sys.argv[1], "w"))' "$LAST"
check 'r["vip"].endswith(" 202") and json.loads(r["vip"][:-4])["name"] == "Zé" and len(json.loads(r["vip"][:-4])["id"]) == 36 and r["normal"].endswith(" 201")' "mock escolhe pela regra do corpo e preenche o template"
tool set_variable '{"environment":"dev","key":"base_url","value":"http://127.0.0.1:7719"}'
tool set_variable '{"environment":"dev","key":"api_key","value":"chave-secreta","secret":true}'
tool set_environment '{"name":"dev"}'
tool edit_request '{"path":"usuarios/buscar-usuario.yaml","changes":{"url":"{{base_url}}/users/7","headers":{"X-Api-Key":"{{api_key}}"},"scripts":{"post":"test(\"status 200\", () => expect(res.status).toBe(200));\ntest(\"é a Ana\", () => expect(res.json().name).toBe(\"Ana\"));\nconsole.log(\"plano:\", res.json().plano);"}}}'
tool edit_request '{"path":"usuarios/criar-usuario.yaml","changes":{"scripts":{"post":"expect(res.status).toBe(201);\nenv.set(\"token\", res.json().token);"}}}'
sleep 1; shot 02-ia-criou-e-abriu

tool send_request '{"path":"usuarios/buscar-usuario.yaml"}'
check 'r["response"]["status"] == 200 and r["passed"] and len(r["tests"]) == 2' "GET 200 com 2 testes"
check 'r["logs"] == ["plano: pro"]' "console.log do script"
check 'r["sent"]["url"] == "http://127.0.0.1:7719/users/7"' "variável trocada na URL"
sleep 1.2; shot 03-ia-enviou

tool send_request '{"path":"usuarios/criar-usuario.yaml"}'
check 'r["response"]["status"] == 201' "POST 201"
sleep 1; shot 04-ia-enviou-post

tool get_environment '{"name":"dev"}'
check '[v for v in r["environment"]["variables"] if v["key"] == "token"][0]["secret"]' "token do script foi para o arquivo secreto"
check 'all(v["value"] == "••••••" for v in r["environment"]["variables"] if v["secret"])' "segredos mascarados para a IA"
check 'True' "$(test -f /tmp/e2e-demo/environments/dev.secret.yaml && grep -q tok-123 /tmp/e2e-demo/environments/dev.secret.yaml && echo arquivo secreto tem o token || echo ERRO arquivo secreto)"

tool run_collection '{"target":"usuarios"}'
check 'r["report"]["passed"] and r["report"]["tests"] == 3' "runner passou com 3 testes"
sleep 1; shot 05-runner

tool run_collection '{"target":"usuarios","data":[{"x":"1"},{"x":"2"}],"delay_ms":10,"report_file":"/tmp/raven-e2e-junit.xml"}'
check 'r["report"]["iterations"] == 2 and r["report"]["requests"] == 2 * len({i["path"] for i in r["report"]["items"]})' "runner com dados: uma volta por linha"
check 'open("/tmp/raven-e2e-junit.xml").read().count("<testsuite ") == r["report"]["requests"]' "relatório JUnit gravado"

tool send_request '{"request":{"method":"GET","url":"{{base_url}}/users/:id","path_params":{"id":"9"}}}'
check 'r["sent"]["url"].endswith("/users/9")' "parâmetro :id do caminho trocado"

node scripts/e2e/gql-server.mjs 7721 & GQL_PID=$!
trap 'kill $GQL_PID 2>/dev/null' EXIT
sleep 0.5
tool graphql_schema '{"url":"http://127.0.0.1:7721/graphql"}'
check '"type Usuario {" in r["sdl"] and "usuario(id: ID!): Usuario" in r["sdl"]' "schema GraphQL por introspecção (SDL)"
tool send_request '{"request":{"method":"POST","url":"http://127.0.0.1:7721/graphql","body":{"graphql":{"query":"query($id: ID!) { usuario(id: $id) { nome } }","variables":"{\"id\": \"2\"}"}}}}'
check 'json.loads(r["response"]["body"])["data"]["usuario"]["nome"] == "Bia"' "consulta GraphQL com variáveis"

node scripts/e2e/stream-server.mjs 7722 & STREAM_PID=$!
trap 'kill $GQL_PID $STREAM_PID 2>/dev/null' EXIT
sleep 0.5
tool stream_open '{"request":{"method":"WS","url":"ws://127.0.0.1:7722/chat"}}'
check 'r["stream"]["kind"] == "ws"' "WebSocket aberto"
WS_ID=$(python3 -c "import json;print(json.load(open('$LAST'))['stream']['id'])")
tool stream_messages "{\"id\":\"$WS_ID\",\"after\":2,\"wait_ms\":3000}"
check 'any(m["dir"] == "in" and "boas-vindas" in m["data"] for m in r["messages"])' "WebSocket recebe"
tool stream_send "{\"id\":\"$WS_ID\",\"text\":\"oi\"}"
tool stream_messages "{\"id\":\"$WS_ID\",\"after\":4,\"wait_ms\":3000}"
check 'any("OI" in m["data"] for m in r["messages"])' "WebSocket manda e recebe a resposta"
tool stream_close "{\"id\":\"$WS_ID\"}"
check 'r["closed"]' "WebSocket fechado"
tool stream_open '{"request":{"method":"SSE","url":"http://127.0.0.1:7722/sse"}}'
SSE_ID=$(python3 -c "import json;print(json.load(open('$LAST'))['stream']['id'])")
sleep 1.2
tool stream_messages "{\"id\":\"$SSE_ID\"}"
check 'any(m.get("event") == "preco" for m in r["messages"])' "SSE recebe eventos nomeados"
tool stream_close "{\"id\":\"$SSE_ID\"}"

tool git '{"action":"status"}'
check '"repo" in r and "files" in r' "status do git do workspace"

tool history '{"limit":2}'
IDS=$(python3 -c "import json;h=json.load(open('$LAST'))['history'];print(h[1]['id'], h[0]['id'])")
set -- $IDS
tool compare_responses "{\"history_ids\":[$1,$2]}"
check '"diff" in r and r["a"]["label"].startswith("#")' "compara duas respostas do histórico"

tool import_file "{\"file\":\"$PWD/scripts/e2e/fixtures/loja.openapi.yaml\"}"
check 'r["report"]["kind"] == "openapi" and r["report"]["requests"] == 4 and r["report"]["folders"] == 2' "OpenAPI importado (4 operações em 2 pastas)"
tool docs "{\"target\":\"$(python3 -c "import json;print(json.load(open('$LAST'))['report']['target'])")\"}"
check '"Devolve um produto" in r["markdown"] and "Bearer token" in r["markdown"]' "documentação gerada da collection importada"
tool import_file "{\"file\":\"$PWD/scripts/e2e/fixtures/bruno-loja\"}"
check 'r["report"]["kind"] == "bruno" and r["report"]["requests"] == 1' "collection do Bruno importada"
tool export_openapi '{"target":"loja-api"}'
check '"/produtos/{id}:" in r["openapi"] and "bearer" in r["openapi"]' "exporta OpenAPI da pasta"

tool send_request '{"request":{"method":"GET","url":"{{base_url}}/nao-existe"}}'
check 'r["response"]["status"] == 404' "avulsa 404 no mock"
sleep 1; shot 06-avulsa-404

tool start_webhook '{"port":7720}'
curl -s -X POST http://127.0.0.1:7720/github/push -H 'X-GitHub-Event: push' -H 'Content-Type: application/json' -d '{"ref":"refs/heads/main","commits":2}' >/dev/null
tool list_webhook_events '{}'
check 'r["events"][0]["path"] == "/github/push"' "webhook recebeu"
key -M ctrl -k 5 -m ctrl; sleep 1; shot 07-webhook
key -M ctrl -k 4 -m ctrl; sleep 1; shot 08-mock

tool save_monitor '{"name":"usuarios-5s","target":"usuarios","interval_secs":5}'
tool run_monitor '{"name":"usuarios-5s"}'
check 'r["result"]["passed"]' "monitor passou"
key -M ctrl -k 6 -m ctrl; sleep 1; shot 09-monitors
key -M ctrl -k 2 -m ctrl; sleep 1; shot 10-ambientes

tool set_recording_mode '{"enabled":true}'
key -M ctrl -k 1 -m ctrl; sleep 1; shot 11-gravacao
tool set_recording_mode '{"enabled":false}'
key -M ctrl -k 7 -m ctrl; sleep 1; shot 12-historico
tool history '{"limit":50}'
check 'len(r["history"]) >= 6' "histórico gravou os envios"
key -M ctrl -k 8 -m ctrl; sleep 1; shot 13-ajustes

# Auth herdada da pasta, curl e geração de código.
tool set_folder_auth '{"folder":"usuarios","auth":{"type":"bearer","token":"{{token_e2e}}"}}'
tool set_variable '{"environment":"dev","key":"token_e2e","value":"tk-e2e","secret":true}'
tool import_curl '{"curl":"curl -X PUT \"{{base_url}}/users/9\" -H \"X-Origem: curl\" --data-raw \"{\\\"nome\\\":\\\"Bia\\\"}\"","folder":"usuarios","name":"Atualizar pelo curl"}'
check 'r["request"]["method"] == "PUT" and "nome" in r["request"]["body"]["json"]' "curl virou requisição"
tool send_request '{"path":"usuarios/atualizar-pelo-curl.yaml"}'
check 'r["response"] is not None and r["sent"]["method"] == "PUT"' "requisição do curl enviada"
tool generate_code '{"path":"usuarios/atualizar-pelo-curl.yaml","lang":"python"}'
check '"requests.put(" in r["code"] and "Bearer tk-e2e" in r["code"] and "{{" not in r["code"]' "código Python com auth da pasta e variáveis trocadas"
