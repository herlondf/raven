<script lang="ts">
  import Icon from "./Icon.svelte";
  import { store } from "$lib/store.svelte";

  const ICON = { ok: "check-circle", error: "warning", info: "info" } as const;
</script>

<div class="toasts" aria-live="polite">
  {#each store.toasts as t (t.id)}
    <div class="toast {t.kind}" role={t.kind === "error" ? "alert" : "status"} data-testid="toast-{t.kind}">
      <span class="ic"><Icon name={ICON[t.kind]} size={17} /></span>
      <span class="text">{t.text}</span>
      {#if t.action}
        {@const action = t.action}
        <button
          class="action"
          onclick={() => {
            store.dismiss(t.id);
            action.run();
          }}
          data-testid="toast-action">{action.label}</button
        >
      {/if}
      <button class="close" onclick={() => store.dismiss(t.id)} aria-label="Fechar"><Icon name="x" size={13} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 36px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 60;
    max-width: min(440px, 80vw);
  }

  .toast {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 10px 10px 12px;
    border-radius: var(--radius-large);
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow);
    font-size: 13px;
    word-break: break-word;
    animation: slide 0.16s ease-out;
  }

  @keyframes slide {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }

  .ic {
    display: inline-flex;
    color: var(--accent-fg);
    margin-top: 1px;
  }

  .ok .ic {
    color: var(--ok);
  }

  .error .ic {
    color: var(--danger);
  }

  .text {
    flex: 1;
    padding-top: 1px;
  }

  .action {
    border: 0;
    background: none;
    color: var(--accent-fg);
    font-weight: 600;
    padding: 1px 4px;
    border-radius: 4px;
  }

  .action:hover {
    background: var(--accent-soft);
  }

  .close {
    display: inline-flex;
    border: 0;
    background: none;
    color: var(--muted);
    padding: 3px;
    border-radius: 4px;
  }

  .close:hover {
    color: var(--text);
    background: var(--surface-3);
  }
</style>
