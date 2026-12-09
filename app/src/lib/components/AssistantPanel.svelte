<script lang="ts">
  // Painel lateral do assistente: conversa, ações com confirmação e desfazer.
  import { tick } from "svelte";
  import { assistant, type Item } from "$lib/assistant.svelte";
  import { store, toRequest } from "$lib/store.svelte";
  import { t, tn } from "$lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import Markdown from "./Markdown.svelte";
  import type { AssistantAttach, Suggestion } from "$lib/types";

  let text = $state("");
  let input = $state<HTMLTextAreaElement | null>(null);
  let scroller = $state<HTMLElement | null>(null);
  let stick = true;
  let open = $state<Record<string, boolean>>({});

  const s = $derived(assistant.settings);
  const tab = $derived(store.activeTab);
  const destination = $derived.by(() => {
    if (!s) return "";
    switch (s.provider) {
      case "anthropic":
        return t("Nuvem · Anthropic");
      case "openai":
        return t("Nuvem · OpenAI");
      case "gemini":
        return t("Nuvem · Google");
      case "local":
        try {
          return t("Local · {host}", { host: new URL(s.local_url).host });
        } catch {
          return t("Local");
        }
      case "cli":
        return t("Ferramenta · {programa}", { programa: s.cli_command.trim().split(/\s+/)[0] || "?" });
    }
  });

  const EXAMPLES = [
    "Escreva testes para a requisição aberta",
    "Explique a última resposta",
    "Por que esta requisição está falhando?",
    "Crie as requisições de um CRUD de usuários",
  ];

  $effect(() => {
    void assistant.focusTick;
    tick().then(() => input?.focus());
  });

  // Rola junto enquanto a resposta chega, a não ser que o usuário tenha subido.
  $effect(() => {
    void assistant.items.length;
    const last = assistant.items.at(-1);
    if (last?.kind === "assistant") void last.text;
    if (stick) tick().then(() => scroller?.scrollTo({ top: scroller.scrollHeight }));
  });

  function onScroll() {
    if (!scroller) return;
    stick = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 40;
  }

  function attachment(): { attach: AssistantAttach; labels: string[] } {
    if (!assistant.attachRequest || !tab) return { attach: {}, labels: [] };
    const attach: AssistantAttach = {
      request: { path: tab.path, request: toRequest(tab) },
    };
    const labels = [tab.name];
    if (tab.outcome) {
      attach.response = tab.outcome;
      labels.push(t("resposta"));
    }
    return { attach, labels };
  }

  async function send(msg = text) {
    if (!msg.trim() || assistant.busy) return;
    const { attach, labels } = attachment();
    text = "";
    stick = true;
    await assistant.send(msg, attach, labels);
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      send();
    }
  }

  // Divisória à esquerda: arrastar muda a largura.
  function startResize(e: PointerEvent) {
    const startX = e.clientX;
    const startW = assistant.width;
    const move = (ev: PointerEvent) => {
      assistant.width = Math.min(720, Math.max(300, startW + (startX - ev.clientX)));
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      assistant.persist();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function suggestionText(s: Suggestion): string {
    const nomes = s.names.join(", ");
    switch (s.kind) {
      case "no_tests":
        return tn(s.count, "{n} requisição está sem testes: {nomes}.", "{n} requisições estão sem testes: {nomes}…", { nomes });
      case "undefined_vars":
        return tn(s.count, "Uma variável é usada mas não está definida em lugar nenhum: {nomes}.", "{n} variáveis são usadas mas não estão definidas em lugar nenhum: {nomes}.", { nomes });
      case "monitor_failing":
        return t("O monitor {nome} falhou na última rodada.", { nome: nomes });
      case "no_docs":
        return t("{n} requisições estão sem documentação.", { n: s.count });
    }
  }

  function suggestionAction(s: Suggestion): [string, string] {
    const paths = s.paths.slice(0, 20).join(", ");
    const nomes = s.names.join(", ");
    switch (s.kind) {
      case "no_tests":
        return [t("Escrever testes"), t("Escreva testes (no script post) para as requisições sem testes, uma de cada vez, lendo cada uma antes: {paths}", { paths })];
      case "undefined_vars":
        return [t("Resolver"), t("Estas variáveis são usadas mas não estão definidas: {nomes} (em {paths}). Diga onde faz sentido definir cada uma e proponha a mudança.", { nomes, paths })];
      case "monitor_failing":
        return [t("Investigar"), t("O monitor {nome} falhou na última rodada. Veja os resultados dele e o histórico e me diga a causa provável.", { nome: nomes })];
      case "no_docs":
        return [t("Documentar"), t("Escreva uma documentação curta em Markdown (campo docs) para estas requisições, lendo cada uma antes: {paths}", { paths })];
    }
  }

  function json(v: unknown) {
    return JSON.stringify(v, null, 2);
  }

  function cardTitle(c: Extract<Item, { kind: "card" }>) {
    switch (c.state) {
      case "waiting":
        return t("Fazer isto?");
      case "running":
        return t("Fazendo…");
      case "done":
        return t("Feito");
      case "failed":
        return t("Falhou");
      case "declined":
        return t("Recusado");
    }
  }

  function settings() {
    store.view = "settings";
    store.settingsFocus = "ai";
  }
</script>

<aside class="assistant" style="width:{assistant.width}px" aria-label={t("Assistente")} data-testid="assistant">
  <div class="resize" role="separator" aria-orientation="vertical" aria-label={t("Largura do assistente")} onpointerdown={startResize}></div>

  <header>
    <Icon name="robot" size={16} />
    <strong>{t("Assistente")}</strong>
    {#if assistant.ready}<span class="badge" title={t("Para onde vão os dados")}>{destination}</span>{/if}
    <span class="spacer"></span>
    <button class="icon" onclick={() => assistant.reset()} title={t("Nova conversa")} aria-label={t("Nova conversa")} data-testid="assistant-new"><Icon name="plus" size={15} /></button>
    <button class="icon" onclick={() => assistant.toggle(false)} title={t("Fechar (Ctrl+Shift+I)")} aria-label={t("Fechar")}><Icon name="x" size={15} /></button>
  </header>

  {#if !assistant.ready}
    <div class="off" data-testid="assistant-off">
      <Icon name="sparkle" size={22} />
      <h3>{t("A IA está desligada")}</h3>
      <p>{t("Ligue nos Ajustes e escolha um provedor: Anthropic, OpenAI, Gemini, um modelo local (Ollama) ou uma CLI como o Claude Code. Nada é enviado antes disso.")}</p>
      <button class="btn primary" onclick={settings} data-testid="assistant-setup">{t("Configurar a IA")}</button>
    </div>
  {:else}
    <div class="scroll" bind:this={scroller} onscroll={onScroll} data-testid="assistant-log">
      {#if s?.provider === "cli"}
        <p class="hint"><Icon name="info" size={13} />{t("Uma CLI só conversa: o assistente não consegue mexer no workspace por ela.")}</p>
      {/if}
      {#each assistant.visibleSuggestions as sug (sug.key)}
        {@const [action, prompt] = suggestionAction(sug)}
        <div class="card suggestion" data-testid="assistant-suggestion">
          <div class="card-head"><Icon name="lightbulb" size={14} /><span>{suggestionText(sug)}</span></div>
          <div class="actions">
            <button class="btn primary" onclick={() => { assistant.dismiss(sug.key, false); send(prompt); }} data-testid="suggestion-{sug.kind}">{action}</button>
            <button class="btn ghost" onclick={() => assistant.dismiss(sug.key, false)}>{t("Agora não")}</button>
            <button class="btn ghost" onclick={() => assistant.dismiss(sug.key, true)}>{t("Não perguntar de novo")}</button>
          </div>
        </div>
      {/each}
      {#if assistant.items.length === 0}
        <div class="intro">
          <p>{t("Pergunte sobre suas APIs ou peça para criar, testar e documentar requisições. Antes de mudar qualquer coisa ele pede o seu OK, e dá para desfazer.")}</p>
          {#each EXAMPLES as ex (ex)}
            <button class="example" onclick={() => send(t(ex))}><Icon name="lightbulb" size={13} />{t(ex)}</button>
          {/each}
        </div>
      {/if}

      {#each assistant.items as item, i (i)}
        {#if item.kind === "user"}
          <div class="user">
            <p>{item.text}</p>
            {#if item.attach.length}<span class="attached"><Icon name="paperclip" size={11} />{item.attach.join(" + ")}</span>{/if}
          </div>
        {:else if item.kind === "assistant"}
          <div class="answer"><Markdown text={item.text} /></div>
        {:else if item.kind === "tool"}
          <div class="tool" class:err={item.status === "error"}>
            <button class="tool-head" onclick={() => (open[item.id] = !open[item.id])} aria-expanded={!!open[item.id]}>
              {#if item.status === "running"}<span class="spin"></span>{:else if item.status === "ok"}<Icon name="check" size={12} />{:else}<Icon name="warning" size={12} />{/if}
              <span class="mono">{item.label}</span>
              <Icon name={open[item.id] ? "caret-down" : "caret-right"} size={11} />
            </button>
            {#if open[item.id] && item.output}<pre>{item.output}</pre>{/if}
          </div>
        {:else if item.kind === "card"}
          <div class="card state-{item.state}" class:danger={item.danger} data-testid="assistant-card">
            <div class="card-head">
              {#if item.danger}<Icon name="warning" size={14} />{:else}<Icon name="wand" size={14} />{/if}
              <strong>{cardTitle(item)}</strong>
            </div>
            <p class="what mono">{item.label}</p>
            {#if item.danger && item.state === "waiting"}<p class="warn">{t("Apaga ou sobrescreve dados.")}</p>{/if}
            <button class="link" onclick={() => (open[item.id] = !open[item.id])}>{open[item.id] ? t("Esconder detalhes") : t("Ver detalhes")}</button>
            {#if open[item.id]}<pre>{json(item.args)}</pre>{/if}
            {#if item.output && item.state !== "waiting"}<pre class="out">{item.output}</pre>{/if}
            {#if item.state === "waiting"}
              <p class="note">{t("Antes, o Raven guarda um ponto para desfazer.")}</p>
              <div class="actions">
                <button class="btn primary" onclick={() => assistant.decide(item.id, true)} data-testid="assistant-approve">{t("Fazer")}</button>
                <button class="btn" onclick={() => assistant.decide(item.id, false)} data-testid="assistant-decline">{t("Não")}</button>
              </div>
            {:else if item.state === "done" && item.undo}
              <div class="actions"><button class="btn ghost" onclick={() => assistant.undo(item.id)} data-testid="assistant-undo"><Icon name="undo" size={13} />{t("Desfazer")}</button></div>
            {/if}
          </div>
        {:else if item.kind === "notice"}
          <p class="notice">{item.text}</p>
        {:else if item.kind === "error"}
          <p class="error" role="alert"><Icon name="warning" size={13} />{item.text}</p>
        {/if}
      {/each}
      {#if assistant.busy && assistant.items.at(-1)?.kind !== "assistant"}<p class="working"><span class="spin"></span>{t("Pensando…")}</p>{/if}
    </div>

    <div class="compose">
      {#if tab}
        <button class="chip" class:on={assistant.attachRequest} onclick={() => (assistant.attachRequest = !assistant.attachRequest)} aria-pressed={assistant.attachRequest} title={t("Mandar junto a requisição aberta")} data-testid="assistant-attach">
          <Icon name="paperclip" size={12} />{tab.name}{#if tab.outcome} + {t("resposta")}{/if}
        </button>
      {/if}
      <div class="box">
        <textarea bind:this={input} bind:value={text} onkeydown={onKey} rows="2" placeholder={t("Pergunte ou peça algo… (Enter envia)")} data-testid="assistant-input"></textarea>
        {#if assistant.busy}
          <button class="btn" onclick={() => assistant.cancel()} title={t("Parar")} data-testid="assistant-stop"><Icon name="stop" size={14} /></button>
        {:else}
          <button class="btn primary" onclick={() => send()} disabled={!text.trim()} title={t("Enviar")} data-testid="assistant-send"><Icon name="send" size={14} /></button>
        {/if}
      </div>
    </div>
  {/if}
</aside>

<style>
  .assistant {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid var(--border);
    background: var(--bg);
  }

  .resize {
    position: absolute;
    left: -3px;
    top: 0;
    bottom: 0;
    width: 6px;
    cursor: col-resize;
    z-index: 2;
  }

  .resize:hover {
    background: color-mix(in srgb, var(--accent) 40%, transparent);
  }

  header {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 44px;
    padding: 0 8px 0 12px;
    border-bottom: 1px solid var(--border);
    flex: none;
  }

  .badge {
    font-size: 11px;
    color: var(--muted);
    border: 1px solid var(--border);
    border-radius: 999px;
    padding: 1px 8px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .spacer {
    flex: 1;
  }

  .off {
    margin: 24px 16px;
    padding: 20px;
    border: 1px dashed var(--border);
    border-radius: var(--radius-large);
    text-align: center;
    color: var(--muted);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }

  .off h3 {
    margin: 0;
    color: var(--text);
    font-size: 14px;
  }

  .off p {
    margin: 0 0 8px;
    line-height: 1.5;
  }

  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .hint,
  .notice {
    display: flex;
    gap: 6px;
    align-items: flex-start;
    color: var(--muted);
    font-size: 12px;
    margin: 0;
  }

  .intro p {
    color: var(--muted);
    line-height: 1.5;
    margin: 0 0 10px;
  }

  .example {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    text-align: left;
    padding: 8px 10px;
    margin-bottom: 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
  }

  .example:hover {
    border-color: var(--accent);
  }

  .user {
    align-self: flex-end;
    max-width: 88%;
    background: var(--surface-2);
    border-radius: var(--radius-large);
    padding: 8px 12px;
  }

  .user p {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .attached {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--muted);
    margin-top: 4px;
  }

  .answer {
    line-height: 1.55;
    overflow-wrap: anywhere;
  }

  .tool {
    font-size: 12px;
  }

  .tool-head {
    display: flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: none;
    color: var(--muted);
    padding: 2px 0;
  }

  .tool.err .tool-head {
    color: var(--warn);
  }

  pre {
    margin: 6px 0 0;
    padding: 8px;
    max-height: 240px;
    overflow: auto;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .card {
    border: 1px solid var(--border);
    border-left: 3px solid var(--accent);
    border-radius: var(--radius-large);
    background: var(--surface);
    padding: 10px 12px;
  }

  .card.suggestion {
    border-left-color: var(--warn);
  }

  .card.suggestion .card-head {
    align-items: flex-start;
    line-height: 1.45;
  }

  .card.suggestion .actions {
    flex-wrap: wrap;
  }

  .card.danger {
    border-left-color: var(--danger);
  }

  .card.state-declined,
  .card.state-done {
    border-left-color: var(--border);
  }

  .card-head {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .card.danger .card-head {
    color: var(--danger);
  }

  .what {
    margin: 6px 0 4px;
    overflow-wrap: anywhere;
  }

  .warn {
    margin: 0 0 4px;
    color: var(--danger);
    font-size: 12px;
  }

  .note {
    margin: 8px 0 0;
    font-size: 12px;
    color: var(--muted);
  }

  .link {
    border: 0;
    background: none;
    padding: 0;
    color: var(--accent);
    font-size: 12px;
  }

  .actions {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }

  .error {
    display: flex;
    gap: 6px;
    color: var(--danger);
    margin: 0;
    overflow-wrap: anywhere;
  }

  .working {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    margin: 0;
  }

  .spin {
    width: 11px;
    height: 11px;
    border: 2px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
    flex: none;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .compose {
    flex: none;
    border-top: 1px solid var(--border);
    padding: 8px 10px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .chip {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    padding: 2px 8px;
    border-radius: 999px;
    border: 1px dashed var(--border);
    background: none;
    color: var(--muted);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chip.on {
    border-style: solid;
    color: var(--text);
    background: var(--surface-2);
  }

  .box {
    display: flex;
    gap: 6px;
    align-items: flex-end;
  }

  textarea {
    flex: 1;
    resize: none;
    min-height: 44px;
    max-height: 160px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    field-sizing: content;
  }

  textarea:focus {
    outline: none;
    border-color: var(--accent);
  }
</style>
