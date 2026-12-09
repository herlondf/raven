<script lang="ts">
  import EmptyState from "$lib/components/EmptyState.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import MonitorChart from "$lib/components/MonitorChart.svelte";
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import { formatDateTime, formatTime } from "$lib/format";
  import type { MonitorConfig, MonitorResult } from "$lib/types";

  /** Tempos de uma requisição, do mais antigo ao mais novo (para a linha). */
  function series(results: MonitorResult[], path: string): number[] {
    const out: number[] = [];
    for (let i = results.length - 1; i >= 0; i--) {
      const t = results[i].timings?.find((x) => x.path === path);
      if (t?.elapsed_ms != null) out.push(t.elapsed_ms);
    }
    return out;
  }

  function spark(v: number[], w = 90, h = 20): string {
    if (v.length < 2) return "";
    const max = Math.max(...v, 1);
    return v.map((n, i) => `${((i / (v.length - 1)) * w).toFixed(1)},${(h - 1 - (n / max) * (h - 2)).toFixed(1)}`).join(" ");
  }

  let showRuns = $state<Record<string, boolean>>({});

  let form = $state<MonitorConfig>({ name: "", target: "", environment: null, interval_secs: 300, enabled: true });
  let editing = $state(false);

  const folders = $derived.by(() => {
    const out: string[] = [];
    const walk = (nodes: typeof store.tree) => {
      for (const n of nodes) if (n.kind === "folder") (out.push(n.path), walk(n.children));
    };
    walk(store.tree);
    return out;
  });

  $effect(() => {
    api.monitors().then((m) => (store.monitors = m), () => {});
  });

  function edit(cfg?: MonitorConfig) {
    form = cfg ? { ...cfg } : { name: "", target: "", environment: store.activeEnv, interval_secs: 300, enabled: true };
    editing = true;
  }

  async function save(e: Event) {
    e.preventDefault();
    const list = await store.attempt(
      () => api.saveMonitor({ ...form, environment: form.environment || null, interval_secs: Number(form.interval_secs) }),
      t("Monitor salvo"),
    );
    if (list) {
      store.monitors = list;
      editing = false;
    }
  }

  async function remove(name: string) {
    if (!(await store.confirm(t("Apagar o monitor \"{name}\"?", { name }), t("Apagar")))) return;
    const list = await store.attempt(() => api.deleteMonitor(name));
    if (list) store.monitors = list;
  }
</script>

<div class="view" data-testid="monitors-view">
  <header class="view-head">
    <h2>Monitors</h2>
    <span class="spacer"></span>
    <button class="btn primary" onclick={() => edit()} data-testid="monitor-new">{t("Novo monitor")}</button>
  </header>
  <div class="body">
    <p class="hint">{t("Rodam uma pasta de tempos em tempos enquanto o app está aberto e avisam quando algo falha.")}</p>

    {#if editing}
      <form class="card form" onsubmit={save} data-testid="monitor-form">
        <label>{t("Nome")} <input class="field" bind:value={form.name} required data-testid="monitor-name" /></label>
        <label>
          {t("Pasta")}
          <select class="field" bind:value={form.target} data-testid="monitor-target">
            <option value="">{t("Tudo")}</option>
            {#each folders as f (f)}<option value={f}>{f}</option>{/each}
          </select>
        </label>
        <label>
          {t("Ambiente")}
          <select class="field" bind:value={form.environment} data-testid="monitor-env">
            <option value={null}>{t("Ativo na hora")}</option>
            {#each store.environments as e (e)}<option value={e}>{e}</option>{/each}
          </select>
        </label>
        <label>{t("A cada (segundos)")} <input class="field" type="number" min="5" bind:value={form.interval_secs} data-testid="monitor-interval" /></label>
        <label class="check"><input type="checkbox" bind:checked={form.enabled} data-testid="monitor-enabled" /> {t("ligado")}</label>
        <div class="actions">
          <button type="button" class="btn" onclick={() => (editing = false)}>{t("Cancelar")}</button>
          <button type="submit" class="btn primary" data-testid="monitor-save">{t("Salvar")}</button>
        </div>
      </form>
    {/if}

    {#each store.monitors as m (m.config.name)}
      {@const last = m.results[0]}
      <section class="card" data-testid="monitor-{m.config.name}">
        <div class="card-head">
          <span class="dot" class:ok={last?.passed} class:fail={last && !last.passed}></span>
          <strong>{m.config.name}</strong>
          <span class="muted">
            {m.config.target || t("tudo")} · {t("a cada {n} s", { n: m.config.interval_secs })}{m.config.environment ? ` · ${m.config.environment}` : ""}
            {m.running ? "" : ` · ${t("pausado")}`}
          </span>
          <span class="spacer"></span>
          <button class="btn" onclick={() => store.attempt(() => api.runMonitor(m.config.name))} data-testid="monitor-run-{m.config.name}">{t("Rodar agora")}</button>
          <button class="btn" onclick={() => edit(m.config)}>{t("Editar")}</button>
          <button class="btn danger-text" onclick={() => remove(m.config.name)}>{t("Apagar")}</button>
        </div>
        {#if m.results.length}
          {@const st = m.stats}
          <div class="tiles" data-testid="monitor-stats-{m.config.name}">
            <div class="tile"><span class="k">Uptime</span><span class="v">{#if st.uptime < 99}<span class="warn" title={t("Abaixo de 99%")}><Icon name="warning" size={16} /></span>{/if}{st.uptime}%</span><span class="s">{t("{n} rodadas", { n: st.runs })}</span></div>
            <div class="tile"><span class="k">{t("Mediana")}</span><span class="v">{formatTime(st.p50_ms)}</span><span class="s">p50</span></div>
            <div class="tile"><span class="k">p95</span><span class="v">{formatTime(st.p95_ms)}</span><span class="s">{t("95% abaixo disso")}</span></div>
            <div class="tile"><span class="k">{t("Média")}</span><span class="v">{formatTime(st.avg_ms)}</span><span class="s">{t("por rodada")}</span></div>
          </div>
          <MonitorChart results={m.results} p95={st.p95_ms} />
          {#if st.requests.length}
            <table class="reqs">
              <thead><tr><th>{t("Requisição")}</th><th>{t("Tempo")}</th><th class="n">{t("Média")}</th><th class="n">p95</th><th class="n">{t("Falhas")}</th></tr></thead>
              <tbody>
                {#each st.requests as q (q.path)}
                  {@const pts = spark(series(m.results, q.path))}
                  <tr>
                    <td><button class="link" onclick={() => store.openRequest(q.path, false)}>{q.name}</button></td>
                    <td>{#if pts}<svg width="90" height="20" aria-hidden="true"><polyline points={pts} class="spark" /></svg>{/if}</td>
                    <td class="n">{formatTime(q.avg_ms)}</td>
                    <td class="n">{formatTime(q.p95_ms)}</td>
                    <td class="n">{#if q.failures}<span class="bad"><Icon name="x" size={11} /></span>{/if}{q.failures}<span class="muted"> / {q.runs}</span></td>
                  </tr>
                {/each}
              </tbody>
            </table>
          {/if}
          <button class="link more" onclick={() => (showRuns[m.config.name] = !showRuns[m.config.name])}>
            {showRuns[m.config.name] ? t("Esconder rodadas") : t("Ver rodadas ({n})", { n: m.results.length })}
          </button>
          {#if showRuns[m.config.name]}
          <ul class="results">
            {#each m.results.slice(0, 50) as r, i (i)}
              <li class:fail={!r.passed}>
                <span><Icon name={r.passed ? "check" : "x"} size={14} /></span>
                <span class="muted">{formatDateTime(r.ts)}</span>
                <span>{t("{requests} req · {failed} com falha", { requests: r.requests, failed: r.failed_requests })} · {formatTime(r.duration_ms)}</span>
                {#if r.summary}<span class="mono summary">{r.summary}</span>{/if}
              </li>
            {/each}
          </ul>
          {/if}
        {:else}
          <p class="muted small">{t("Ainda não rodou.")}</p>
        {/if}
      </section>
    {:else}
      {#if !editing}
        <EmptyState icon="monitors" title={t("Nenhum monitor")}>
          {t("Um monitor roda uma pasta a cada tantos minutos enquanto o app está aberto e avisa quando algum teste falha.")}
          {#snippet action()}<button class="btn primary" onclick={() => edit()}>{t("Criar monitor")}</button>{/snippet}
        </EmptyState>
      {/if}
    {/each}
  </div>
</div>

<style>
  .body {
    overflow: auto;
    padding: 0 16px 24px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .card {
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 12px;
    background: var(--surface);
  }

  .form {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px 16px;
  }

  .form label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
    color: var(--muted);
  }

  .form .check {
    flex-direction: row;
    align-items: center;
  }

  .actions {
    grid-column: 1 / -1;
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .card-head {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--border);
  }

  .dot.ok {
    background: var(--ok);
  }

  .dot.fail {
    background: var(--danger);
  }

  .results {
    list-style: none;
    margin: 10px 0 0;
    padding: 0;
    font-size: 13px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .results li {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
  }

  .results li.fail {
    color: var(--danger);
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
    margin-top: 12px;
  }

  .tile {
    display: flex;
    flex-direction: column;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
  }

  .tile .k {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
  }

  .tile .v {
    font-size: 20px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .tile .s {
    font-size: 11.5px;
    color: var(--faint);
  }

  .bad {
    color: var(--danger);
    margin-right: 3px;
  }

  .warn {
    color: var(--warn);
    margin-right: 6px;
    display: inline-flex;
    vertical-align: -1px;
  }

  .reqs {
    width: 100%;
    border-collapse: collapse;
    margin-top: 10px;
    font-size: 12.5px;
  }

  .reqs th {
    text-align: left;
    font-weight: 600;
    font-size: 11px;
    color: var(--muted);
    padding: 4px 6px;
    border-bottom: 1px solid var(--border);
  }

  .reqs td {
    padding: 3px 6px;
    border-bottom: 1px solid var(--border);
  }

  .reqs .n {
    text-align: right;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .spark {
    fill: none;
    stroke: var(--muted);
    stroke-width: 1.5;
    stroke-linejoin: round;
  }

  .link {
    background: none;
    border: 0;
    padding: 0;
    color: inherit;
    font: inherit;
    cursor: pointer;
    text-align: left;
  }

  .link:hover {
    color: var(--accent);
  }

  .more {
    margin-top: 10px;
    font-size: 12.5px;
    color: var(--muted);
  }

  .summary {
    font-size: 12px;
  }

  .small {
    font-size: 13px;
    margin: 8px 0 0;
  }
</style>
