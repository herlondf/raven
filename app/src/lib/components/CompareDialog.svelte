<script lang="ts">
  // Comparar respostas: duas do histórico, ou a mesma requisição em dois ambientes.
  import Icon from "./Icon.svelte";
  import { store, toRequest } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { formatSize, formatTime, statusClass } from "$lib/format";
  import { t, tn } from "$lib/i18n.svelte";
  import type { Comparison, DiffLine, HistoryEntry } from "$lib/types";

  type Mode = "history" | "envs";

  const tab = $derived(store.tabs.find((t) => t.id === store.compareFor) ?? null);

  let mode = $state<Mode>("history");
  let entries = $state<HistoryEntry[]>([]);
  let histA = $state<number | null>(null);
  let histB = $state<number | null>(null);
  let envA = $state("");
  let envB = $state("");
  let sortKeys = $state(true);
  let onlyChanges = $state(true);
  let result = $state<Comparison | null>(null);
  let error = $state("");
  let busy = $state(false);

  // Respostas desta requisição (pelo arquivo, ou método + URL se for avulsa).
  $effect(() => {
    const t = tab;
    void store.historyVersion;
    if (!t) return;
    api.history(500).then((all) => {
      entries = all.filter((e) => (t.path ? e.path === t.path : e.method === t.method && !e.path)).slice(0, 50);
      if (entries.length >= 2 && (histA === null || !entries.some((e) => e.id === histA))) {
        histB = entries[0].id;
        histA = entries[1].id;
      }
      if (entries.length < 2 && store.environments.length >= 2) mode = "envs";
    });
  });

  $effect(() => {
    if (!tab) return;
    const envs = store.environments;
    if (!envA || !envs.includes(envA)) envA = store.activeEnv ?? envs[0] ?? "";
    if (!envB || !envs.includes(envB) || envB === envA) envB = envs.find((e) => e !== envA) ?? "";
  });

  // Histórico: compara assim que escolhe.
  $effect(() => {
    if (!tab || mode !== "history" || histA === null || histB === null) return;
    const [a, b, sk] = [histA, histB, sortKeys];
    api.compareHistory(a, b, sk).then(
      (c) => ((result = c), (error = "")),
      (e) => ((result = null), (error = String(e))),
    );
  });

  async function runEnvs() {
    if (!tab || !envA || !envB) return;
    busy = true;
    error = "";
    try {
      result = await api.compareEnvironments(tab.path, toRequest(tab), envA, envB, sortKeys);
      store.historyVersion++;
    } catch (e) {
      result = null;
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function setMode(m: Mode) {
    mode = m;
    result = null;
    error = "";
  }

  /** Linhas a mostrar: com "só diferenças", 3 de contexto em volta e "…" no resto. */
  const rows = $derived.by(() => {
    const body = result?.body ?? [];
    if (!onlyChanges) return body.map((l) => ({ l, gap: 0 }));
    const near = body.map((_, i) => body.slice(Math.max(0, i - 3), i + 4).some((x) => x.op !== "same"));
    const out: { l: DiffLine | null; gap: number }[] = [];
    let gap = 0;
    body.forEach((l, i) => {
      if (near[i]) {
        if (gap) out.push({ l: null, gap });
        gap = 0;
        out.push({ l, gap: 0 });
      } else gap++;
    });
    if (gap) out.push({ l: null, gap });
    return out;
  });

  function when(ts: number) {
    return new Date(ts).toLocaleString([], { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit" });
  }

  let dialog = $state<HTMLDivElement | null>(null);
  let back: HTMLElement | null = null;
  $effect(() => {
    if (!tab || !dialog) return;
    back = document.activeElement as HTMLElement | null;
    dialog.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
    return () => back?.focus();
  });

  function trap(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
      return;
    }
    if (e.key !== "Tab" || !dialog) return;
    const items = [...dialog.querySelectorAll<HTMLElement>("button:not([disabled]), select, input, [tabindex]:not([tabindex='-1'])")];
    if (!items.length) return;
    const i = items.indexOf(document.activeElement as HTMLElement);
    const next = e.shiftKey ? (i <= 0 ? items.length - 1 : i - 1) : i === items.length - 1 ? 0 : i + 1;
    items[next].focus();
    e.preventDefault();
  }

  function close() {
    store.compareFor = null;
    result = null;
  }
</script>

{#if tab}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={close}>
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="dialog" role="dialog" tabindex="-1" aria-modal="true" aria-label={t("Comparar respostas")} bind:this={dialog} onkeydown={trap} onclick={(e) => e.stopPropagation()} data-testid="compare-dialog">
      <header>
        <Icon name="switch" size={18} />
        <h3>{t("Comparar respostas")}</h3>
        <span class="sub">{tab.name}</span>
        <span class="spacer"></span>
        <button class="icon" onclick={close} aria-label={t("Fechar")}><Icon name="x" size={16} /></button>
      </header>

      <div class="bar">
        <div class="segmented" role="radiogroup" aria-label={t("O que comparar")}>
          <button role="radio" aria-checked={mode === "history"} onclick={() => setMode("history")} data-testid="compare-mode-history">{t("Duas do histórico")}</button>
          <button role="radio" aria-checked={mode === "envs"} onclick={() => setMode("envs")} data-testid="compare-mode-envs">{t("Dois ambientes")}</button>
        </div>
        {#if mode === "history"}
          {#if entries.length >= 2}
            <select class="field" bind:value={histA} aria-label={t("Resposta A")} data-testid="compare-a">
              {#each entries as e (e.id)}<option value={e.id}>#{e.id} · {when(e.ts)} · {e.status ?? t("erro")}</option>{/each}
            </select>
            <Icon name="switch" size={14} />
            <select class="field" bind:value={histB} aria-label={t("Resposta B")} data-testid="compare-b">
              {#each entries as e (e.id)}<option value={e.id}>#{e.id} · {when(e.ts)} · {e.status ?? t("erro")}</option>{/each}
            </select>
          {:else}
            <span class="muted small">{t("Envie a requisição pelo menos duas vezes para comparar.")}</span>
          {/if}
        {:else if store.environments.length >= 2}
          <select class="field" bind:value={envA} aria-label={t("Ambiente A")} data-testid="compare-env-a">
            {#each store.environments as e (e)}<option value={e}>{e}</option>{/each}
          </select>
          <Icon name="switch" size={14} />
          <select class="field" bind:value={envB} aria-label={t("Ambiente B")} data-testid="compare-env-b">
            {#each store.environments as e (e)}<option value={e}>{e}</option>{/each}
          </select>
          <button class="btn primary" onclick={runEnvs} disabled={busy || envA === envB} data-testid="compare-run">
            <Icon name="send" size={14} />{busy ? t("Enviando…") : t("Enviar nos dois")}
          </button>
        {:else}
          <span class="muted small">{t("Crie pelo menos dois ambientes para comparar.")}</span>
        {/if}
      </div>
      <div class="bar opts">
        <label class="check"><input type="checkbox" bind:checked={sortKeys} /> {t("ignorar ordem das chaves do JSON")}</label>
        <label class="check"><input type="checkbox" bind:checked={onlyChanges} /> {t("só as diferenças")}</label>
      </div>

      {#if error}
        <p class="err">{error}</p>
      {:else if result}
        <div class="sides" data-testid="compare-summary">
          {#each [result.a, result.b] as side, i (i)}
            <div class="side">
              <span class="tag {i ? 'b' : 'a'}">{i ? "B" : "A"}</span>
              <strong class="label">{side.label}</strong>
              {#if side.status != null}<span class="status {statusClass(side.status)}">{side.status}</span>{/if}
              {#if side.elapsed_ms != null}<span class="muted">{formatTime(side.elapsed_ms)}</span>{/if}
              {#if side.size != null}<span class="muted">{formatSize(side.size)}</span>{/if}
              {#if side.error}<span class="err-inline">{side.error}</span>{/if}
            </div>
          {/each}
          <span class="verdict" class:same={result.same}>
            {#if result.same}
              <Icon name="check-circle" size={15} /> {t("Iguais")}
            {:else}
              <span class="add">+{result.added}</span> <span class="del">−{result.removed}</span>
            {/if}
          </span>
        </div>

        <div class="diff" data-testid="compare-diff">
          {#if result.headers.length}
            <table class="hdrs">
              <thead><tr><th>Header</th><th>A</th><th>B</th></tr></thead>
              <tbody>
                {#each result.headers as h (h.name)}
                  <tr><td class="mono">{h.name}</td><td class="mono del">{h.a ?? "—"}</td><td class="mono add">{h.b ?? "—"}</td></tr>
                {/each}
              </tbody>
            </table>
          {/if}
          {#if !result.body.length}
            <p class="muted small pad">{t("Sem corpo nas duas respostas.")}</p>
          {:else if result.same}
            <p class="muted small pad">{sortKeys ? t("O corpo é igual (sem contar a ordem das chaves).") : t("O corpo é igual.")}</p>
          {/if}
          {#if !result.same || !onlyChanges}
            <div class="lines mono" data-sensitive>
              {#each rows as r, i (i)}
                {#if r.l}
                  <div class="ln {r.l.op}">
                    <span class="n">{r.l.a ?? ""}</span><span class="n">{r.l.b ?? ""}</span><span class="sign">{r.l.op === "add" ? "+" : r.l.op === "del" ? "−" : ""}</span><span class="t">{r.l.text}</span>
                  </div>
                {:else}
                  <div class="ln gap">⋯ {tn(r.gap, "{n} linha igual", "{n} linhas iguais")}</div>
                {/if}
              {/each}
            </div>
          {/if}
        </div>
      {:else if mode === "envs"}
        <p class="hint pad">{t("Manda a requisição nos dois ambientes (as duas vão para o histórico) e mostra o que mudou.")}</p>
      {/if}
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
    width: min(980px, calc(100vw - 48px));
    height: min(680px, calc(100vh - 64px));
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
    color: var(--muted);
    font-size: 13px;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 14px 8px;
    flex-wrap: wrap;
  }

  .bar select {
    max-width: 260px;
  }

  .opts {
    gap: 18px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border);
  }

  .check {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--muted);
  }

  .small {
    font-size: 12.5px;
  }

  .pad {
    padding: 12px 14px;
    margin: 0;
  }

  .err {
    margin: 12px 14px;
    color: var(--danger);
    font-family: var(--mono);
    font-size: 12.5px;
  }

  .sides {
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 10px 14px;
    border-bottom: 1px solid var(--border);
    flex-wrap: wrap;
  }

  .side {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }

  .tag {
    display: inline-grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 700;
  }

  .tag.a {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 16%, transparent);
  }

  .tag.b {
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 16%, transparent);
  }

  .status {
    font-weight: 700;
  }

  .err-inline {
    color: var(--danger);
    font-size: 12px;
  }

  .verdict {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .verdict.same {
    color: var(--ok);
    gap: 4px;
  }

  .add {
    color: var(--ok);
  }

  .del {
    color: var(--danger);
  }

  .diff {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .hdrs {
    width: calc(100% - 28px);
    margin: 10px 14px;
    border-collapse: collapse;
    font-size: 12.5px;
  }

  .hdrs th,
  .hdrs td {
    text-align: left;
    padding: 4px 8px;
    border-bottom: 1px solid var(--border);
    vertical-align: top;
    word-break: break-all;
  }

  .hdrs th {
    color: var(--muted);
    font-weight: 600;
    font-size: 11.5px;
  }

  .lines {
    font-size: 12.5px;
    line-height: 1.55;
    padding: 6px 0 14px;
  }

  .ln {
    display: grid;
    grid-template-columns: 44px 44px 18px minmax(0, 1fr);
    padding-right: 14px;
  }

  .ln .n {
    color: var(--muted);
    text-align: right;
    padding-right: 8px;
    user-select: none;
    opacity: 0.7;
  }

  .ln .sign {
    text-align: center;
    font-weight: 700;
  }

  .ln .t {
    white-space: pre-wrap;
    word-break: break-word;
  }

  .ln.add {
    background: color-mix(in srgb, var(--ok) 13%, transparent);
  }

  .ln.add .sign {
    color: var(--ok);
  }

  .ln.del {
    background: color-mix(in srgb, var(--danger) 13%, transparent);
  }

  .ln.del .sign {
    color: var(--danger);
  }

  .ln.gap {
    display: block;
    padding: 2px 14px 2px 106px;
    color: var(--muted);
    font-size: 11.5px;
    background: var(--surface);
  }
</style>
