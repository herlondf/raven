<script lang="ts">
  // Ajustes › Atalhos: cada ação com as teclas atuais. Clicar numa tecla grava outra
  // ("Pressione as teclas…", Esc cancela); "+" acrescenta; avisa quando a tecla já tem dono.
  import Icon from "./Icon.svelte";
  import { KEYMAP, bindings, comboFromEvent, conflicts, display, isCustom, resetAll, setBindings } from "$lib/keymap";
  import { settingsWin } from "$lib/settings-window.svelte";
  import { t } from "$lib/i18n.svelte";

  let filter = $state("");
  /** Muda a cada troca, para redesenhar (o keymap guarda fora do Svelte). */
  let version = $state(0);
  /** Gravando: ação e posição (-1 = nova tecla). */
  let rec = $state<{ id: string; index: number } | null>(null);

  const rows = $derived.by(() => {
    void version;
    const q = filter.trim().toLowerCase();
    return KEYMAP.map((a) => ({ ...a, keys: bindings(a.id), custom: isCustom(a.id) })).filter(
      (a) => !q || t(a.label).toLowerCase().includes(q) || a.keys.some((k) => display(k).toLowerCase().includes(q)),
    );
  });

  function start(id: string, index: number) {
    rec = { id, index };
    settingsWin.recording = true;
  }

  function stop() {
    rec = null;
    // Só depois deste evento: os outros ouvintes (Esc fecha a janela, atalhos globais)
    // ainda veem que estava gravando e ignoram a tecla.
    setTimeout(() => (settingsWin.recording = false));
  }

  function onRecordKey(e: KeyboardEvent) {
    if (!rec) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.key === "Escape") return stop();
    const combo = comboFromEvent(e);
    if (!combo) return;
    const keys = [...bindings(rec.id)];
    if (rec.index < 0) {
      if (!keys.includes(combo)) keys.push(combo);
    } else keys[rec.index] = combo;
    setBindings(rec.id, [...new Set(keys)]);
    version++;
    stop();
  }

  function remove(id: string, index: number) {
    const keys = bindings(id).filter((_, i) => i !== index);
    setBindings(id, keys);
    version++;
  }

  function restore(id: string) {
    setBindings(id, null);
    version++;
  }

  function restoreAll() {
    resetAll();
    version++;
  }

  $effect(() => () => {
    settingsWin.recording = false;
  });
</script>

<svelte:window onkeydowncapture={onRecordKey} />

<p class="hint">{t("Clique numa tecla para trocar. Vale só nesta máquina.")}</p>
<div class="bar">
  <label class="filter">
    <Icon name="search" size={14} />
    <input bind:value={filter} placeholder={t("Filtrar atalhos")} spellcheck="false" data-testid="shortcuts-filter" />
  </label>
  <span class="spacer"></span>
  <button class="btn" onclick={restoreAll} data-testid="shortcuts-reset-all">{t("Restaurar todos")}</button>
</div>

<div class="grid" data-testid="shortcuts">
  {#each rows as a (a.id)}
    {@const clash = [...new Set(a.keys.flatMap((k) => conflicts(k, a.id)))]}
    <span class="label">{t(a.label)}</span>
    <div class="keys">
      {#each a.keys as k, i (k)}
        <span class="cap-wrap">
          <button
            class="cap"
            class:rec={rec?.id === a.id && rec.index === i}
            onclick={() => start(a.id, i)}
            title={t("Clique para trocar")}
          >{rec?.id === a.id && rec.index === i ? t("Pressione as teclas…") : display(k)}</button>
          <button class="x" onclick={() => remove(a.id, i)} aria-label={t("Tirar")} title={t("Tirar")}><Icon name="x" size={10} /></button>
        </span>
      {/each}
      {#if rec?.id === a.id && rec.index < 0}
        <span class="cap rec">{t("Pressione as teclas…")}</span>
      {:else}
        <button class="add" onclick={() => start(a.id, -1)} aria-label={t("Acrescentar tecla")} title={t("Acrescentar tecla")}><Icon name="plus" size={12} /></button>
      {/if}
      {#if a.custom}
        <button class="link" onclick={() => restore(a.id)}>{t("Restaurar padrão")}</button>
      {/if}
    </div>
    {#if clash.length}
      <span></span>
      <span class="warn"><Icon name="warning" size={12} />{t("Também usado por: {acoes}", { acoes: clash.map((c) => t(c.label)).join(", ") })}</span>
    {/if}
  {/each}
</div>

<style>
  .hint {
    margin: 0 0 10px;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
  }

  .filter {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 240px;
    height: var(--control-h);
    padding: 0 8px;
    border: 1px solid var(--field-border, transparent);
    border-radius: var(--radius);
    background: var(--field);
    color: var(--faint);
  }

  .filter:focus-within {
    border-color: var(--accent);
  }

  .filter input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: none;
    color: var(--text);
  }

  .grid {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    align-items: center;
    gap: 6px 16px;
  }

  .keys {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }

  .cap-wrap {
    position: relative;
    display: inline-flex;
  }

  .cap {
    font-family: var(--mono);
    font-size: 11.5px;
    padding: 1px 6px;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: var(--surface-2);
    color: var(--text);
  }

  .cap:hover {
    border-color: var(--border-strong);
  }

  .cap.rec {
    border-color: var(--accent);
    color: var(--accent-fg);
    font-family: var(--font);
  }

  .x {
    position: absolute;
    top: -5px;
    right: -5px;
    display: none;
    place-items: center;
    width: 14px;
    height: 14px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--btn-active);
    color: var(--text);
  }

  .cap-wrap:hover .x,
  .x:focus-visible {
    display: grid;
  }

  .add {
    display: inline-grid;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: none;
    color: var(--muted);
  }

  .add:hover {
    background: var(--btn);
    color: var(--text);
  }

  .link {
    margin-left: 6px;
    border: 0;
    background: none;
    padding: 0;
    color: var(--accent-fg);
    font-size: 12.5px;
  }

  .warn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-top: -2px;
    font-size: 12px;
    color: var(--warn);
  }
</style>
