<script lang="ts">
  import type { Row } from "$lib/types";

  let {
    rows = $bindable(),
    testid,
    keyPlaceholder = "Nome",
    valuePlaceholder = "Valor",
    onchange,
  }: {
    rows: Row[];
    testid: string;
    keyPlaceholder?: string;
    valuePlaceholder?: string;
    onchange?: () => void;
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
  {#each rows as row, i (i)}
    {@const isLast = i === rows.length - 1}
    <div class="row">
      <input
        class="field mono"
        placeholder={keyPlaceholder}
        spellcheck="false"
        bind:value={row.key}
        oninput={onchange}
        data-testid="{testid}-key-{i}"
      />
      <input
        class="field mono"
        placeholder={valuePlaceholder}
        spellcheck="false"
        bind:value={row.value}
        oninput={onchange}
        data-testid="{testid}-value-{i}"
      />
      <button
        class="remove"
        title="Remover"
        aria-label="Remover linha"
        disabled={isLast}
        onclick={() => remove(i)}
        data-testid="{testid}-remove-{i}">×</button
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

  .row {
    display: grid;
    grid-template-columns: minmax(120px, 1fr) 2fr 28px;
    gap: 6px;
  }

  .remove {
    border: 0;
    background: none;
    color: var(--muted);
    font-size: 18px;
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
