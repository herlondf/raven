<script lang="ts">
  import { store } from "$lib/store.svelte";
  import { t } from "$lib/i18n.svelte";

  let input = $state<HTMLInputElement | null>(null);
  let okBtn = $state<HTMLButtonElement | null>(null);

  $effect(() => {
    if (store.dialog) (input ?? okBtn)?.focus();
    input?.select();
  });

  function submit(e: Event) {
    e.preventDefault();
    const d = store.dialog;
    if (!d) return;
    if (d.kind === "prompt" && !d.value.trim()) return;
    store.closeDialog(d.kind === "prompt" ? d.value.trim() : "ok");
  }
</script>

{#if store.dialog}
  {@const d = store.dialog}
  <div class="backdrop" role="presentation" onclick={() => store.closeDialog(null)}></div>
  <div class="modal" role="dialog" aria-modal="true" aria-label={d.title} data-testid="dialog">
  <form onsubmit={submit}>
    <p class="title">{d.title}</p>
    {#if d.kind === "prompt"}
      <input
        class="field"
        bind:this={input}
        bind:value={d.value}
        spellcheck="false"
        onkeydown={(e) => e.key === "Escape" && store.closeDialog(null)}
        data-testid="dialog-input"
      />
    {/if}
    <div class="actions">
      <button type="button" class="btn" onclick={() => store.closeDialog(null)} data-testid="dialog-cancel">{t("Cancelar")}</button>
      <button type="submit" class="btn primary" class:danger={d.danger} bind:this={okBtn} data-testid="dialog-ok">
        {d.okLabel}
      </button>
    </div>
  </form>
  </div>
{/if}

<svelte:window onkeydown={(e) => store.dialog && e.key === "Escape" && store.closeDialog(null)} />

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.45);
    backdrop-filter: blur(2px);
    z-index: 50;
    animation: fade 0.12s ease-out;
  }

  .modal {
    position: fixed;
    top: 18vh;
    left: 50%;
    transform: translateX(-50%);
    width: min(440px, 90vw);
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-large);
    padding: 20px;
    z-index: 51;
    box-shadow: var(--shadow);
    animation: pop 0.12s ease-out;
  }

  @keyframes fade {
    from {
      opacity: 0;
    }
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: translateX(-50%) translateY(-6px) scale(0.98);
    }
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .title {
    margin: 0;
    font-weight: 600;
    font-size: 14.5px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .danger {
    background: var(--danger) !important;
    border-color: var(--danger) !important;
    color: #fff !important;
  }
</style>
