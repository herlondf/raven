<img src="assets/raven.svg" alt="" width="96" />

# Raven

Cliente de API para desktop. Faz o que o Postman faz, sem propaganda, sem conta obrigatória e sem nuvem própria.
Collections são arquivos YAML: dá para versionar no git e revisar em PR.

Proposta completa: [PROPOSTA.md](./PROPOSTA.md).

## O que tem

- **Requisições**: métodos HTTP, headers, corpo JSON, texto, form e multipart (com arquivo), resposta com
  status, tempo, tamanho, corpo formatado e headers. Abas, atalhos e histórico em SQLite.
- **Collections e workspaces**: cada workspace é uma pasta; cada requisição, um arquivo. Pastas passam
  variáveis, headers e scripts para o que está dentro (`_folder.yaml`).
- **Ambientes**: `{{variavel}}` em URL, headers e corpo. Troca com um clique. Segredos ficam em
  `environments/<nome>.secret.yaml`, que o git ignora.
- **Pré e pós-scripts** em JavaScript (QuickJS embutido): `req`, `res`, `env`, `vars`, `expect`, `test`,
  `console`, e compatibilidade com o Postman (ver abaixo). Sem disco; rede só por `pm.sendRequest`;
  limite de 5 s (sem contar a espera da rede) e 64 MB.
- **Testes e runner**: roda uma pasta inteira em ordem e mostra o relatório. Aceita dados (CSV ou
  JSON: cada linha vira uma volta), atraso entre requisições e parar na primeira falha. Exporta
  relatório HTML e JUnit. Também na linha de comando.
- **GraphQL**: editor de query e variáveis com realce, autocompletar e validação pelo schema
  (buscado por introspecção, com os headers e a auth da requisição).
- **WebSocket e SSE**: conectar com os headers, a auth e as variáveis da requisição; mandar
  mensagens (WebSocket) e ver tudo numa linha do tempo com filtro.
- **Documentação**: aba Docs em Markdown em cada requisição e pasta (vem do Postman, OpenAPI,
  Insomnia e Bruno ao importar) e uma página gerada da collection, com índice, auth, parâmetros,
  corpo e respostas de exemplo. Exporta HTML (página pronta, claro e escuro) ou Markdown;
  headers com segredo não aparecem.
- **Git na árvore**: bolinha nas requisições e pastas mudadas desde o último commit, branch no
  rodapé e um painel com o diff do YAML e commit local (push fica com você).
- **Comparar respostas**: duas do histórico, ou a mesma requisição em dois ambientes. Mostra
  status, tempo, headers diferentes e o diff do corpo (JSON sem contar a ordem das chaves).
- **Assistente de IA** no painel lateral (`Ctrl+Shift+I`): Anthropic, OpenAI, Gemini, modelo local
  (Ollama, LM Studio) ou uma CLI (Claude Code, Codex, Gemini CLI). Lê o workspace sozinho e, para mudar
  algo, mostra um cartão "Fazer isto?" e espera o seu OK; cada mudança pode ser desfeita. Desligado até
  você ligar, e os segredos (variáveis secretas, Authorization, tokens) saem mascarados.
- **Conta Google, opcional**: os ajustes (aparência, idioma, IA, lista de workspaces) e os segredos dos
  ambientes, cifrados com uma senha sua, vão para uma pasta oculta do seu Drive e voltam em outro
  computador. Sem servidor do Raven; collections continuam no git. Ver [docs/google-sync.md](docs/google-sync.md).
- **Assistente de primeira execução**: idioma e tema, conta, IA, MCP e workspace, todos com "pular"; reabre
  pela paleta ("Configurar o Raven").
- **Sugestões** no painel do assistente: requisições sem testes, variáveis usadas e não definidas, monitor
  falhando e pastas sem documentação, com "agora não" e "não perguntar de novo".
- **Português e inglês**: segue o idioma do sistema ou o escolhido em Ajustes, e troca na hora.
- **Importar e exportar**: Postman, OpenAPI 3 e Swagger 2 (com corpo e respostas de exemplo tirados
  do schema), Insomnia (v4 e v5), collections do Bruno e HAR do navegador. Exporta OpenAPI 3.
- **Autenticação**: Bearer, Basic, API key e OAuth 2 (client credentials, password e authorization
  code com PKCE: abre o login no navegador, recebe o código em `127.0.0.1` e renova com o refresh
  token). A auth da pasta vale para as requisições dentro dela.
- **Rede e cookies**: proxy, CA própria, certificado de cliente (mTLS) por host, timeout e TLS por
  workspace; timeout, redirecionamento e TLS por requisição. Os cookies que os servidores mandam voltam sozinhos, e dá para ver e apagar.
- **Importar do Postman**: collections v2.x e ambientes. Auth vira header; respostas salvas viram exemplos;
  o que não tem equivalente vira aviso. Na exportação completa da conta (zip ou pasta), os pacotes da
  biblioteca do Postman vão para `packages/<nome>.js` em cada workspace criado.
- **Scripts do Postman**: `pm.*` (environment, collectionVariables, globals, variables, request com
  `url.getPath()`/`query`/`headers`, response, test, expect, info, `execution.skipRequest()` no pré-script);
  `pm.sendRequest(url ou objeto, callback)` de verdade, com a configuração de rede do workspace (o callback
  roda depois do script, como no Postman; `await` também funciona); `pm.require("@time/nome")` carrega
  `packages/nome.js` como módulo CommonJS. Sintaxe antiga: `responseBody`, `responseCode`, `responseHeaders`,
  `responseTime`, `tests["..."] = bool`, `postman.set/get/clearEnvironmentVariable`, `postman.*GlobalVariable`,
  `environment`, `globals`, `request`. `require()` embutido: `crypto-js` (também `CryptoJS`), `lodash` (também
  `_`), `moment`, `uuid` (`v4`), `atob`, `btoa`, `chai`; e `xml2Json`. As bibliotecas são as originais (MIT),
  carregadas só quando o script as usa.
- **Mock server**: responde com os exemplos salvos. `{{base_url}}/users/:id` vira a rota `/users/*`.
  Cada exemplo pode ter regras (parâmetro, query, header ou texto do corpo: `id = 0` responde 404),
  atraso e templates no corpo e nos headers: `{{request.params.id}}`, `{{request.query.x}}`,
  `{{request.headers.x}}`, `{{request.body.campo}}`, `{{$uuid}}`, `{{$isoTimestamp}}`…
- **Webhooks**: recebe qualquer chamada e mostra o que chegou.
- **Monitors**: rodam uma pasta de tempos em tempos e avisam quando algo falha. Guardam as rodadas
  (500 por monitor) e mostram uptime, mediana, p95, um gráfico de tempo por rodada e, por
  requisição, média, p95, falhas e a linha do tempo.
- **Controle por IA (MCP)**: 47 ferramentas. Tudo que a IA faz aparece na tela.
- **Modo gravação**: borra tokens, corpos e caminhos; no Windows liga a porta CDP para o Playwright.

Mock, webhooks, monitors e MCP rodam dentro do app e só escutam em `127.0.0.1`. Fechou o app, param.

## Estrutura

```
crates/raven-core/   núcleo: modelo, disparo, workspace, ambientes, scripts, runner,
                     Postman, mock, webhook, monitors, histórico (sem tela)
crates/raven-mcp/    servidor MCP (Streamable HTTP) sobre a Session do núcleo
crates/raven-cli/    raven-cli: run, send, import, list, init
app/src-tauri/       casca do app (Tauri 2): commands, eventos, ajustes, MCP
app/src/             tela (Svelte 5 + TypeScript + CodeMirror 6)
scripts/             headless.sh e e2e.sh (teste do app de verdade, sem tela)
```

A `Session` do núcleo é o centro: tela, MCP e monitors passam por ela, e cada ação emite um evento.
O app repassa os eventos para a tela, por isso o que a IA faz aparece na hora.

## Rodar

Tudo roda no container `rust` de `~/containers` (Rust, Node e WebKitGTK), nada instalado na máquina.
Rode os comandos **da raiz do repositório**: o `dev` monta só a pasta atual.

```sh
dev rust bash -c "cd app && npm install"
dev rust bash -c "cd app && npm run tauri dev"     # abre o app no Wayland do host
```

Testes:

```sh
dev rust cargo test --workspace                    # núcleo, MCP (por HTTP) e app
dev rust cargo test -- --include-ignored           # inclui o teste de HTTPS real
dev rust cargo clippy --workspace --all-targets
dev rust bash -c "cd app && npm run check"
dev rust scripts/e2e.sh                            # app real num Wayland headless
```

O `scripts/e2e.sh` abre o app num compositor headless (`cage`), sem tocar na tela do host. Ele faz três coisas:

1. Controla o app pelo MCP: cria workspace, mock, ambiente, edita, envia, roda testes, webhook, monitor e modo gravação.
2. Usa a tela pelo teclado: nova aba, digita, `Ctrl+Enter`, `Ctrl+S`.
3. Valida o MCP com o cliente oficial (MCP Inspector, em modo `--strict`).

Ele confere cada passo e salva prints em `target/shots/`.

## Instaladores e releases

A CI (`.github/workflows/ci.yml`) roda num runner self-hosted em container (label `raven`), na
instância `gha-runner-raven` de `~/containers`. Cada push no `main`:

1. Verifica: `scripts/ci-check.sh` roda fmt, clippy, testes e svelte-check.
2. Empacota: `scripts/package.sh` gera `.deb`, `.rpm`, AppImage, a `raven-cli` dos dois sistemas e
   o `raven.exe`.
3. Monta o instalador do Windows (`raven-windows-x86_64-setup.exe`, Inno Setup, como o do Spider) num
   runner `windows-latest` do GitHub, a partir de `packaging/windows/raven.iss`.
4. Junta tudo com `SHA256SUMS` e publica a release `vX.Y.Z` se a versão ainda não tiver tag.

Os binários saem do Linux, na imagem `ci/Containerfile` (Ubuntu 22.04); o do Windows por compilação
cruzada (`cargo-xwin`), recurso que o Tauri ainda chama de experimental.

O app procura versão nova na partida e em Ajuda › Procurar atualizações (`app/src-tauri/src/update.rs`).
No Windows instalado pelo instalador ele baixa e roda o `-setup.exe` em modo silencioso; no AppImage troca
o arquivo e reinicia; no `.deb`/`.rpm` abre a página da release. Tudo é conferido com o `SHA256SUMS`.

Para publicar uma versão nova:

```sh
dev rust scripts/bump-version.sh 0.2.0     # tauri.conf.json, Cargo.toml, package.json e lock
git commit -am "chore: versão 0.2.0" && git push
```

Para gerar os instaladores localmente, sem a CI:

```sh
podman build -t localhost/raven-ci ci/
podman run --rm --security-opt label=disable -v "$PWD:$PWD" -w "$PWD" \
  -v raven-ci-cache:/cache localhost/raven-ci scripts/package.sh     # sai em dist/
```

## CLI

```sh
raven-cli -w meu-workspace init --name "Minha API"
raven-cli -w meu-workspace import export-do-postman.json   # ou openapi.yaml, insomnia.json, .har, pasta do Bruno
raven-cli -w meu-workspace export-openapi usuarios -o usuarios.openapi.yaml --env dev
raven-cli -w meu-workspace docs -o api.html                 # ou .md; sem -o, Markdown na tela
raven-cli -w meu-workspace list
raven-cli -w meu-workspace send usuarios/criar.yaml --env dev
raven-cli -w meu-workspace run usuarios --env homolog    # código 1 se algo falhar (CI)
raven-cli -w meu-workspace run --json > relatorio.json
raven-cli -w meu-workspace run usuarios --data clientes.csv --delay 200 --bail \
  --junit resultados.xml --html relatorio.html
```

## Controle por IA (MCP)

1. Em **Ajustes → Controle por IA**, ligue o MCP (desligado por padrão). Porta padrão: 7717.
2. Copie o comando mostrado e rode no terminal:

   ```sh
   claude mcp add --transport http raven http://127.0.0.1:7717/mcp --header "Authorization: Bearer <token>"
   ```

O token muda a cada vez que o app abre. Para automação, o app grava `url` e `token` em
`~/.config/com.herlondf.raven/mcp.json` (só o dono lê). Variáveis de ambiente para scripts:

| Variável | Efeito |
| --- | --- |
| `RAVEN_MCP=1` | Liga o MCP nesta execução. |
| `RAVEN_MCP_PORT` | Porta do MCP. |
| `RAVEN_MCP_TOKEN` | Token fixo (em vez de um novo). |
| `RAVEN_WORKSPACE` | Abre este workspace. |
| `RAVEN_RECORDING=1` ou `--recording` | Modo gravação. No Windows, liga `--remote-debugging-port` (padrão 9222, ou `RAVEN_CDP_PORT`). |

Ferramentas: `workspace_info`, `open_workspace`, `create_workspace`, `list_collections`, `open_request`,
`create_request`, `edit_request`, `delete_item`, `create_folder`, `list_environments`, `get_environment`,
`set_environment`, `set_variable`, `send_request`, `run_collection`, `import_postman`, `save_example`,
`start_mock`, `stop_mock`, `start_webhook`, `stop_webhook`, `list_webhook_events`, `list_monitors`,
`save_monitor`, `delete_monitor`, `run_monitor`, `history`, `set_recording_mode`.

## Atalhos

| Atalho | Ação |
| --- | --- |
| `Ctrl+Enter` | Envia |
| `Ctrl+S` | Salva |
| `Ctrl+T` / `Ctrl+N` | Nova requisição avulsa |
| `Ctrl+W` | Fecha a aba |
| `Ctrl+1` … `Ctrl+8` | Requisições, Ambientes, Runner, Mock, Webhooks, Monitors, Histórico, Ajustes |

## Formato dos arquivos

```
meu-workspace/
├── raven.yaml                  nome, variáveis globais, monitors, portas do mock e webhook
├── environments/
│   ├── dev.yaml
│   └── dev.secret.yaml         fora do git
└── collections/
    └── usuarios/
        ├── _folder.yaml        variáveis, headers e scripts herdados
        └── criar.yaml
```

```yaml
name: Criar usuário
method: POST
url: "{{base_url}}/users"
headers:
  Authorization: "Bearer {{token}}"
body:
  json: |
    { "name": "Ana" }
scripts:
  post: |
    expect(res.status).toBe(201);
    env.set("user_id", res.json().id);
examples:
  - name: criado
    status: 201
    body: '{"id": 1, "name": "Ana"}'
```

Prioridade das variáveis: workspace < pasta < ambiente < `vars.set` dos scripts.

## Limites conhecidos

- O binário release do app tem 16,6 MB no Linux, acima dos ~10 MB estimados na proposta, porque traz
  QuickJS, SQLite e os servidores embutidos. Os instaladores têm ~7 MB (`.deb`, `.rpm`) e 4,4 MB
  (Windows). O AppImage tem 81 MB porque leva o WebKitGTK junto.
- O instalador do Windows não é assinado (o SmartScreen avisa), não tem `.msi` e não foi testado num Windows de verdade. O pacote Linux foi testado: o binário do `.deb` abre
  e envia requisições.
- Não há build para macOS (precisa de um Mac).
- Playwright via CDP só funciona no Windows (WebView2). No Linux e no macOS o Tauri usa WebKit.
  Testado aqui só no Linux, com `cage` + `wtype` em vez do Playwright.
- Scripts não têm `pm.cookies`, `pm.vault`, `pm.visualizer`, `pm.iterationData` nem `setNextRequest`
  (a importação avisa), nem `cheerio`/`tv4`/`xml2js`. `pm.sendRequest` manda `formdata` só com campos de texto.
  `globals` do Postman são as variáveis da execução (as mesmas de `collectionVariables`).
- Auth Digest, AWS e NTLM do Postman não são convertidas (vira aviso); OAuth 2 implicit também não.
- Certificado de cliente só em PEM com chave sem senha (PKCS#12 não).
- Webhook de serviço externo precisa de túnel (`cloudflared`, `ngrok`).
- gRPC ficou de fora.

## Créditos

Ícone baseado no "Bird 81" do [SVG Repo](https://www.svgrepo.com/svg/232033/bird), recolorido.
Vectors and icons by [SVG Repo](https://www.svgrepo.com). Detalhes da licença em [assets/README.md](./assets/README.md).
