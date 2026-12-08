<script lang="ts">
  import { tick } from "svelte";
  import Icon from "./Icon.svelte";
  import EmptyState from "./EmptyState.svelte";
  import { store, type Tab } from "$lib/store.svelte";
  import type { StreamKind, StreamMessage } from "$lib/types";
  import { t } from "$lib/i18n.svelte";

  let { tab, kind }: { tab: Tab; kind: StreamKind } = $props();

  const stream = $derived(store.streamOf(tab));
  const info = $derived(stream?.info ?? null);
  const open = $derived(!!info?.open);

  let filter = $state("");
  let hideInfo = $state(false);
  /** Mensagens antes desta ficam escondidas ("Limpar"). */
  let clearedAt = $state(0);
  let expanded = $state<Record<number, boolean>>({});
  let list = $state<HTMLDivElement | null>(null);
  let follow = $state(true);
  let sending = $state(false);

  const all = $derived(stream?.messages ?? []);
  const shown = $derived(
    all.filter(
      (m) =>
        m.seq > clearedAt &&
        !(hideInfo && (m.dir === "info" || m.dir === "error")) &&
        (!filter.trim() || m.data.toLowerCase().includes(filter.trim().toLowerCase()) || m.event?.toLowerCase().includes(filter.trim().toLowerCase())),
    ),
  );
  const counts = $derived({
    in: all.filter((m) => m.dir === "in" && m.seq > clearedAt).length,
    out: all.filter((m) => m.dir === "out" && m.seq > clearedAt).length,
  });

  // Nova conexão: começa do zero.
  $effect(() => {
    void info?.opened_at;
    clearedAt = 0;
    expanded = {};
  });

  // Segue o fim da lista, a não ser que tenham rolado para cima.
  $effect(() => {
    void shown.length;
    if (follow && list) tick().then(() => list && (list.scrollTop = list.scrollHeight));
  });

  function onScroll() {
    if (!list) return;
    follow = list.scrollHeight - list.scrollTop - list.clientHeight < 40;
  }

  function time(ts: number) {
    const d = new Date(ts);
    return d.toLocaleTimeString([], { hour12: false }) + "." + String(d.getMilliseconds()).padStart(3, "0");
  }

  function pretty(m: StreamMessage) {
    try {
      const v = JSON.parse(m.data);
      if (typeof v === "object" && v !== null) return JSON.stringify(v, null, 2);
    } catch {
      // texto puro
    }
    return m.data;
  }

  const isJson = (m: StreamMessage) => /^\s*[[{]/.test(m.data);

  async function send() {
    const text = tab.streamDraft ?? "";
    if (!text.trim() || sending) return;
    sending = true;
    if (await store.streamSend(tab, text)) {
      follow = true;
    }
    sending = false;
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      e.stopPropagation();
      send();
    }
  }

  async function copy(m: StreamMessage) {
    await navigator.clipboard?.writeText(m.data).catch(() => {});
    store.toast("ok", t("Mensagem copiada"));
  }

  const icons = { in: "arrow-down-left", out: "arrow-up-right", info: "info", error: "warning" } as const;
  const labels = { in: "recebida", out: "enviada", info: "conexão", error: "erro" } as const;
</script>

<div class="stream" data-testid="stream-view">
  <div class="head">
    <span class="state" class:on={open} data-testid="stream-state">
      <span class="dot"></span>{open ? t("Conectado") : info ? t("Desconectado") : t("Não conectado")}
    </span>
    <span class="chip">{kind === "ws" ? "WebSocket" : "Server-Sent Events"}</span>
    {#if all.length}
      <span class="chip" title={t("Recebidas")}><Icon name="arrow-down-left" size={12} />{counts.in}</span>
      {#if kind === "ws"}<span class="chip" title={t("Enviadas")}><Icon name="arrow-up-right" size={12} />{counts.out}</span>{/if}
    {/if}
    <span class="spacer"></span>
    {#if all.length}
      <button class="btn ghost small" onclick={() => (clearedAt = all.at(-1)?.seq ?? 0)} title={t("Esconde as mensagens até agora")} data-testid="stream-clear">
        <Icon name="trash" size={13} />{t("Limpar")}
      </button>
    {/if}
  </div>

  {#if all.length}
    <div class="filters">
      <div class="search">
        <Icon name="funnel" size={13} />
        <input class="field mono" placeholder={t("Filtrar mensagens")} bind:value={filter} spellcheck="false" data-testid="stream-filter" />
      </div>
      <label class="check"><input type="checkbox" bind:checked={hideInfo} /> {t("só mensagens")}</label>
    </div>
  {/if}

  <div class="list" bind:this={list} onscroll={onScroll} data-testid="stream-messages" role="log" aria-live="polite">
    {#if !all.length}
      <EmptyState icon={kind === "ws" ? "plug" : "broadcast"} title={kind === "ws" ? "WebSocket" : "Server-Sent Events"}>
        {#if kind === "ws"}
          {t("Clique em Conectar. As mensagens que chegam e as que você manda aparecem aqui, em ordem.")}
        {:else}
          {t("Clique em Conectar. Cada evento que o servidor mandar aparece aqui, com o nome do evento.")}
        {/if}
      </EmptyState>
    {:else if !shown.length}
      <p class="muted none">{filter ? t("Nenhuma mensagem com esse filtro.") : t("Nenhuma mensagem nova.")}</p>
    {:else}
      {#each shown as m (m.seq)}
        <div class="msg {m.dir}" data-testid="stream-msg">
          <span class="ico" title={t(labels[m.dir])}><Icon name={icons[m.dir]} size={13} /></span>
          <span class="ts mono">{time(m.ts)}</span>
          {#if m.event && m.event !== "message"}<span class="ev mono">{m.event}</span>{/if}
          {#if m.dir === "in" || m.dir === "out"}
            <button class="data mono" class:open={expanded[m.seq]} onclick={() => (expanded[m.seq] = !expanded[m.seq])} title={isJson(m) ? t("Clique para formatar") : ""}>
              {#if expanded[m.seq]}<pre>{pretty(m)}</pre>{:else}{m.data}{/if}
            </button>
            <button class="icon copy" aria-label={t("Copiar mensagem")} title={t("Copiar")} onclick={() => copy(m)}><Icon name="copy" size={13} /></button>
          {:else}
            <span class="data note">{m.data}</span>
          {/if}
        </div>
      {/each}
    {/if}
  </div>

  {#if kind === "ws"}
    <div class="composer">
      <textarea
        class="field mono"
        rows="3"
        placeholder={open ? t("Mensagem (texto ou JSON, aceita {{variáveis}}) · Ctrl+Enter manda") : t("Conecte para mandar mensagens")}
        bind:value={tab.streamDraft}
        onkeydown={onKey}
        disabled={!open}
        spellcheck="false"
        data-testid="stream-input"
      ></textarea>
      <button class="btn primary" onclick={send} disabled={!open || sending || !tab.streamDraft?.trim()} data-testid="stream-send">
        <Icon name="send" size={14} />{t("Mandar")}
      </button>
    </div>
  {/if}
</div>

<style>
  .stream {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--border);
    flex-wrap: wrap;
  }

  .state {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
    font-size: 13px;
    color: var(--muted);
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--muted);
  }

  .state.on {
    color: var(--ok);
  }

  .state.on .dot {
    background: var(--ok);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--ok) 25%, transparent);
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 12px;
    color: var(--muted);
    background: var(--surface-2);
    border: 1px solid var(--border);
  }

  .small {
    font-size: 12px;
  }

  .filters {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--border);
  }

  .search {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
  }

  .search input {
    flex: 1;
    min-width: 0;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--muted);
    white-space: nowrap;
  }

  .list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 6px 0;
  }

  .none {
    padding: 16px;
    font-size: 13px;
  }

  .msg {
    display: grid;
    grid-template-columns: 18px auto auto minmax(0, 1fr) auto;
    align-items: start;
    gap: 8px;
    padding: 5px 12px;
    font-size: 12.5px;
    border-left: 3px solid transparent;
  }

  .msg:hover {
    background: var(--surface-2);
  }

  .msg.in {
    border-left-color: color-mix(in srgb, var(--ok) 60%, transparent);
  }

  .msg.out {
    border-left-color: color-mix(in srgb, var(--accent) 70%, transparent);
  }

  .ico {
    display: inline-flex;
    padding-top: 2px;
    color: var(--muted);
  }

  .in .ico {
    color: var(--ok);
  }

  .out .ico {
    color: var(--accent);
  }

  .error .ico,
  .error .note {
    color: var(--danger);
  }

  .ts {
    color: var(--muted);
    font-size: 11.5px;
    padding-top: 1px;
  }

  .ev {
    font-size: 11px;
    padding: 0 6px;
    border-radius: 4px;
    color: var(--sse);
    background: color-mix(in srgb, var(--sse) 14%, transparent);
  }

  /* Sem evento: a coluna fica vazia. */
  .msg > .data,
  .msg > .note {
    grid-column: 4;
  }

  .data {
    border: 0;
    background: none;
    color: var(--text);
    text-align: left;
    padding: 0;
    font-size: 12.5px;
    white-space: pre-wrap;
    word-break: break-word;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    cursor: pointer;
  }

  .data.open {
    display: block;
  }

  .data pre {
    margin: 0;
    font: inherit;
    white-space: pre-wrap;
  }

  .note {
    color: var(--muted);
    font-style: italic;
  }

  .copy {
    opacity: 0;
    grid-column: 5;
  }

  .msg:hover .copy,
  .copy:focus-visible {
    opacity: 1;
  }

  .composer {
    display: flex;
    gap: 8px;
    align-items: flex-end;
    padding: 10px 12px;
    border-top: 1px solid var(--border);
  }

  .composer textarea {
    flex: 1;
    resize: vertical;
    min-height: 44px;
    font-size: 12.5px;
  }
</style>
