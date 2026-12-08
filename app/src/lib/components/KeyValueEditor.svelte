<script lang="ts">
  import Icon from "./Icon.svelte";
  import VarInput from "./VarInput.svelte";
  import type { Row } from "$lib/types";

  let {
    rows = $bindable(),
    testid,
    keyPlaceholder = "Nome",
    valuePlaceholder = "Valor",
    onchange,
    vars = true,
  }: {
    rows: Row[];
    testid: string;
    keyPlaceholder?: string;
    valuePlaceholder?: string;
    onchange?: () => void;
    /** Destaca e autocompleta {{variáveis}} nos valores. */
    vars?: boolean;
  } = $props();

  // Sempre existe uma linha vazia no fim para digitar a próxima.
  $effect(() => {
    const last = rows[rows.length - 1];
    if (!last || last.key !== "" || last.value !== "") rows.push({ key: "", value: "" });
  });

  function remove(i: number) {
    rows.splice(i, 1);
    onchange?.();
  }
</script>

<div class="kv" data-testid={testid}>
  {#if rows.length > 1}
    <div class="head" aria-hidden="true"><span>{keyPlaceholder}</span><span>{valuePlaceholder}</span><span></span></div>
  {/if}
  {#each rows as row, i (i)}
    {@const isLast = i === rows.length - 1}
    <div class="row" class:last={isLast}>
      <input
        class="field mono"
        placeholder={keyPlaceholder}
        spellcheck="false"
        bind:value={row.key}
        oninput={onchange}
        data-testid="{testid}-key-{i}"
      />
      {#if vars}
        <VarInput bind:value={row.value} placeholder={valuePlaceholder} oninput={onchange} testid="{testid}-value-{i}" />
      {:else}
        <input class="field mono" placeholder={valuePlaceholder} spellcheck="false" bind:value={row.value} oninput={onchange} data-testid="{testid}-value-{i}" />
      {/if}
      <button
        class="remove"
        title="Remover"
        aria-label="Remover linha"
        disabled={isLast}
        onclick={() => remove(i)}
        data-testid="{testid}-remove-{i}"><Icon name="trash" size={14} /></button
      >
    </div>
  {/each}
</div>

<style>
  .kv {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px;
  }

  .head,
  .row {
    display: grid;
    grid-template-columns: minmax(110px, 1fr) 2fr 28px;
    gap: 6px;
  }

  .head {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--faint);
    padding: 0 2px;
  }

  .row.last :global(.field) {
    opacity: 0.75;
  }

  .row.last :global(.field:focus),
  .row.last :global(.field:focus-within) {
    opacity: 1;
  }

  .remove {
    display: grid;
    place-items: center;
    border: 0;
    background: none;
    color: var(--faint);
    border-radius: var(--radius);
  }

  .remove:hover:not(:disabled) {
    color: var(--danger);
    background: var(--surface-2);
  }

  .remove:disabled {
    visibility: hidden;
  }
</style>
