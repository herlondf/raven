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

Precisa de Rust e Node.js.

```sh
cd app
npm install
npm run tauri dev     # abre o app
```

Testes do núcleo, na raiz:

```sh
cargo test
```

## Estado atual

Fase 0 da proposta (esqueleto). **Nada foi compilado nem executado ainda.**

- O app foi gerado com `create-tauri-app` (template `svelte-ts`) e renomeado para `raven`.
- `crates/raven-core` tem só `resolve_vars` (troca `{{variavel}}`) com testes. Os testes nunca rodaram.
- O app ainda não usa o `raven-core`. A tela é a do template (`greet`).
- Não há `package-lock.json`. Ele aparece no primeiro `npm install`.

Próximos passos:

1. Rodar `cargo test` e `npm run tauri dev`. Corrigir o que quebrar.
2. Commitar o `package-lock.json` e o `Cargo.lock`.
3. Começar a fase 1 da proposta (requisição básica).
