<script lang="ts">
  // Menu de contexto global (store.menu): botão direito na árvore, nas abas etc.
  // Setas navegam, Enter executa, Esc fecha.
  import Icon from "./Icon.svelte";
  import { store, type MenuItem } from "$lib/store.svelte";
  import { tick } from "svelte";

  let el = $state<HTMLDivElement | null>(null);
  let pos = $state({ x: 0, y: 0 });

  $effect(() => {
    const m = store.menu;
    if (!m) return;
    pos = { x: m.x, y: m.y };
    tick().then(() => {
      if (!el) return;
      // Não deixa sair da janela.
      const r = el.getBoundingClientRect();
      pos = {
        x: Math.min(m.x, window.innerWidth - r.width - 8),
        y: m.y + r.height > window.innerHeight - 8 ? Math.max(8, m.y - r.height) : m.y,
      };
      el.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    });
  });

  function run(item: MenuItem) {
    store.menu = null;
    item.run?.();
  }

  function onKey(e: KeyboardEvent) {
    if (!store.menu) return;
    if (e.key === "Escape") {
      store.menu = null;
      e.preventDefault();
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const items = [...(el?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
    const i = items.indexOf(document.activeElement as HTMLButtonElement);
    const next = e.key === "ArrowDown" ? (i + 1) % items.length : (i - 1 + items.length) % items.length;
    items[next]?.focus();
  }
</script>

<svelte:window onkeydown={onKey} onresize={() => (store.menu = null)} />

{#if store.menu}
  <div class="catcher" role="presentation" onpointerdown={() => (store.menu = null)} oncontextmenu={(e) => { e.preventDefault(); store.menu = null; }}></div>
  <div class="menu" role="menu" bind:this={el} style:left="{pos.x}px" style:top="{pos.y}px" data-testid="context-menu">
    {#each store.menu.items as item (item.label)}
      {#if item.separator}<div class="sep" role="separator"></div>{/if}
      <button
        role="menuitem"
        class:danger={item.danger}
        disabled={item.disabled}
        onclick={() => run(item)}
        data-testid="menu-{item.label}"
      >
        <span class="ic">{#if item.icon}<Icon name={item.icon} size={15} />{/if}</span>
        <span class="label">{item.label}</span>
        {#if item.shortcut}<span class="sc">{item.shortcut}</span>{/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .catcher {
    position: fixed;
    inset: 0;
    z-index: 70;
  }

  .menu {
    position: fixed;
    z-index: 71;
    min-width: 210px;
    padding: 4px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-large);
    box-shadow: var(--shadow);
    display: flex;
    flex-direction: column;
    animation: pop 0.08s ease-out;
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.97);
    }
  }

  button {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: left;
    font-size: 13px;
  }

  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--accent-soft);
    outline: none;
  }

  button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .ic {
    width: 16px;
    display: inline-flex;
    color: var(--muted);
  }

  .label {
    flex: 1;
    white-space: nowrap;
  }

  .sc {
    margin-left: 16px;
    white-space: nowrap;
    font-size: 11px;
    color: var(--faint);
    font-family: var(--mono);
  }

  .danger,
  .danger .ic {
    color: var(--danger);
  }

  .sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--border);
  }
</style>
