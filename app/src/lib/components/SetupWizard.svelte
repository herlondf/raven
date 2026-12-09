<script lang="ts">
  // Assistente de primeira execução: idioma e tema, conta Google, IA, ligar outras
  // IAs pelo MCP, workspace e pronto. Todo passo dá para pular; fechar no meio
  // reabre no mesmo passo.
  import { setup, STEPS, type Step } from "$lib/setup.svelte";
  import { store } from "$lib/store.svelte";
  import { cloud } from "$lib/cloud.svelte";
  import { assistant } from "$lib/assistant.svelte";
  import { ui } from "$lib/ui.svelte";
  import { i18n, t } from "$lib/i18n.svelte";
  import { api } from "$lib/api";
  import { create, importAny, open as openWs, sample } from "$lib/workspace-actions";
  import Icon from "./Icon.svelte";
  import AccountCard from "./AccountCard.svelte";
  import AiSettings from "./AiSettings.svelte";

  const TITLES: Record<Step, [string, string]> = {
    welcome: ["Boas-vindas", "globe"],
    account: ["Conta e sincronização", "cloud-check"],
    ai: ["Inteligência artificial", "sparkle"],
    mcp: ["Outras IAs (MCP)", "plug"],
    workspace: ["Workspace", "folder-open"],
    ready: ["Pronto", "check"],
  };

  const id = $derived(STEPS[setup.step]);
  let copied = $state(false);

  /** Passo já configurado (ganha o ✓ na lista). */
  function configured(s: Step): boolean {
    switch (s) {
      case "welcome":
        return setup.step > 0;
      case "account":
        return !!cloud.state?.signed_in;
      case "ai":
        return !!assistant.settings?.enabled;
      case "mcp":
        return !!store.mcp?.enabled;
      case "workspace":
        return !!store.workspace;
      case "ready":
        return false;
    }
  }

  async function setMcp(on: boolean) {
    await store.attempt(async () => {
      store.mcp = await api.setMcp(on, store.mcp?.port ?? 7717);
    });
  }

  function copyCmd() {
    const m = store.mcp;
    if (!m?.url) return;
    navigator.clipboard.writeText(`claude mcp add --transport http raven ${m.url} --header "Authorization: Bearer ${m.token}"`);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  async function ws(action: () => Promise<void>) {
    await action();
    if (store.workspace) setup.next();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      setup.later();
    } else if (e.altKey && e.key === "ArrowRight") {
      e.preventDefault();
      if (STEPS[setup.step] === "ready") setup.finish();
      else setup.next();
    } else if (e.altKey && e.key === "ArrowLeft") {
      e.preventDefault();
      setup.go(setup.step - 1);
    }
  }

  const SHORTCUTS: [string, string][] = [
    ["Ctrl K", "Paleta de comandos"],
    ["Ctrl P", "Abrir requisição pelo nome"],
    ["Ctrl Shift I", "Assistente de IA"],
    ["Ctrl Enter", "Enviar a requisição"],
    ["Ctrl 8", "Ajustes"],
  ];
</script>

<svelte:window onkeydown={(e) => setup.open && onKey(e)} />

{#if setup.open}
  <div class="backdrop" role="dialog" aria-modal="true" aria-labelledby="setup-title" tabindex="-1" data-testid="setup">
    <div class="wizard">
      <header class="bar">
        <h2 id="setup-title">{t("Configurar o Raven")}</h2>
        <button class="close" onclick={() => setup.later()} title={t("Terminar depois")} aria-label={t("Terminar depois")} data-testid="setup-close"><Icon name="x" size={16} /></button>
      </header>

      <div class="cols">
        <nav class="steps" aria-label={t("Passos")}>
          <p class="count">{t("Passo {n} de {total}", { n: setup.step + 1, total: STEPS.length })}</p>
          <div class="progress" role="progressbar" aria-valuemin={1} aria-valuemax={STEPS.length} aria-valuenow={setup.step + 1}>
            <span style:width="{((setup.step + 1) / STEPS.length) * 100}%"></span>
          </div>
          {#each STEPS as s, i (s)}
            <button class="step" class:current={i === setup.step} aria-current={i === setup.step ? "step" : undefined} onclick={() => setup.go(i)} data-testid="setup-step-{s}">
              <Icon name={TITLES[s][1]} size={15} />
              <span class="step-label">{t(TITLES[s][0])}</span>
              {#if configured(s)}<span class="done" title={t("Configurado")}><Icon name="check" size={13} /></span>{/if}
            </button>
          {/each}
        </nav>

        <section class="page" data-testid="setup-page-{id}">
          <div class="body">
            {#if id === "welcome"}
              <div class="hero">
                <img src="/favicon.svg" alt="" width="72" height="72" />
                <div>
                  <h3 class="hero-title">{t("Boas-vindas ao Raven")}</h3>
                  <p>{t("Alguns passos e está tudo pronto. Dá para pular qualquer um e mudar depois nos Ajustes ou pela paleta (Ctrl+K → “Configurar o Raven”).")}</p>
                </div>
              </div>
              <p class="lead">{t("O Raven é um cliente de API: sem conta obrigatória, sem nuvem própria e sem propaganda. Suas collections são arquivos YAML, prontas para o git.")}</p>
              <div class="opt">
                <span class="label" id="setup-lang">{t("Idioma")}</span>
                <div class="segmented" role="radiogroup" aria-labelledby="setup-lang">
                  <button role="radio" aria-checked={i18n.choice === "system"} onclick={() => i18n.set("system")}>{t("Sistema")}</button>
                  <button role="radio" aria-checked={i18n.choice === "en"} onclick={() => i18n.set("en")}>English</button>
                  <button role="radio" aria-checked={i18n.choice === "pt"} onclick={() => i18n.set("pt")}>Português (Brasil)</button>
                </div>
              </div>
              <div class="opt">
                <span class="label" id="setup-theme">{t("Tema")}</span>
                <div class="segmented" role="radiogroup" aria-labelledby="setup-theme">
                  {#each [["system", "Sistema"], ["light", "Claro"], ["dark", "Escuro"], ["contrast", "Alto contraste"]] as [v, l] (v)}
                    <button role="radio" aria-checked={ui.theme === v} onclick={() => (ui.theme = v as typeof ui.theme)}>{t(l)}</button>
                  {/each}
                </div>
              </div>
              <div class="opt">
                <span class="label" id="setup-density">{t("Densidade")}</span>
                <div class="segmented" role="radiogroup" aria-labelledby="setup-density">
                  <button role="radio" aria-checked={ui.density === "compact"} onclick={() => (ui.density = "compact")}>{t("Compacta")}</button>
                  <button role="radio" aria-checked={ui.density === "comfortable"} onclick={() => (ui.density = "comfortable")}>{t("Confortável")}</button>
                </div>
              </div>
            {:else}
              <h3 class="title">{t(TITLES[id][0])}</h3>
              {#if id === "account"}
                <AccountCard />
                {#if cloud.state?.signed_in}<p class="ok-line"><Icon name="check" size={14} />{t("Pronto: os ajustes deste computador já entram na sincronização.")}</p>{/if}
              {:else if id === "ai"}
                <p class="lead">{t("O assistente conversa sobre suas APIs e cria, testa e documenta requisições, sempre pedindo o seu OK antes de mudar algo. Escolha um provedor ou pule: dá para ligar depois.")}</p>
                <AiSettings />
              {:else if id === "mcp"}
                <p class="lead">{t("Quer usar o Claude Code (ou outra IA com MCP) para mexer no Raven? Ligue o servidor MCP: ele escuta só neste computador e exige um token.")}</p>
                <label class="check">
                  <input type="checkbox" checked={store.mcp?.enabled} onchange={(e) => setMcp((e.currentTarget as HTMLInputElement).checked)} data-testid="setup-mcp" />
                  {t("Ligar o controle por IA (MCP)")}
                </label>
                {#if store.mcp?.running && store.mcp.url}
                  <p class="hint">{t("Para o Claude Code, rode no terminal:")}</p>
                  <div class="cmd">
                    <code class="mono">claude mcp add --transport http raven {store.mcp.url} --header "Authorization: Bearer …"</code>
                    <button class="btn" onclick={copyCmd}><Icon name="copy" size={13} />{copied ? t("Copiado") : t("Copiar comando")}</button>
                  </div>
                {/if}
              {:else if id === "workspace"}
                <p class="lead">{t("Um workspace é uma pasta com raven.yaml, collections em YAML e ambientes. Abra um que já existe, crie um novo ou importe do Postman, OpenAPI, Insomnia, Bruno ou HAR.")}</p>
                {#if store.workspace}<p class="ok-line"><Icon name="check" size={14} />{t("Aberto: {nome}", { nome: store.workspace.name })}</p>{/if}
                <div class="actions-grid">
                  <button class="tile card" onclick={() => ws(openWs)}><Icon name="folder-open" size={18} /><strong>{t("Abrir workspace")}</strong></button>
                  <button class="tile card" onclick={() => ws(create)}><Icon name="folder-plus" size={18} /><strong>{t("Criar workspace")}</strong></button>
                  <button class="tile card" onclick={() => ws(importAny)}><Icon name="import" size={18} /><strong>{t("Importar")}</strong></button>
                  <button class="tile card" onclick={() => ws(sample)}><Icon name="sparkle" size={18} /><strong>{t("Workspace de exemplo")}</strong></button>
                </div>
              {:else if id === "ready"}
                <p class="lead">{t("Tudo certo. O que ficou configurado:")}</p>
                <ul class="summary">
                  {#each STEPS.slice(1, -1) as s, i (s)}
                    <li>
                      <span class="state">{#if configured(s)}<Icon name="check" size={14} />{:else}–{/if}</span>
                      <span>{t(TITLES[s][0])}</span>
                      {#if !configured(s)}<span class="muted">{t("(pulado)")}</span><button class="btn" onclick={() => setup.go(i + 1)}>{t("Configurar")}</button>{/if}
                    </li>
                  {/each}
                </ul>
                <h4 class="sub">{t("Bom saber")}</h4>
                <dl class="keys">
                  {#each SHORTCUTS as [k, l] (k)}
                    <dt><kbd>{k.split(" ").join("+")}</kbd></dt>
                    <dd>{t(l)}</dd>
                  {/each}
                </dl>
              {/if}
            {/if}
          </div>

          <footer>
            <button class="btn" onclick={() => setup.later()} data-testid="setup-later">{t("Terminar depois")}</button>
            <span class="spacer"></span>
            {#if setup.step > 0}<button class="btn ghost" onclick={() => setup.go(setup.step - 1)}><Icon name="arrow-left" size={13} />{t("Voltar")}</button>{/if}
            {#if id === "ready"}
              <button class="btn primary wide" onclick={() => setup.finish()} data-testid="setup-finish">{t("Abrir o Raven")}</button>
            {:else}
              {#if setup.step > 0}<button class="btn" onclick={() => setup.skip()} data-testid="setup-skip">{t("Pular")}</button>{/if}
              <button class="btn primary wide" onclick={() => setup.next()} data-testid="setup-next">{t("Próximo")}<Icon name="arrow-right" size={13} /></button>
            {/if}
          </footer>
        </section>
      </div>
    </div>
  </div>
{/if}

<style>
  /* Sem desfoque e quase sem escurecer, como a janela do Spider. */
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.15);
  }

  .wizard {
    display: flex;
    flex-direction: column;
    width: clamp(560px, calc(100vw / var(--zoom, 1) - 80px), 900px);
    height: clamp(420px, calc(100vh / var(--zoom, 1) - 80px), 640px);
    background: var(--window);
    border: 1px solid var(--border);
    border-radius: var(--radius-large);
    box-shadow: var(--shadow);
    overflow: hidden;
  }

  /* Barra de título: nome centralizado e × (= terminar depois). */
  .bar {
    position: relative;
    flex: none;
    height: 44px;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--window) 92%, var(--text));
    border-bottom: 1px solid var(--border);
  }

  .bar h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
  }

  .close {
    position: absolute;
    right: 10px;
    top: 50%;
    transform: translateY(-50%);
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted);
  }

  .close:hover {
    background: var(--btn-hover);
    color: var(--text);
  }

  .cols {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 170px minmax(0, 1fr);
    gap: 12px;
    padding: 18px;
  }

  .steps {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-right: 10px;
    border-right: 1px solid var(--border);
    min-height: 0;
    overflow-y: auto;
  }

  .count {
    margin: 0 0 6px;
    font-size: 12px;
    color: var(--muted);
  }

  .progress {
    width: 160px;
    max-width: 100%;
    height: 4px;
    margin-bottom: 14px;
    border-radius: 2px;
    background: var(--field);
    overflow: hidden;
  }

  .progress span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.2s;
  }

  .step {
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--row-h);
    border: 0;
    background: none;
    color: var(--text);
    text-align: left;
    padding: 0 8px;
    border-radius: var(--radius);
  }

  .step :global(svg) {
    flex: none;
  }

  .step:hover {
    background: var(--btn);
  }

  .step.current {
    background: var(--selection-bg);
    color: var(--accent-fg);
  }

  .step-label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .done {
    display: inline-flex;
    color: var(--ok);
  }

  .page {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 4px 12px 2px;
  }

  .hero {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-bottom: 16px;
  }

  .hero img {
    flex: none;
    width: 72px;
    height: 72px;
  }

  .hero-title {
    margin: 0 0 4px;
    font-size: 22px;
    font-weight: 600;
  }

  .hero p {
    margin: 0;
    line-height: 1.5;
  }

  .title {
    margin: 0 0 12px;
    font-size: 18px;
    font-weight: 600;
  }

  .lead {
    color: var(--muted);
    line-height: 1.55;
    margin: 0 0 14px;
  }

  /* Opção: rótulo em cima, escolhas em chips embaixo. */
  .opt {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    margin-top: 14px;
  }

  .opt .label {
    font-weight: 600;
  }

  .check {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .hint {
    color: var(--muted);
    margin: 14px 0 6px;
  }

  .cmd {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .cmd code {
    flex: 1;
    padding: 6px 8px;
    background: var(--field);
    border-radius: var(--radius);
    overflow-x: auto;
    white-space: nowrap;
    font-size: 12px;
  }

  .actions-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .tile {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px;
    color: var(--text);
    text-align: left;
  }

  .tile:hover {
    background: var(--btn-hover);
  }

  .tile strong {
    font-weight: 600;
  }

  .ok-line {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--ok);
    margin: 12px 0;
  }

  .summary {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .summary li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: var(--row-h);
  }

  .state {
    display: inline-flex;
    justify-content: center;
    width: 14px;
    color: var(--muted);
  }

  .state :global(svg) {
    color: var(--ok);
  }

  .muted {
    color: var(--muted);
  }

  .sub {
    margin: 20px 0 8px;
    font-size: 13px;
    font-weight: 600;
  }

  .keys {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 14px;
    margin: 0;
    align-items: center;
  }

  .keys dt {
    display: flex;
  }

  .keys dd {
    margin: 0;
    color: var(--muted);
  }

  footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }

  .spacer {
    flex: 1;
  }
</style>
