<script lang="ts">
  // Estado vazio das telas: ícone, título, explicação e (opcional) uma ação.
  // `plain`: sem moldura, centrado no alto da área, com uma lista opcional de atalhos
  // (como no Spider). A caixa tracejada fica para listas vazias.
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  let {
    icon,
    title,
    children,
    action,
    compact = false,
    plain = false,
    shortcuts = [],
    testid,
  }: {
    icon: string;
    title: string;
    children?: Snippet;
    action?: Snippet;
    compact?: boolean;
    plain?: boolean;
    /** Linhas `[tecla] rótulo` (só no `plain`). */
    shortcuts?: { keys: string; label: string }[];
    testid?: string;
  } = $props();
</script>

{#if plain}
  <div class="plain" data-testid={testid}>
    <div class="col">
      <span class="p-ic"><Icon name={icon} size={34} /></span>
      <strong class="p-title">{title}</strong>
      {#if children}<p class="p-hint">{@render children()}</p>{/if}
      {#if action}<div class="p-act">{@render action()}</div>{/if}
      {#if shortcuts.length}
        <div class="keys">
          {#each shortcuts.filter((s) => s.keys) as s (s.label)}
            <kbd>{s.keys}</kbd><span>{s.label}</span>
          {/each}
        </div>
      {/if}
    </div>
  </div>
{:else}
  <div class="empty-state" class:compact data-testid={testid}>
    <span class="ic"><Icon name={icon} size={compact ? 20 : 26} /></span>
    <div class="txt">
      <strong>{title}</strong>
      {#if children}<p>{@render children()}</p>{/if}
    </div>
    {#if action}<div class="act">{@render action()}</div>{/if}
  </div>
{/if}

<style>
  /* Sem moldura: coluna centrada, a ~42% do espaço livre a partir do alto. */
  .plain {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 16px;
    overflow: auto;
  }

  .plain::before {
    content: "";
    flex: 0.42;
  }

  .plain::after {
    content: "";
    flex: 0.58;
  }

  .col {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    max-width: 420px;
  }

  .p-ic {
    display: inline-flex;
    color: var(--muted);
    opacity: 0.8;
    margin-bottom: 10px;
  }

  .p-title {
    font-size: 15px;
    font-weight: 600;
    color: var(--text);
  }

  .p-hint {
    margin: 4px 0 0;
    font-size: 13px;
    color: var(--muted);
    line-height: 1.5;
  }

  .p-act {
    margin-top: 12px;
    display: flex;
    gap: 8px;
  }

  .keys {
    display: grid;
    grid-template-columns: max-content 1fr;
    align-items: center;
    column-gap: 10px;
    width: 260px;
    margin-top: 14px;
    text-align: left;
  }

  .keys > * {
    min-height: 22px;
    display: flex;
    align-items: center;
  }

  .keys kbd {
    justify-self: start;
    height: auto;
    min-height: 0;
    margin: 2px 0;
  }

  .keys span {
    color: var(--muted);
    font-size: 13px;
  }

  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
    padding: 36px 24px;
    margin: 4px 0;
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-large);
    color: var(--muted);
  }

  .empty-state.compact {
    flex-direction: row;
    text-align: left;
    padding: 14px 16px;
    gap: 12px;
  }

  .ic {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 12px;
    background: var(--surface-2);
    color: var(--faint);
  }

  .compact .ic {
    width: 36px;
    height: 36px;
    flex: none;
  }

  .txt {
    max-width: 520px;
  }

  strong {
    color: var(--text);
    font-weight: 600;
  }

  p {
    margin: 4px 0 0;
    font-size: 12.5px;
    line-height: 1.55;
  }

  .compact .act {
    margin-left: auto;
  }

  p :global(code) {
    font-family: var(--mono);
    font-size: 12px;
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--surface-2);
  }
</style>
