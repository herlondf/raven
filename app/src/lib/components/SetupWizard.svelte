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
  <div class="backdrop" role="dialog" aria-modal="true" aria-label={t("Configurar o Raven")} tabindex="-1" data-testid="setup">
    <div class="wizard">
      <nav class="steps" aria-label={t("Passos")}>
        <h2>{t("Configurar o Raven")}</h2>
        <div class="progress" role="progressbar" aria-valuemin={1} aria-valuemax={STEPS.length} aria-valuenow={setup.step + 1}>
          <span style:width="{((setup.step + 1) / STEPS.length) * 100}%"></span>
        </div>
        <p class="count">{t("Passo {n} de {total}", { n: setup.step + 1, total: STEPS.length })}</p>
        {#each STEPS as s, i (s)}
          <button class="step" class:current={i === setup.step} onclick={() => setup.go(i)} data-testid="setup-step-{s}">
            <span class="dot" class:ok={configured(s)}>{#if configured(s)}<Icon name="check" size={11} />{:else}{i + 1}{/if}</span>
            {t(TITLES[s][0])}
          </button>
        {/each}
      </nav>

      <section class="page" data-testid="setup-page-{id}">
        <header>
          <Icon name={TITLES[id][1]} size={20} />
          <h3>{t(TITLES[id][0])}</h3>
        </header>

        <div class="body">
          {#if id === "welcome"}
            <p class="lead">{t("O Raven é um cliente de API: sem conta obrigatória, sem nuvem própria e sem propaganda. Suas collections são arquivos YAML, prontas para o git.")}</p>
            <p class="lead">{t("Alguns passos rápidos para deixar do seu jeito. Dá para pular qualquer um e voltar depois pela paleta (Ctrl+K → “Configurar o Raven”).")}</p>
            <div class="grid">
              <span class="label">{t("Idioma")}</span>
              <div class="segmented" role="radiogroup" aria-label={t("Idioma")}>
                <button role="radio" aria-checked={i18n.choice === "system"} onclick={() => i18n.set("system")}>{t("Sistema")}</button>
                <button role="radio" aria-checked={i18n.choice === "pt"} onclick={() => i18n.set("pt")}>Português</button>
                <button role="radio" aria-checked={i18n.choice === "en"} onclick={() => i18n.set("en")}>English</button>
              </div>
              <span class="label">{t("Tema")}</span>
              <div class="segmented" role="radiogroup" aria-label={t("Tema")}>
                {#each [["system", "Sistema", "desktop"], ["dark", "Escuro", "moon"], ["light", "Claro", "sun"], ["contrast", "Alto contraste", "eye"]] as [v, l, ic] (v)}
                  <button role="radio" aria-checked={ui.theme === v} onclick={() => (ui.theme = v as typeof ui.theme)}><Icon name={ic} size={14} />{t(l)}</button>
                {/each}
              </div>
              <span class="label">{t("Densidade")}</span>
              <div class="segmented" role="radiogroup" aria-label={t("Densidade")}>
                <button role="radio" aria-checked={ui.density === "comfortable"} onclick={() => (ui.density = "comfortable")}>{t("Confortável")}</button>
                <button role="radio" aria-checked={ui.density === "compact"} onclick={() => (ui.density = "compact")}>{t("Compacta")}</button>
              </div>
            </div>
          {:else if id === "account"}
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
                <button class="btn" onclick={copyCmd}>{copied ? t("Copiado") : t("Copiar comando")}</button>
              </div>
            {/if}
          {:else if id === "workspace"}
            <p class="lead">{t("Um workspace é uma pasta com raven.yaml, collections em YAML e ambientes. Abra um que já existe, crie um novo ou importe do Postman, OpenAPI, Insomnia, Bruno ou HAR.")}</p>
            {#if store.workspace}<p class="ok-line"><Icon name="check" size={14} />{t("Aberto: {nome}", { nome: store.workspace.name })}</p>{/if}
            <div class="actions-grid">
              <button class="tile" onclick={() => ws(openWs)}><Icon name="folder-open" size={18} /><strong>{t("Abrir workspace")}</strong></button>
              <button class="tile" onclick={() => ws(create)}><Icon name="folder-plus" size={18} /><strong>{t("Criar workspace")}</strong></button>
              <button class="tile" onclick={() => ws(importAny)}><Icon name="import" size={18} /><strong>{t("Importar")}</strong></button>
              <button class="tile" onclick={() => ws(sample)}><Icon name="sparkle" size={18} /><strong>{t("Workspace de exemplo")}</strong></button>
            </div>
          {:else if id === "ready"}
            <p class="lead">{t("Tudo certo. O que ficou configurado:")}</p>
            <ul class="summary">
              {#each STEPS.slice(1, -1) as s, i (s)}
                <li>
                  {#if configured(s)}<Icon name="check" size={14} />{:else}<span class="skip">–</span>{/if}
                  <span>{t(TITLES[s][0])}</span>
                  {#if !configured(s)}<span class="muted">{t("(pulado)")}</span><button class="link" onclick={() => setup.go(i + 1)}>{t("Configurar")}</button>{/if}
                </li>
              {/each}
            </ul>
            <h4 class="sub">{t("Atalhos")}</h4>
            <dl class="keys">
              {#each SHORTCUTS as [k, l] (k)}
                <dt>{#each k.split(" ") as part (part)}<kbd>{part}</kbd>{/each}</dt>
                <dd>{t(l)}</dd>
              {/each}
            </dl>
          {/if}
        </div>

        <footer>
          <button class="btn ghost" onclick={() => setup.later()} data-testid="setup-later">{t("Terminar depois")}</button>
          <span class="spacer"></span>
          {#if setup.step > 0}<button class="btn ghost" onclick={() => setup.go(setup.step - 1)}><Icon name="arrow-left" size={14} />{t("Voltar")}</button>{/if}
          {#if id === "ready"}
            <button class="btn primary" onclick={() => setup.finish()} data-testid="setup-finish">{t("Começar a usar")}</button>
          {:else}
            {#if setup.step > 0}<button class="btn" onclick={() => setup.skip()} data-testid="setup-skip">{t("Pular")}</button>{/if}
            <button class="btn primary" onclick={() => setup.next()} data-testid="setup-next">{t("Continuar")}<Icon name="arrow-right" size={14} /></button>
          {/if}
        </footer>
      </section>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, #000 55%, transparent);
    backdrop-filter: blur(2px);
  }

  .wizard {
    display: grid;
    grid-template-columns: 210px minmax(0, 1fr);
    width: min(940px, calc(100vw / var(--zoom, 1) - 48px));
    height: min(620px, calc(100vh / var(--zoom, 1) - 48px));
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-large);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.45);
    overflow: hidden;
  }

  .steps {
    background: var(--surface);
    border-right: 1px solid var(--border);
    padding: 20px 12px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .steps h2 {
    font-size: 15px;
    margin: 0 8px 12px;
  }

  .progress {
    height: 4px;
    margin: 0 8px;
    border-radius: 2px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .progress span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.2s;
  }

  .count {
    margin: 6px 8px 12px;
    font-size: 12px;
    color: var(--muted);
  }

  .step {
    display: flex;
    align-items: center;
    gap: 10px;
    border: 0;
    background: none;
    color: var(--muted);
    text-align: left;
    padding: 7px 8px;
    border-radius: var(--radius);
  }

  .step:hover {
    background: var(--surface-2);
    color: var(--text);
  }

  .step.current {
    background: var(--surface-2);
    color: var(--text);
    font-weight: 600;
  }

  .dot {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-size: 11px;
    border: 1px solid var(--border);
    flex: none;
  }

  .dot.ok {
    background: var(--ok);
    border-color: var(--ok);
    color: #fff;
  }

  .page {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .page header {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 20px 24px 8px;
  }

  .page h3 {
    margin: 0;
    font-size: 18px;
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 24px 16px;
  }

  .lead {
    color: var(--muted);
    line-height: 1.55;
    margin: 0 0 14px;
  }

  .grid {
    display: grid;
    grid-template-columns: 110px minmax(0, 1fr);
    gap: 12px;
    align-items: center;
    margin-top: 18px;
  }

  .grid .segmented {
    justify-self: start;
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
    padding: 8px 10px;
    background: var(--surface);
    border: 1px solid var(--border);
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
    padding: 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-large);
    background: var(--surface);
    color: var(--text);
    text-align: left;
  }

  .tile:hover {
    border-color: var(--accent);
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
    gap: 8px;
  }

  .summary li {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .summary :global(svg) {
    color: var(--ok);
  }

  .skip {
    width: 14px;
    text-align: center;
    color: var(--muted);
  }

  .muted {
    color: var(--muted);
  }

  .link {
    border: 0;
    background: none;
    padding: 0;
    color: var(--accent);
  }

  .sub {
    margin: 22px 0 8px;
    font-size: 12px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }

  .keys {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 14px;
    margin: 0;
  }

  .keys dt {
    display: flex;
    gap: 3px;
  }

  .keys dd {
    margin: 0;
    color: var(--muted);
  }

  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 24px;
    border-top: 1px solid var(--border);
  }

  .spacer {
    flex: 1;
  }
</style>
