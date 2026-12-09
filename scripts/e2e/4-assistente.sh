# Assistente de IA (provedor falso): lê o workspace, pede OK, cria a requisição e desfaz.
source scripts/e2e/lib.sh
wait_mcp
rm -rf /tmp/vis && mkdir -p /tmp/vis
tool create_workspace '{"path":"/tmp/vis","name":"Loja Demo"}' >/dev/null
tool import_file "{\"file\":\"$PWD/scripts/e2e/fixtures/loja.openapi.yaml\"}" >/dev/null
tool open_request '{"path":"loja-api/produtos/buscar-produto.yaml"}' >/dev/null
sleep 0.8
key -M ctrl -M shift -k i -m shift -m ctrl; sleep 0.8
shot ia3-assistente-vazio
wtype "Crie a requisicao para remover um produto, com teste"; key -k Return; sleep 2.5
shot ia4-cartao
key -M shift -k Tab -m shift; key -M shift -k Tab -m shift; key -M shift -k Tab -m shift; key -k Return; sleep 2.5
shot ia5-feito
tool list_collections "{}" >/dev/null
check '"remover-produto" in json.dumps(r)' "assistente criou a requisição"
key -M ctrl -k k -m ctrl; sleep 0.4; wtype "Desfazer a ultima"; sleep 0.3; key -k Return; sleep 1.5
shot ia6-desfeito
tool list_collections "{}" >/dev/null
check '"remover-produto" not in json.dumps(r)' "desfazer apagou a requisição criada"
