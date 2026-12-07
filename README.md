# Raven

Cliente de API para desktop. Faz o que o Postman faz, sem propaganda e sem IA no caminho.

Proposta completa: [PROPOSTA.md](./PROPOSTA.md).

## Estrutura

```
crates/raven-core/   lógica (Rust): variáveis, disparo, scripts, testes
app/src-tauri/       casca do app desktop (Rust + Tauri)
app/src/             tela (Svelte + TypeScript)
```

## Rodar

Tudo roda no container `rust` de `~/containers` (Rust, Node e WebKitGTK), nada instalado na máquina:

```sh
cd app
dev rust npm install
dev rust npm run tauri dev     # abre o app (janela no Wayland do host)
```

Testes e lint, na raiz:

```sh
dev rust cargo test                        # núcleo, sem rede
dev rust cargo test -- --include-ignored   # inclui o teste de HTTPS real
dev rust cargo clippy --workspace --all-targets
dev rust bash -c "cd app && npm run check"
```

## Estado atual

Fase 1 da proposta (requisição básica).

- `raven-core`: modelo da requisição no formato YAML da proposta, disparo HTTP com `reqwest`
  (troca `{{variavel}}` em URL, headers e corpo), leitura e gravação do arquivo.
- App: método, URL, headers, corpo (JSON ou texto) e resposta com status, tempo, tamanho, corpo e headers.
  Abre e salva `.yaml`. Atalhos: `Ctrl+Enter` envia, `Ctrl+S` salva, `Ctrl+Shift+S` salva como,
  `Ctrl+O` abre, `Ctrl+N` nova.
- Todo elemento clicável tem `data-testid` fixo (fase 3).
- Scripts do arquivo são preservados ao salvar, mas ainda não rodam (fase 5).

Próximo: fase 2 (collections, workspaces e ambientes).
