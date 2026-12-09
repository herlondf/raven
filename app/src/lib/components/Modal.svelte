<script lang="ts">
  // Diálogo central (store.ask / store.confirm), no molde do Spider: 460 px,
  // título 17 px, linha de detalhe opcional, botões à direita com o principal
  // por último. Enter confirma, exceto quando é destrutivo; Esc e clique fora cancelam.
  import { store } from "$lib/store.svelte";
  import { t } from "$lib/i18n.svelte";

  let input = $state<HTMLInputElement | null>(null);
  let okBtn = $state<HTMLButtonElement | null>(null);
  let cancelBtn = $state<HTMLButtonElement | null>(null);

  $effect(() => {
    const d = store.dialog;
    if (!d) return;
    // Destrutivo: o foco fica no Cancelar, para Enter/Espaço não apagarem nada sem querer.
    (input ?? (d.danger ? cancelBtn : okBtn))?.focus();
    input?.select();
  });

  function submit(e: Event) {
    e.preventDefault();
    const d = store.dialog;
    if (!d) return;
    if (d.kind === "prompt" && !d.value.trim()) return;
    store.closeDialog(d.kind === "prompt" ? d.value.trim() : "ok");
  }

  function onKey(e: KeyboardEvent) {
    if (!store.dialog) return;
    if (e.key === "Escape") return store.closeDialog(null);
    // Num diálogo destrutivo, Enter não confirma: só aciona o botão que estiver
    // com o foco (Cancelar por padrão; o de confirmar só se a pessoa der Tab até ele).
    if (e.key === "Enter" && store.dialog?.danger && !(e.target instanceof HTMLButtonElement)) e.preventDefault();
  }
</script>

{#if store.dialog}
  {@const d = store.dialog}
  <div class="backdrop" role="presentation" onclick={() => store.closeDialog(null)}></div>
  <div class="modal" role="dialog" aria-modal="true" aria-label={d.title} data-testid="dialog">
    <form onsubmit={submit}>
      <div class="head">
        <p class="title">{d.title}</p>
        {#if d.detail}<p class="detail" data-testid="dialog-detail">{d.detail}</p>{/if}
      </div>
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
        <button type="button" class="btn wide" bind:this={cancelBtn} onclick={() => store.closeDialog(null)} data-testid="dialog-cancel">{t("Cancelar")}</button>
        <button type="submit" class="btn wide {d.danger ? 'danger' : 'primary'}" bind:this={okBtn} data-testid="dialog-ok">
          {d.okLabel}
        </button>
      </div>
    </form>
  </div>
{/if}

<svelte:window onkeydown={onKey} />

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.4);
    z-index: 50;
    animation: fade 0.12s ease-out;
  }

  .modal {
    position: fixed;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: min(460px, 90vw);
    max-height: calc(100vh - 40px);
    overflow: auto;
    background: var(--window);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-large);
    padding: 18px;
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
      transform: translate(-50%, -50%) scale(0.98);
    }
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .head {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .title {
    margin: 0;
    font-weight: 600;
    font-size: 17px;
    line-height: 1.3;
  }

  .detail {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
  }

  .field {
    width: 100%;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }

  @media (prefers-reduced-motion: reduce) {
    .modal,
    .backdrop {
      animation: none;
    }
  }
</style>
