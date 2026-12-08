<script lang="ts" module>
  import type { GraphQLSchema } from "graphql";

  // Schemas já buscados, por URL: trocar de aba não busca de novo.
  const cache = new Map<string, { schema: GraphQLSchema; types: number; at: number }>();
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import CodeEditor from "./CodeEditor.svelte";
  import Icon from "./Icon.svelte";
  import { api } from "$lib/api";
  import { store, toRequest, type Tab } from "$lib/store.svelte";
  import { t, tn } from "$lib/i18n.svelte";

  let { tab }: { tab: Tab } = $props();

  let loading = $state(false);
  let error = $state("");
  let version = $state(0);
  const entry = $derived((void version, cache.get(tab.url.trim())));

  // Ao abrir o corpo GraphQL: busca o schema sozinho, em silêncio, se ainda não tem.
  onMount(() => {
    const url = tab.url.trim();
    if (url && !cache.has(url)) fetchSchema(true);
  });

  async function fetchSchema(quiet = false) {
    if (!tab.url.trim()) {
      error = t("Preencha a URL do endpoint GraphQL primeiro.");
      return;
    }
    loading = true;
    error = "";
    try {
      const data = await api.graphqlSchema(tab.path, toRequest(tab));
      const { buildClientSchema } = await import("graphql");
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const schema = buildClientSchema(data as any);
      const types = Object.keys(schema.getTypeMap()).filter((n) => !n.startsWith("__")).length;
      cache.set(tab.url.trim(), { schema, types, at: Date.now() });
      version++;
      if (!quiet) store.toast("ok", tn(types, "Schema carregado: {n} tipo", "Schema carregado: {n} tipos"));
    } catch (e) {
      error = quiet ? "" : String(e);
    } finally {
      loading = false;
    }
  }

  async function format() {
    try {
      const { parse, print } = await import("graphql");
      tab.gqlQuery = print(parse(tab.gqlQuery));
      error = "";
    } catch (e) {
      error = t("Não deu para formatar: {erro}", { erro: String(e instanceof Error ? e.message : e) });
    }
    if (tab.gqlVars.trim()) {
      try {
        tab.gqlVars = JSON.stringify(JSON.parse(tab.gqlVars), null, 2);
      } catch {
        // Variáveis com {{x}} fora de aspas não são JSON ainda; deixa como está.
      }
    }
  }
</script>

<div class="gql" data-testid="graphql-body">
  <div class="tools">
    <button class="btn" onclick={() => fetchSchema()} disabled={loading} data-testid="graphql-schema">
      <Icon name="refresh" size={14} />{loading ? t("Buscando…") : entry ? t("Atualizar schema") : t("Buscar schema")}
    </button>
    <button class="btn" onclick={format} data-testid="graphql-format">{t("Formatar")}</button>
    {#if entry}
      <span class="ok small" data-testid="graphql-schema-info"><Icon name="check" size={13} /> {tn(entry.types, "{n} tipo · Ctrl+Espaço completa", "{n} tipos · Ctrl+Espaço completa")}</span>
    {:else if !error}
      <span class="muted small">{t("O schema (por introspecção) liga autocompletar e validação.")}</span>
    {/if}
  </div>
  {#if error}<p class="err small" role="alert">{error}</p>{/if}
  <div class="editors">
    <div class="col">
      <span class="label">Query</span>
      {#key tab.id}
        <CodeEditor
          bind:value={tab.gqlQuery}
          language="graphql"
          schema={entry?.schema ?? null}
          placeholder={"query {\n  usuarios { id nome }\n}"}
          testid="graphql-query"
        />
      {/key}
    </div>
    <div class="col vars">
      <span class="label">{t("Variáveis")} <span class="muted">{t("(JSON, aceita {{variável}})")}</span></span>
      {#key tab.id}
        <CodeEditor bind:value={tab.gqlVars} language="json" placeholder={'{ "id": "{{id}}" }'} testid="graphql-variables" minHeight="80px" />
      {/key}
    </div>
  </div>
</div>

<style>
  .gql {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex: 1;
    min-height: 0;
  }

  .tools {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .small {
    font-size: 12px;
  }

  .ok {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--ok);
  }

  .err {
    margin: 0;
    color: var(--danger);
    font-family: var(--mono);
    white-space: pre-wrap;
  }

  .editors {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
    gap: 10px;
    flex: 1;
    min-height: 0;
  }

  @container (max-width: 640px) {
    .editors {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(0, 3fr) minmax(0, 2fr);
    }
  }

  .col {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-height: 0;
  }

  .label {
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }

  .label .muted {
    text-transform: none;
    letter-spacing: 0;
    font-weight: 400;
  }
</style>
