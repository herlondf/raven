<script lang="ts">
  // Avisos no canto de baixo, à direita (lógica de tempo e limite em store.toast).
  import Icon from "./Icon.svelte";
  import { store, type Toast } from "$lib/store.svelte";
  import { t } from "$lib/i18n.svelte";

  const ICON = { ok: "check-circle", error: "warning", info: "info" } as const;

  /** Id do aviso cujo texto acabou de ser copiado (troca o rótulo por um instante). */
  let copied = $state<number | null>(null);

  function split(text: string): [string, string] {
    const i = text.indexOf("\n");
    return i < 0 ? [text, ""] : [text.slice(0, i), text.slice(i + 1).trim()];
  }

  async function copy(toast: Toast) {
    try {
      await navigator.clipboard.writeText(toast.text);
      copied = toast.id;
      setTimeout(() => copied === toast.id && (copied = null), 1500);
    } catch {
      // Sem acesso à área de transferência: não há o que fazer aqui.
    }
  }
</script>

<div class="toasts" aria-live="polite">
  {#each store.toasts as toast (toast.id)}
    {@const [title, detail] = split(toast.text)}
    {#key toast.bump ?? 0}
      <div
        class="toast {toast.kind}"
        class:leaving={toast.leaving}
        role={toast.kind === "error" ? "alert" : "status"}
        onmouseenter={() => store.holdToast(toast.id)}
        onmouseleave={() => store.armToast(toast.id)}
        data-testid="toast-{toast.kind}"
      >
        <span class="ic"><Icon name={ICON[toast.kind]} size={18} /></span>
        <div class="body">
          <span class="title">{title}</span>
          {#if detail}<span class="detail">{detail}</span>{/if}
        </div>
        {#if toast.action}
          {@const action = toast.action}
          <button
            class="act"
            onclick={() => {
              store.dismiss(toast.id);
              action.run();
            }}
            data-testid="toast-action">{action.label}</button
          >
        {/if}
        {#if toast.kind === "error"}
          <button class="act" onclick={() => copy(toast)} data-testid="toast-copy">
            {copied === toast.id ? t("Copiado") : t("Copiar")}
          </button>
        {/if}
        <button class="close" onclick={() => store.dismiss(toast.id)} aria-label={t("Fechar")}><Icon name="x" size={12} /></button>
      </div>
    {/key}
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 12px;
    bottom: calc(28px + 8px);
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 60;
    width: min(340px, calc(100vw - 24px));
  }

  .toast {
    --kind: var(--accent-fg);
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 8px 10px 12px;
    border-radius: var(--radius-large);
    background: var(--window);
    border: 1px solid var(--border-strong);
    /* Borda colorida de 3 px à esquerda, dentro do contorno. */
    box-shadow:
      inset 3px 0 0 var(--kind),
      var(--shadow-popup);
    font-size: 13px;
    overflow-wrap: anywhere;
    transition: opacity 0.4s ease;
    animation: slide 0.16s ease-out;
  }

  .toast.ok {
    --kind: var(--ok);
  }

  .toast.error {
    --kind: var(--danger);
  }

  .toast.leaving {
    opacity: 0;
  }

  @keyframes slide {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }

  .ic {
    display: inline-flex;
    color: var(--kind);
  }

  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-top: 1px;
  }

  .title {
    font-weight: 600;
  }

  .detail {
    font-size: 11.5px;
    color: var(--muted);
    white-space: pre-line;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    overflow: hidden;
  }

  .act {
    flex: none;
    height: 20px;
    border: 0;
    background: none;
    color: var(--accent-fg);
    font-weight: 600;
    padding: 0 5px;
    border-radius: 4px;
  }

  .act:hover {
    background: var(--btn);
  }

  .close {
    flex: none;
    display: inline-grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border: 0;
    background: none;
    color: var(--muted);
    border-radius: 4px;
  }

  .close:hover {
    color: var(--text);
    background: var(--btn);
  }

  @media (prefers-reduced-motion: reduce) {
    .toast {
      animation: none;
    }
  }
</style>
