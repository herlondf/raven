<script lang="ts">
  // "Gerar código": a requisição da aba em curl, fetch, Python, Go ou Rust,
  // com o ambiente ativo, headers da pasta e auth.
  import CodeEditor from "./CodeEditor.svelte";
  import Icon from "./Icon.svelte";
  import { store, toRequest } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { t } from "$lib/i18n.svelte";

  const LANGS: [string, string][] = [
    ["curl", "cURL"],
    ["fetch", "JavaScript"],
    ["python", "Python"],
    ["go", "Go"],
    ["rust", "Rust"],
  ];
  const KEY = "raven.codeLang";

  let lang = $state(localStorage.getItem(KEY) ?? "curl");
  let code = $state("");
  let error = $state("");
  let copied = $state(false);

  const tab = $derived(store.tabs.find((x) => x.id === store.codeFor) ?? null);

  $effect(() => {
    const tb = tab;
    const l = lang;
    void store.activeEnv;
    void store.envVersion;
    if (!tb) return;
    localStorage.setItem(KEY, l);
    api.generateCode(tb.path, toRequest(tb), l).then(
      (c) => ((code = c), (error = "")),
      (e) => ((code = ""), (error = String(e))),
    );
  });

  let dialog = $state<HTMLDivElement | null>(null);
  let back: HTMLElement | null = null;

  // Ao abrir, o foco vai para a linguagem escolhida; ao fechar, volta para onde estava.
  $effect(() => {
    if (!tab || !dialog) return;
    back = document.activeElement as HTMLElement | null;
    dialog.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
    return () => back?.focus();
  });

  /** Tab e Shift+Tab ficam dentro do diálogo. */
  function trap(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
      return;
    }
    if (e.key !== "Tab" || !dialog) return;
    const items = [...dialog.querySelectorAll<HTMLElement>('button:not([disabled]), [tabindex]:not([tabindex="-1"]), .cm-content')];
    if (!items.length) return;
    const i = items.indexOf(document.activeElement as HTMLElement);
    const next = e.shiftKey ? (i <= 0 ? items.length - 1 : i - 1) : i === items.length - 1 ? 0 : i + 1;
    items[next].focus();
    e.preventDefault();
  }

  function close() {
    store.codeFor = null;
  }

  async function copy() {
    await navigator.clipboard.writeText(code);
    copied = true;
    setTimeout(() => (copied = false), 1200);
  }
</script>

{#if tab}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={close}>
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="dialog" role="dialog" tabindex="-1" aria-modal="true" aria-label={t("Gerar código")} bind:this={dialog} onkeydown={trap} onclick={(e) => e.stopPropagation()} data-testid="code-dialog">
      <header>
        <Icon name="code" size={18} />
        <h3>{t("Gerar código")}</h3>
        <span class="sub">{tab.name}{store.activeEnv ? ` · ${t("ambiente {env}", { env: store.activeEnv })}` : ""}</span>
        <span class="spacer"></span>
        <button class="icon" onclick={close} aria-label={t("Fechar")}><Icon name="x" size={16} /></button>
      </header>
      <div class="bar">
        <div class="segmented" role="radiogroup" aria-label={t("Linguagem")}>
          {#each LANGS as [id, label] (id)}
            <button role="radio" aria-checked={lang === id} onclick={() => (lang = id)} data-testid="code-lang-{id}">{label}</button>
          {/each}
        </div>
        <span class="spacer"></span>
        <button class="btn primary" onclick={copy} disabled={!code} data-testid="code-copy"><Icon name={copied ? "check" : "copy"} size={15} />{copied ? t("Copiado") : t("Copiar")}</button>
      </div>
      {#if error}
        <p class="err">{error}</p>
      {:else}
        {#key code}
          <div class="code" data-sensitive>
            <CodeEditor value={code} language={lang === "fetch" ? "javascript" : "text"} readonly testid="code-output" />
          </div>
        {/key}
      {/if}
      <p class="hint">{t("Usa o ambiente ativo, os headers da pasta e a auth. Scripts não entram. Cuidado: tokens e senhas aparecem no código.")}</p>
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
    background: color-mix(in srgb, #000 45%, transparent);
    backdrop-filter: blur(2px);
  }

  .dialog {
    width: min(820px, calc(100vw - 48px));
    height: min(560px, calc(100vh - 80px));
    display: flex;
    flex-direction: column;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-large);
    box-shadow: var(--shadow);
    animation: pop 0.12s ease-out;
  }

  @keyframes pop {
    from {
      transform: scale(0.98);
      opacity: 0;
    }
  }

  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 14px 8px;
  }

  h3 {
    margin: 0;
    font-size: 15px;
  }

  .sub {
    color: var(--faint);
    font-size: 12.5px;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 14px 10px;
  }

  .code {
    flex: 1;
    min-height: 0;
    display: flex;
    margin: 0 14px;
  }

  .err {
    margin: 0 14px;
    color: var(--danger);
  }

  .hint {
    margin: 8px 14px 12px;
    font-size: 12px;
    color: var(--faint);
  }
</style>
