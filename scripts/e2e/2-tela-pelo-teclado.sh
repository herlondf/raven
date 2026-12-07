# Uso pela tela, só com teclado: nova aba, digita, envia, salva.
source scripts/e2e/lib.sh
wait_mcp
rm -rf /tmp/e2e-tela && mkdir -p /tmp/e2e-tela
tool create_workspace '{"path":"/tmp/e2e-tela","name":"Tela"}'
tool import_postman '{"file":"/work/crates/raven-core/tests/fixtures/postman_collection.json"}'
check 'r["report"]["requests"] == 5 and len(r["report"]["warnings"]) == 2' "Postman importado com 2 avisos"
tool create_request '{"folder":"","request":{"name":"Usuário","url":"{{base_url}}/users/:id","examples":[{"name":"ok","status":200,"body":"{\"id\":7,\"name\":\"Ana\"}"}]}}'
tool start_mock '{"port":7719}'
tool set_variable '{"environment":"dev","key":"base_url","value":"http://127.0.0.1:7719"}'
tool set_environment '{"name":"dev"}'
sleep 1; shot 20-postman-importado

key -M ctrl -k t -m ctrl; sleep 0.6
wtype '{{base_url}}/users/7'; sleep 0.4
key -M ctrl -k Return -m ctrl; sleep 1.2
shot 21-tela-enviou
key -M ctrl -k s -m ctrl; sleep 0.6
shot 22-dialogo-salvar
wtype 'loja-api'; key -k Return; sleep 1
shot 23-tela-salvou
check 'True' "$(grep -q "users/7" /tmp/e2e-tela/collections/loja-api/nova-requisicao.yaml 2>/dev/null && echo requisição salva pela tela || echo ERRO requisição não foi salva)"
tool history '{"limit":5}'
check 'r["history"][0]["status"] == 200 and r["history"][0]["url"].endswith("/users/7")' "envio pela tela chegou ao mock"
