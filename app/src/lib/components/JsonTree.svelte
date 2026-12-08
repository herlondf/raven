<script lang="ts">
  // Árvore do JSON da resposta. Cada valor tem menu (botão direito ou o "…"):
  // copiar, filtrar por ali, guardar como variável e criar teste.
  import Icon from "./Icon.svelte";
  import JsonTree from "./JsonTree.svelte";
  import { store } from "$lib/store.svelte";
  import { pathOf, scriptPathOf } from "$lib/jpath";
  import { untrack } from "svelte";
  import { t, tn } from "$lib/i18n.svelte";

  let {
    value,
    name = null,
    path = [],
    depth = 0,
    prefix = "$",
    onFilter,
    onSaveVar,
    onAddTest,
  }: {
    value: unknown;
    name?: string | number | null;
    path?: (string | number)[];
    depth?: number;
    /** Caminho da raiz mostrada (com filtro, o próprio filtro); null quando é lista de achados. */
    prefix?: string | null;
    onFilter: (path: string) => void;
    onSaveVar: (suggestedName: string, value: string) => void;
    onAddTest: (expr: string, value: unknown) => void;
  } = $props();

  const PAGE = 200;
  const isArr = $derived(Array.isArray(value));
  const isObj = $derived(value !== null && typeof value === "object");
  const entries = $derived(
    isObj ? (isArr ? (value as unknown[]).map((v, i) => [i, v] as const) : Object.entries(value as object)) : [],
  );
  // Só os dois primeiros níveis começam abertos.
  let open = $state(untrack(() => depth) < 2);
  let shown = $state(PAGE);

  function text(v: unknown): string {
    return typeof v === "string" ? v : JSON.stringify(v);
  }

  function menu(e: MouseEvent) {
    const p = prefix === null ? null : prefix + pathOf(path).slice(1);
    const last = path.at(-1);
    const varName = typeof last === "string" ? last : typeof path.at(-2) === "string" ? String(path.at(-2)) : "valor";
    store.openMenu(e, [
      { label: t("Copiar valor"), icon: "copy", run: () => navigator.clipboard.writeText(isObj ? JSON.stringify(value, null, 2) : text(value)) },
      { label: t("Copiar caminho  {path}", { path: p ?? "" }), icon: "link", disabled: p === null, run: () => p && navigator.clipboard.writeText(p) },
      { label: t("Copiar para script"), icon: "code", disabled: prefix !== "$", run: () => navigator.clipboard.writeText(scriptPathOf(path)) },
      { label: t("Filtrar por aqui"), icon: "funnel", separator: true, disabled: !path.length || p === null, run: () => p && onFilter(p) },
      { label: t("Guardar como variável do ambiente…"), icon: "globe", disabled: isObj || !store.activeEnv, run: () => onSaveVar(varName, text(value)) },
      { label: t("Criar teste com este valor"), icon: "check-circle", disabled: !path.length || prefix !== "$", run: () => onAddTest(scriptPathOf(path), value) },
    ]);
  }
</script>

<div class="node" style:--depth={depth}>
  <div class="line" role="treeitem" aria-selected="false" aria-expanded={isObj ? open : undefined} tabindex="-1" oncontextmenu={menu}>
    {#if isObj}
      <button class="tog" onclick={() => (open = !open)} aria-label={open ? t("Recolher") : t("Expandir")}>
        <span class="chev" class:open><Icon name="caret-right" size={11} /></span>
      </button>
    {:else}
      <span class="tog"></span>
    {/if}
    {#if name !== null}
      <span class={typeof name === "number" ? "idx" : "key"}>{typeof name === "number" ? name : `"${name}"`}</span><span class="colon">:</span>
    {/if}
    {#if isObj}
      <button class="summary" onclick={() => (open = !open)}>
        {isArr ? "[" : "{"}{#if !open}<span class="count">{isArr ? tn(entries.length, "{n} item", "{n} itens") : tn(entries.length, "{n} chave", "{n} chaves")}</span>{isArr ? "]" : "}"}{/if}
      </button>
    {:else}
      <span class="val {value === null ? 'null' : typeof value}" data-sensitive>{value === null ? "null" : typeof value === "string" ? `"${value}"` : String(value)}</span>
    {/if}
    <button class="more" onclick={menu} aria-label={t("Ações deste valor")} tabindex="-1"><Icon name="more" size={14} /></button>
  </div>
  {#if isObj && open}
    {#each entries.slice(0, shown) as [k, v] (k)}
      <JsonTree value={v} name={k} path={[...path, k]} depth={depth + 1} {prefix} {onFilter} {onSaveVar} {onAddTest} />
    {/each}
    {#if entries.length > shown}
      <button class="page" style:--depth={depth + 1} onclick={() => (shown += PAGE)}>{t("mostrar mais {n} de {total}", { n: Math.min(PAGE, entries.length - shown), total: entries.length - shown })}</button>
    {/if}
    <div class="close-brace" style:--depth={depth}>{isArr ? "]" : "}"}</div>
  {/if}
</div>

<style>
  .node {
    font-family: var(--mono);
    font-size: 12.5px;
    line-height: 1.65;
  }

  .line {
    display: flex;
    align-items: baseline;
    gap: 4px;
    padding-left: calc(var(--depth) * 16px);
    border-radius: 4px;
    white-space: nowrap;
  }

  .line:hover {
    background: var(--surface-2);
  }

  .tog {
    display: inline-flex;
    width: 14px;
    flex: none;
    border: 0;
    background: none;
    padding: 0;
    color: var(--faint);
    align-self: center;
  }

  .chev {
    display: inline-flex;
    transition: transform 0.1s;
  }

  .chev.open {
    transform: rotate(90deg);
  }

  .key {
    color: var(--syn-property);
  }

  .idx {
    color: var(--faint);
  }

  .colon {
    color: var(--faint);
    margin-right: 2px;
  }

  .summary {
    border: 0;
    background: none;
    padding: 0;
    color: var(--muted);
    font: inherit;
  }

  .count {
    margin: 0 6px;
    padding: 0 6px;
    border-radius: 8px;
    background: var(--surface-3);
    color: var(--muted);
    font-family: var(--font);
    font-size: 11px;
  }

  .val {
    white-space: pre-wrap;
    word-break: break-all;
  }

  .val.string {
    color: var(--syn-string);
  }

  .val.number,
  .val.boolean {
    color: var(--syn-number);
  }

  .val.null {
    color: var(--faint);
    font-style: italic;
  }

  .more {
    display: inline-flex;
    margin-left: 4px;
    border: 0;
    background: none;
    color: var(--muted);
    padding: 0 3px;
    border-radius: 4px;
    visibility: hidden;
    align-self: center;
  }

  .line:hover .more {
    visibility: visible;
  }

  .more:hover {
    color: var(--text);
    background: var(--surface-3);
  }

  .close-brace {
    padding-left: calc(var(--depth) * 16px + 18px);
    color: var(--muted);
  }

  .page {
    margin-left: calc(var(--depth) * 16px + 18px);
    border: 0;
    background: none;
    color: var(--accent-fg);
    font-size: 12px;
    padding: 2px 0;
  }
</style>
