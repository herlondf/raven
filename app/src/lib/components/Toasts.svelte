<script lang="ts">
  import { store } from "$lib/store.svelte";
</script>

<div class="toasts" aria-live="polite">
  {#each store.toasts as t (t.id)}
    <div class="toast {t.kind}" role={t.kind === "error" ? "alert" : "status"} data-testid="toast-{t.kind}">
      <span>{t.text}</span>
      <button onclick={() => store.dismiss(t.id)} aria-label="Fechar">×</button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 60;
    max-width: min(460px, 80vw);
  }

  .toast {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    justify-content: space-between;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-left: 3px solid var(--accent);
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.15);
    font-size: 13px;
    word-break: break-word;
  }

  .toast.ok {
    border-left-color: var(--ok);
  }

  .toast.error {
    border-left-color: var(--danger);
  }

  .toast button {
    border: 0;
    background: none;
    color: var(--muted);
    font-size: 16px;
    line-height: 1;
  }
</style>
