# Raven: proposta

Cliente de API para desktop. Faz o que o Postman faz, sem a poluição.

> Status: fases 0 a 7 implementadas (dezembro de 2026). Ver seção 8 e o README.

---

## 1. Por que existir

O Postman ficou pesado e poluído:

- propaganda e upsell em toda tela;
- IA aparecendo em lugar que ninguém pediu;
- login obrigatório e dados na nuvem deles;
- testes e monitors atrás de plano pago.

O Raven é a ferramenta de trabalho sem o resto. Abre rápido, mostra a requisição e sai da frente.

## 2. Princípios

1. **Interface limpa.** Sem propaganda, sem banner, sem IA no meio do caminho.
2. **Local primeiro.** Sem conta, sem login, sem nuvem. Tudo fica na sua máquina.
3. **Arquivo é a fonte da verdade.** Collections são arquivos de texto. Dá para versionar no git e revisar em PR.
4. **Leve.** App pequeno, que abre em menos de 1 segundo.
5. **Tudo grátis.** Testes, monitors e mock não são recurso pago.

## 3. Escopo

| # | Recurso | O que faz |
| --- | --- | --- |
| 1 | Collections | Agrupa requisições em pastas. Cada requisição é um arquivo. |
| 2 | Pré e pós-scripts | JavaScript que roda antes e depois do disparo. Muda headers, guarda token, extrai valor da resposta. |
| 3 | Ambientes e variáveis | `{{base_url}}`, `{{token}}`. Troca entre dev, homolog e prod com um clique. |
| 4 | Mock server | Sobe um servidor HTTP local que responde com exemplos salvos. |
| 5 | Monitors | Roda uma collection de tempos em tempos e avisa se algo falhou. |
| 6 | Webhooks | Sobe um endereço local que recebe chamadas e mostra o que chegou. |
| 7 | Workspaces | Separa projetos. Cada workspace é uma pasta. |
| 8 | Testes | Asserts nos pós-scripts (`expect(status).toBe(200)`). Roda uma collection inteira e mostra o relatório. |
| 9 | Importar do Postman | Lê collections e ambientes exportados (formato v2.1). Sugestão nova, para migrar o que já existe. |

### Monitors, webhooks e mock só com o app aberto

Os três rodam dentro do app. Fechou o app, eles param. Não existe servidor externo.

Limite conhecido do webhook: um serviço de fora (GitHub, Stripe, etc.) não alcança o `localhost`. Para esses casos o usuário precisa de um túnel (`cloudflared`, `ngrok`). Webhook vindo da própria máquina ou da rede local funciona direto.

### Fora do escopo (por enquanto)

- Conta, login e sync na nuvem. O git resolve o compartilhamento.
- Assistente de IA.
- Documentação publicada de API.
- gRPC e GraphQL. Entram depois do HTTP estar sólido.

## 4. Stack

| Parte | Escolha | Motivo |
| --- | --- | --- |
| Linguagem do núcleo | Rust | Rápido, seguro, binário único. |
| App desktop | Tauri 2 | Usa o navegador do sistema (WebView2 no Windows). App de ~10 MB contra ~150 MB do Electron. |
| Interface | Svelte + TypeScript | Leve e simples. É o código da tela, roda dentro da janela do Tauri. |
| Editor de código | CodeMirror 6 | Mais leve que o Monaco. Bom para JSON e JS. |
| Cliente HTTP | `reqwest` | Padrão no Rust. Cobre TLS, proxy, cookies. |
| Servidor local (mock, webhook) | `axum` | Simples e roda no mesmo runtime (`tokio`). |
| Motor de scripts | `rquickjs` (QuickJS) | Motor JS pequeno, embutido no binário. |
| Timer dos monitors | `tokio::time::interval` | Já vem com o runtime. |
| Histórico de requisições | SQLite (`rusqlite`) | Histórico cresce muito. Não vale um arquivo por item. |
| Controle por IA | MCP próprio sobre `axum` | Padrão que Claude e outras IAs já falam. Ver seção 7.1. Trocado o `rmcp`: o transporte usado (Streamable HTTP com resposta JSON) é pequeno, e o `rmcp` muda muito de API entre versões. Validado com o MCP Inspector oficial. |

### Onde fica cada linguagem

Um app Tauri tem duas metades na mesma pasta:

- **Rust** faz o trabalho: dispara requisição, lê e grava arquivo, roda script, sobe mock. Não desenha tela.
- **Svelte (HTML + TypeScript)** desenha a tela: botões, abas, editor. Roda numa janela de navegador embutida.
- **Cargo** compila a parte Rust. **npm** cuida da parte Svelte. O comando `cargo tauri dev` junta as duas e abre o app.

A tela pede as coisas ao Rust por "commands", parecido com chamar uma API.

## 5. Arquitetura

Workspace Cargo:

```
raven/
├── Cargo.toml          ← workspace
├── crates/
│   ├── raven-core/     ← lógica: disparo, variáveis, scripts, testes, mock
│   ├── raven-mcp/      ← servidor MCP sobre o núcleo
│   └── raven-cli/      ← `raven-cli run` para o CI
└── app/
    ├── src-tauri/      ← casca Rust do Tauri, chama o raven-core, serve o MCP
    └── src/            ← interface (Svelte)
```

- **`raven-core`** não sabe que existe tela. Dá para testar com `cargo test` sem abrir o app.
- **`app`** só desenha a tela e chama o core por "commands" do Tauri.
- A CLI (`raven-cli run pasta/`) roda os testes no CI com o mesmo core. O nome é `raven-cli` para não colidir com o binário do app.

## 6. Formato dos arquivos

Um workspace é uma pasta:

```
meu-workspace/
├── raven.yaml                  ← configuração do workspace
├── environments/
│   ├── dev.yaml
│   └── prod.yaml
└── collections/
    └── usuarios/
        ├── _folder.yaml        ← scripts e variáveis da pasta
        ├── listar.yaml
        └── criar.yaml
```

Exemplo de requisição:

```yaml
name: Criar usuário
method: POST
url: "{{base_url}}/users"
headers:
  Content-Type: application/json
  Authorization: "Bearer {{token}}"
body:
  json: |
    { "name": "Ana" }
scripts:
  post: |
    expect(res.status).toBe(201);
    env.set("user_id", res.json().id);
```

Segredos (tokens, senhas) ficam num arquivo separado, fora do git: `environments/*.secret.yaml`.

## 7. Scripts

- Linguagem: JavaScript.
- API própria e curta: `req`, `res`, `env`, `vars`, `expect`.
- Camada de compatibilidade com `pm.*` do Postman, para os scripts importados funcionarem sem reescrever. Cobre o básico (`pm.environment`, `pm.response`, `pm.test`, `pm.expect`). O que não for suportado vira aviso na importação.
- Script roda isolado: sem acesso a disco nem rede, exceto pelo que a API oferece.

## 7.1. Controle por IA e gravação de vídeo

O Raven faz parte de uma stack de gravação de vídeos, junto com a web via Playwright. A IA precisa abrir, navegar e disparar requisições. Isso tem duas camadas, com papéis diferentes.

### Camada 1: MCP (a IA manda fazer)

O app aberto sobe um servidor MCP local. A IA chama ferramentas como:

| Ferramenta | O que faz |
| --- | --- |
| `open_workspace` | Abre uma pasta de workspace. |
| `list_collections` | Lista collections e requisições. |
| `open_request` | Abre a requisição numa aba visível. |
| `set_environment` | Troca o ambiente ativo. |
| `send_request` | Dispara e devolve status, headers e corpo. |
| `run_collection` | Roda os testes e devolve o relatório. |
| `create_request` / `edit_request` | Cria ou altera requisição. |

Toda ação feita pelo MCP aparece na tela, como se alguém tivesse clicado. Isso importa para o vídeo: a IA age, e a gravação mostra o resultado.

### Camada 2: Playwright (a gravação vê e clica)

Para o vídeo mostrar cliques e digitação de verdade, o Playwright controla a tela:

- No Windows, a janela do Tauri é o WebView2, que é Chromium. O Playwright se conecta a ele por CDP (`chromium.connectOverCDP`). Basta abrir o app com a porta de debug ligada (`--remote-debugging-port`).
- Todo elemento clicável tem um `data-testid` fixo (`send-button`, `url-input`, `env-select`). Assim o script de gravação não quebra quando a tela muda de visual.
- Um modo de gravação esconde o que não deve aparecer no vídeo: tokens, caminhos da máquina, notificações.

Limite: a conexão por CDP só funciona no Windows. No Linux e no macOS o Tauri usa outro motor (WebKit), que o Playwright não alcança desse jeito. Ainda não testado na prática.

### Segurança do controle

O MCP dispara requisições reais. Então:

- escuta só em `127.0.0.1`, nunca na rede;
- exige um token gerado ao abrir o app;
- fica desligado por padrão e liga por configuração;
- a porta de debug do WebView2 só liga no modo de gravação.

## 8. Fases

| Fase | Entrega | Resultado | Estado |
| --- | --- | --- | --- |
| 0 | Esqueleto | Workspace Cargo + Tauri abrindo uma janela. | Feito |
| 1 | Requisição básica | Monta e dispara GET/POST, mostra resposta, salva em arquivo. | Feito |
| 2 | Collections + workspaces + ambientes | Itens 1, 3 e 7. Já dá para usar no dia a dia. | Feito |
| 3 | Controle por IA | MCP + `data-testid` + conexão Playwright. Seção 7.1. | Feito. CDP no Windows não testado (sem Windows aqui). |
| 4 | Importar do Postman | Item 9. Traz as collections atuais para o Raven. | Feito |
| 5 | Scripts e testes | Itens 2 e 8. Runner de collection com relatório. | Feito |
| 6 | Mock server | Item 4. | Feito |
| 7 | Monitors e webhooks | Itens 5 e 6. | Feito |

Além do previsto: histórico em SQLite e `raven-cli`. O app foi testado de ponta a ponta num Wayland headless (`scripts/e2e.sh`).

O controle por IA vem cedo (fase 3) porque o vídeo depende dele. Cada recurso novo depois disso já nasce com sua ferramenta MCP e seus `data-testid`.

A importação vem logo depois porque é ela que permite largar o Postman de vez.

Sem estimativa de prazo ainda. Depende de quanto tempo vai para aprender Rust.

## 9. Decisões em aberto

Decidido: interface em Svelte, arquivos em YAML.

1. **Nome.** Já existe o RavenDB (banco de dados). É outra área e não deve confundir. Vale checar antes de publicar.
2. **Licença.** Se for aberto: MIT ou Apache-2.0, que são o padrão no Rust.

## 10. Referências

Projetos parecidos, para estudar:

- **Yaak:** Tauri + Rust. O mais próximo do que o Raven quer ser.
- **Bruno:** Electron. Foi ele que popularizou collections como arquivos no git.
- **Hoppscotch:** web, código aberto.
