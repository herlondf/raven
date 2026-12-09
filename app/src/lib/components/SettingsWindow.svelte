<script lang="ts">
  // Ajustes numa janela centrada e não modal (como a do Spider): título e × no alto,
  // seções à esquerda (214px), uma seção por vez à direita. Esc fecha.
  import Icon from "./Icon.svelte";
  import SettingsView from "$lib/views/SettingsView.svelte";
  import { SECTIONS, settingsWin } from "$lib/settings-window.svelte";
  import { store } from "$lib/store.svelte";
  import { setup } from "$lib/setup.svelte";
  import { t } from "$lib/i18n.svelte";

  const sections = $derived(SECTIONS.filter(([, , , ws]) => !ws || store.workspace));
  // Seção que precisa de workspace, sem workspace aberto: volta para a primeira.
  const current = $derived(sections.some(([id]) => id === settingsWin.section) ? settingsWin.section : sections[0][0]);

  let body = $state<HTMLElement | null>(null);
  let win = $state<HTMLElement | null>(null);

  // Trocou de seção: volta ao topo.
  $effect(() => {
    void current;
    body?.scrollTo({ top: 0 });
  });

  // Ao abrir, o foco vai para a janela (Esc e as setas funcionam sem clicar).
  $effect(() => {
    if (settingsWin.open) queueMicrotask(() => win?.querySelector<HTMLElement>(".nav button[aria-current]")?.focus());
  });

  function onKeydown(e: KeyboardEvent) {
    if (!settingsWin.open || e.key !== "Escape") return;
    // Esc de outra janela por cima (paleta, menu, diálogos) é dela.
    if (store.dialog || store.palette || store.menu || setup.open || settingsWin.recording) return;
    if (store.codeFor || store.compareFor || store.gitOpen) return;
    e.preventDefault();
    settingsWin.close();
  }

  function navKey(e: KeyboardEvent) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const i = sections.findIndex(([id]) => id === current);
    const next = sections[(i + (e.key === "ArrowDown" ? 1 : -1) + sections.length) % sections.length];
    settingsWin.section = next[0];
    e.preventDefault();
    queueMicrotask(() => win?.querySelector<HTMLElement>(".nav button[aria-current]")?.focus());
  }
</script>

<!-- Na captura: vê a paleta/menu/diálogo ainda abertos antes que o Esc deles os feche. -->
<svelte:window onkeydowncapture={onKeydown} />

{#if settingsWin.open}
  <div class="win" role="dialog" aria-modal="false" aria-labelledby="settings-title" bind:this={win} data-testid="settings-window">
    <header>
      <h2 id="settings-title">{t("Ajustes")}</h2>
      <button class="close" onclick={() => settingsWin.close()} aria-label={t("Fechar")} title={t("Fechar (Esc)")} data-testid="settings-close"><Icon name="x" size={16} /></button>
    </header>
    <div class="cols">
      <nav class="nav" aria-label={t("Seções dos ajustes")}>
        {#each sections as [id, label, icon] (id)}
          <button
            class:active={current === id}
            aria-current={current === id ? "page" : undefined}
            onclick={() => (settingsWin.section = id)}
            onkeydown={navKey}
            data-testid="settings-nav-{id}"
          >
            <Icon name={icon} size={15} /><span>{t(label)}</span>
          </button>
        {/each}
      </nav>
      <div class="body" bind:this={body}>
        <SettingsView section={current} />
      </div>
    </div>
  </div>
{/if}

<style>
  .win {
    position: fixed;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    z-index: 45;
    display: flex;
    flex-direction: column;
    width: clamp(560px, calc(100vw / var(--zoom, 1) - 48px), 880px);
    height: clamp(320px, calc(75vh / var(--zoom, 1)), 760px);
    background: var(--window);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-large);
    box-shadow: var(--shadow);
    overflow: hidden;
  }

  header {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    height: 44px;
    border-bottom: 1px solid var(--border);
  }

  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
  }

  .close {
    position: absolute;
    right: 8px;
    top: 50%;
    transform: translateY(-50%);
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--muted);
  }

  .close:hover {
    background: var(--btn);
    color: var(--text);
  }

  .cols {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 214px minmax(0, 1fr);
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 10px 8px;
    overflow: auto;
    border-right: 1px solid var(--border);
  }

  .nav button {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
    height: var(--row-h);
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--text);
    font: inherit;
    text-align: left;
  }

  .nav button span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .nav button :global(svg) {
    flex: none;
    color: var(--muted);
  }

  .nav button:hover {
    background: var(--btn);
  }

  .nav button.active {
    background: var(--selection-bg);
    color: var(--selection-fg);
  }

  .nav button.active :global(svg) {
    color: inherit;
  }

  .body {
    overflow: auto;
    padding: 14px 18px 20px;
  }
</style>
