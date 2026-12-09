<script lang="ts">
  // Ajustes da IA: liga/desliga, provedor, chave, modelo e privacidade.
  // Usado nos Ajustes e no assistente de primeira execução.
  import { api } from "$lib/api";
  import { assistant } from "$lib/assistant.svelte";
  import { store } from "$lib/store.svelte";
  import { t } from "$lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import type { AiProviderKind, AiSettings } from "$lib/types";

  let s = $state<AiSettings | null>(null);
  let models = $state<string[]>([]);
  let testing = $state(false);
  let tested = $state<{ ok: boolean; text: string } | null>(null);
  let showKey = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    api.aiSettings().then((v) => (s = v));
  });

  const PROVIDERS: { id: AiProviderKind; name: string; hint: string; icon: string }[] = [
    { id: "anthropic", name: "Anthropic", hint: "Claude, pela API", icon: "sparkle" },
    { id: "openai", name: "OpenAI", hint: "GPT, pela API", icon: "sparkle" },
    { id: "gemini", name: "Gemini", hint: "Google, pela API", icon: "sparkle" },
    { id: "local", name: "Local", hint: "Ollama, LM Studio…", icon: "desktop" },
    { id: "cli", name: "CLI", hint: "Claude Code, Codex, Gemini CLI", icon: "terminal" },
  ];

  const KEY_LINKS: Partial<Record<AiProviderKind, string>> = {
    anthropic: "https://console.anthropic.com/settings/keys",
    openai: "https://platform.openai.com/api-keys",
    gemini: "https://aistudio.google.com/apikey",
  };

  const CLI_EXAMPLES = ["claude -p", "codex exec -", "gemini", "ollama run llama3.1"];

  /** Configurado o bastante para tentar (chave, URL ou comando). */
  function configured(v: AiSettings, p: AiProviderKind) {
    switch (p) {
      case "anthropic":
        return !!v.anthropic_key.trim();
      case "openai":
        return !!v.openai_key.trim() && !!v.openai_model;
      case "gemini":
        return !!v.gemini_key.trim() && !!v.gemini_model;
      case "local":
        return !!v.local_url.trim() && !!v.local_model;
      case "cli":
        return !!v.cli_command.trim();
    }
  }

  function save() {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      if (!s) return;
      await store.attempt(() => api.saveAiSettings($state.snapshot(s!) as AiSettings));
      assistant.loadSettings();
    }, 300);
  }

  function pick(p: AiProviderKind) {
    if (!s) return;
    s.provider = p;
    models = [];
    tested = null;
    // Escolher um provedor que já está pronto é escolher usar a IA.
    if (configured(s, p)) s.enabled = true;
    save();
  }

  async function test() {
    if (!s) return;
    testing = true;
    tested = null;
    try {
      const r = await api.aiTest($state.snapshot(s) as AiSettings);
      models = r.models;
      const field = modelField();
      // Sem modelo escolhido: o primeiro da lista (no Gemini, um "flash" se houver).
      if (field && !s[field] && r.models.length) {
        s[field] = (s.provider === "gemini" ? r.models.find((m) => m.includes("flash")) : undefined) ?? r.models[0];
        save();
      }
      // Testou e funcionou: liga a IA (o assistente e o "configurado" do wizard dependem disso).
      if (!s.enabled) {
        s.enabled = true;
        save();
      }
      tested = { ok: true, text: r.models.length ? t("Funcionou: {n} modelos · {destino}", { n: r.models.length, destino: r.destination }) : t("Funcionou · {destino}", { destino: r.destination }) };
    } catch (e) {
      tested = { ok: false, text: String(e) };
    } finally {
      testing = false;
    }
  }

  function modelField(): "anthropic_model" | "openai_model" | "gemini_model" | "local_model" | null {
    if (!s) return null;
    return ({ anthropic: "anthropic_model", openai: "openai_model", gemini: "gemini_model", local: "local_model", cli: null } as const)[s.provider];
  }

  function keyField(): "anthropic_key" | "openai_key" | "gemini_key" | null {
    if (!s) return null;
    return ({ anthropic: "anthropic_key", openai: "openai_key", gemini: "gemini_key", local: null, cli: null } as const)[s.provider];
  }

  function openLink(url: string) {
    navigator.clipboard.writeText(url).then(() => store.toast("info", t("Link copiado: {href}", { href: url })));
  }
</script>

{#if s}
  <div class="ai" data-testid="ai-settings">
    <label class="toggle">
      <input type="checkbox" bind:checked={s.enabled} onchange={save} data-testid="ai-enabled" />
      <span><strong>{t("Usar IA")}</strong> · {t("desligada, nada é enviado; ligada, só o que você pedir ao assistente vai para o provedor escolhido, com os segredos mascarados.")}</span>
    </label>

    <div class="providers" role="radiogroup" aria-label={t("Provedor")}>
      {#each PROVIDERS as p (p.id)}
        <button role="radio" aria-checked={s.provider === p.id} class="prov" onclick={() => pick(p.id)} data-testid="ai-provider-{p.id}">
          <span class="row"><Icon name={p.icon} size={15} /><strong>{p.name}</strong>{#if configured(s, p.id)}<span class="ready"><Icon name="check" size={11} />{t("Pronto")}</span>{/if}</span>
          <span class="hint-line">{t(p.hint)}</span>
        </button>
      {/each}
    </div>

    <div class="grid">
      {#if keyField()}
        {@const k = keyField()!}
        <label class="label" for="ai-key">{t("Chave da API")}</label>
        <div class="inline">
          <input id="ai-key" class="field mono" type={showKey ? "text" : "password"} bind:value={s[k]} oninput={save} autocomplete="off" spellcheck="false" placeholder={s.provider === "anthropic" ? "sk-ant-…" : s.provider === "openai" ? "sk-…" : "AIza…"} data-testid="ai-key" />
          <button class="btn icon-btn" onclick={() => (showKey = !showKey)} aria-label={showKey ? t("Esconder") : t("Mostrar")}><Icon name={showKey ? "eye-off" : "eye"} size={14} /></button>
          {#if KEY_LINKS[s.provider]}<button class="btn ghost" onclick={() => openLink(KEY_LINKS[s!.provider]!)}>{t("Criar uma chave")}</button>{/if}
        </div>
      {/if}

      {#if s.provider === "local"}
        <span class="label">{t("Servidor")}</span>
        <div class="segmented" role="radiogroup" aria-label={t("Servidor")}>
          <button role="radio" aria-checked={s.local_kind === "ollama"} onclick={() => { s!.local_kind = "ollama"; s!.local_url = "http://localhost:11434"; save(); }}>Ollama</button>
          <button role="radio" aria-checked={s.local_kind === "openai"} onclick={() => { s!.local_kind = "openai"; s!.local_url = "http://localhost:1234/v1"; save(); }}>{t("Compatível com OpenAI")}</button>
        </div>
        <label class="label" for="ai-url">URL</label>
        <input id="ai-url" class="field mono" bind:value={s.local_url} oninput={save} spellcheck="false" data-testid="ai-url" />
        {#if s.local_kind === "openai"}
          <label class="label" for="ai-lkey">{t("Chave (opcional)")}</label>
          <input id="ai-lkey" class="field mono" type="password" bind:value={s.local_key} oninput={save} autocomplete="off" />
        {/if}
      {/if}

      {#if s.provider === "cli"}
        <label class="label top" for="ai-cmd">{t("Comando")}</label>
        <div>
          <input id="ai-cmd" class="field mono" bind:value={s.cli_command} oninput={save} spellcheck="false" data-testid="ai-cli" />
          <div class="examples">
            {#each CLI_EXAMPLES as c (c)}<button class="chip" onclick={() => { s!.cli_command = c; save(); }}>{c}</button>{/each}
          </div>
          <p class="hint">{t("O pedido vai pela entrada padrão e a resposta volta pela saída. Roda numa pasta temporária, não no workspace.")}</p>
        </div>
      {/if}

      {#if modelField()}
        {@const m = modelField()!}
        <label class="label" for="ai-model">{t("Modelo")}</label>
        <div class="inline">
          {#if models.length}
            <select id="ai-model" class="field" bind:value={s[m]} onchange={save} data-testid="ai-model">
              {#if s[m] && !models.includes(s[m])}<option value={s[m]}>{s[m]}</option>{/if}
              {#each models as name (name)}<option value={name}>{name}</option>{/each}
            </select>
          {:else}
            <input id="ai-model" class="field mono" bind:value={s[m]} oninput={save} spellcheck="false" placeholder={t("Teste a conexão para listar")} data-testid="ai-model" />
          {/if}
        </div>
      {/if}

      {#if s.provider === "anthropic"}
        <span class="label">{t("Esforço")}</span>
        <div class="segmented" role="radiogroup" aria-label={t("Esforço")}>
          {#each [["low", "Baixo"], ["medium", "Médio"], ["high", "Alto"]] as [v, l] (v)}
            <button role="radio" aria-checked={s.effort === v} onclick={() => { s!.effort = v as AiSettings["effort"]; save(); }}>{t(l)}</button>
          {/each}
        </div>
      {/if}

      <span class="label"></span>
      <div class="inline">
        <button class="btn" onclick={test} disabled={testing} data-testid="ai-test"><Icon name="plug" size={14} />{testing ? t("Testando…") : t("Testar conexão")}</button>
        {#if tested}<span class:ok={tested.ok} class:bad={!tested.ok} class="result" data-testid="ai-test-result">{#if tested.ok}<Icon name="check" size={13} />{:else}<Icon name="warning" size={13} />{/if}{tested.text}</span>{/if}
      </div>
      <span></span>
      <p class="hint">{t("O teste só lista os modelos (ou acha o programa): não manda nada do workspace.")}</p>

      <label class="label" for="ai-max">{t("Contexto máximo")}</label>
      <div class="inline">
        <input id="ai-max" class="field num" type="number" min="4" max="2048" bind:value={s.max_kb} onchange={save} />
        <span class="muted">{t("KB por pedido. O que passar disso é cortado.")}</span>
      </div>
    </div>
  </div>
{/if}

<style>
  .ai {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .toggle {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    line-height: 1.45;
    color: var(--muted);
  }

  .toggle strong {
    color: var(--text);
  }

  .providers {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 8px;
  }

  .prov {
    display: flex;
    flex-direction: column;
    gap: 4px;
    text-align: left;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-large);
    background: var(--surface);
    color: var(--text);
  }

  .prov[aria-checked="true"] {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .ready {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    font-size: 11px;
    color: var(--ok);
  }

  .hint-line {
    font-size: 12px;
    color: var(--muted);
  }

  .grid {
    display: grid;
    grid-template-columns: 140px minmax(0, 1fr);
    gap: 10px 12px;
    align-items: center;
  }

  .inline {
    display: flex;
    gap: 6px;
    align-items: center;
    flex-wrap: wrap;
  }

  .inline .field {
    flex: 1;
    min-width: 180px;
  }

  .field.num {
    flex: none;
    width: 90px;
    min-width: 0;
  }

  .examples {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-top: 6px;
  }

  .chip {
    font-family: var(--mono);
    font-size: 11.5px;
    padding: 2px 8px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface);
    color: var(--muted);
  }

  .hint {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--muted);
  }

  .result {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }

  .result.ok {
    color: var(--ok);
  }

  .result.bad {
    color: var(--danger);
  }

  .muted {
    color: var(--muted);
    font-size: 12.5px;
  }
  .label.top {
    align-self: start;
    padding-top: 4px;
  }
</style>
