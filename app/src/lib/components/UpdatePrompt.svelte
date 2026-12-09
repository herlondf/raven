<script lang="ts">
  // Aviso de versão nova (canto de baixo, à esquerda): não bloqueia a tela.
  // Estado e ações em $lib/update.svelte.
  import Icon from "./Icon.svelte";
  import { updater } from "$lib/update.svelte";
  import { t } from "$lib/i18n.svelte";

  const info = $derived(updater.info);
  const pct = $derived(updater.fraction === null ? null : Math.round(updater.fraction * 100));
</script>

{#if info}
  <div class="update" role="status" aria-live="polite" data-testid="update-prompt">
    <div class="head">
      <span class="ic"><Icon name="sparkle" size={18} /></span>
      <div class="body">
        {#if updater.phase === "ready"}
          <span class="title">{t("Raven {v} instalado", { v: info.latest })}</span>
          <span class="detail">{t("Reinicie para usar a versão nova.")}</span>
        {:else}
          <span class="title">{t("Raven {v} disponível", { v: info.latest })}</span>
          <span class="detail">
            {t("Você está na versão {v}.", { v: info.current })}
            {#if info.install === "manual"}{t("Esta instalação se atualiza pelo pacote novo, na página da release.")}{/if}
          </span>
        {/if}
      </div>
      {#if updater.phase !== "downloading"}
        <button class="close" onclick={() => updater.close()} aria-label={t("Fechar")}><Icon name="x" size={12} /></button>
      {/if}
    </div>

    {#if updater.phase === "downloading"}
      <div class="bar" class:busy={pct === null}><span style:width="{pct ?? 30}%"></span></div>
      <div class="row">
        <span class="muted">{pct === null ? t("Baixando…") : t("Baixando… {n}%", { n: pct })}</span>
        <span class="spacer"></span>
        <button class="btn" onclick={() => updater.cancel()}>{t("Cancelar")}</button>
      </div>
    {:else}
      {#if updater.phase === "failed"}
        <span class="error">{t("A atualização falhou: {e}", { e: updater.error })}</span>
      {/if}
      <div class="row">
        <button class="link" onclick={() => updater.notes()} data-testid="update-notes">
          {t("Ver novidades")}<Icon name="arrow-up-right" size={11} />
        </button>
        <span class="spacer"></span>
        {#if updater.phase === "ready"}
          <button class="btn" onclick={() => updater.close()}>{t("Mais tarde")}</button>
          <button class="btn primary" onclick={() => updater.restart()} data-testid="update-restart">{t("Reiniciar agora")}</button>
        {:else}
          <button class="btn" onclick={() => updater.later()} data-testid="update-later">{t("Mais tarde")}</button>
          <button class="btn primary" onclick={() => updater.install()} data-testid="update-now">
            {updater.phase === "failed" ? t("Tentar de novo") : t("Atualizar agora")}
          </button>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .update {
    position: fixed;
    left: 12px;
    bottom: calc(28px + 8px);
    z-index: 60;
    width: min(360px, calc(100vw - 24px));
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border-radius: var(--radius-large);
    background: var(--window);
    border: 1px solid var(--border-strong);
    box-shadow:
      inset 3px 0 0 var(--accent-fg),
      var(--shadow-popup);
    font-size: 13px;
    animation: slide 0.16s ease-out;
  }

  @keyframes slide {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }

  .head {
    display: flex;
    gap: 10px;
    align-items: flex-start;
  }

  .ic {
    display: inline-flex;
    color: var(--accent-fg);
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

  .detail,
  .muted {
    font-size: 11.5px;
    color: var(--muted);
  }

  .error {
    font-size: 11.5px;
    color: var(--danger);
    overflow-wrap: anywhere;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .spacer {
    flex: 1;
  }

  .link {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    border: 0;
    background: none;
    padding: 0 2px;
    color: var(--accent-fg);
    font-weight: 600;
  }

  .link:hover {
    text-decoration: underline;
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

  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--btn);
    overflow: hidden;
  }

  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.15s linear;
  }

  .bar.busy span {
    animation: busy 1.2s ease-in-out infinite;
  }

  @keyframes busy {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .update,
    .bar.busy span {
      animation: none;
    }
  }
</style>
