<script lang="ts">
  import EmptyState from "$lib/components/EmptyState.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import { store } from "$lib/store.svelte";
  import { formatTime, methodColor, statusClass } from "$lib/format";
  import { api, saveDialog } from "$lib/api";
  import { open } from "@tauri-apps/plugin-dialog";
  import { t } from "$lib/i18n.svelte";

  let target = $state("");
  let env = $state<string>("");
  let expanded = $state<Record<number, boolean>>({});

  // Opções da execução.
  let dataFile = $state("");
  let dataRows = $state<Record<string, string>[] | null>(null);
  let dataError = $state("");
  let iterations = $state(1);
  let delay = $state(0);
  let bail = $state(false);

  const columns = $derived(dataRows?.length ? Object.keys(dataRows[0]) : []);

  async function loadData() {
    dataError = "";
    dataRows = null;
    if (!dataFile.trim()) return;
    try {
      dataRows = await api.loadRunData(dataFile.trim());
    } catch (e) {
      dataError = String(e);
    }
  }

  async function pickData() {
    const p = await open({
      multiple: false,
      directory: false,
      title: t("Dados do runner"),
      filters: [{ name: t("CSV ou JSON"), extensions: ["csv", "json"] }],
    });
    if (typeof p === "string") {
      dataFile = p;
      loadData();
    }
  }

  function clearData() {
    dataFile = "";
    dataRows = null;
    dataError = "";
  }

  function start() {
    store.runTarget(
      target,
      env || null,
      { iterations: dataRows ? null : Math.max(1, iterations || 1), delay_ms: Math.max(0, delay || 0), bail },
      dataRows ? dataFile.trim() : null,
    );
  }

  async function exportAs(format: "junit" | "html") {
    const ext = format === "junit" ? "xml" : "html";
    const path = await saveDialog({ title: t("Salvar relatório"), defaultPath: `relatorio-raven.${ext}` });
    if (path) await store.attempt(() => api.exportRun(path, format), t("Relatório salvo em {path}", { path }));
  }

  /** Cabeçalho "Volta N" antes do primeiro item de cada volta. */
  function newIteration(i: number) {
    const items = r.items;
    return (report?.iterations ?? (r.items.at(-1)?.iteration ?? 0) + 1) > 1 && (i === 0 || items[i - 1].iteration !== items[i].iteration);
  }

  const r = $derived(store.run);
  const report = $derived(r.report);
  const folders = $derived.by(() => {
    const out: string[] = [];
    const walk = (nodes: typeof store.tree) => {
      for (const n of nodes) if (n.kind === "folder") (out.push(n.path), walk(n.children));
    };
    walk(store.tree);
    return out;
  });

  $effect(() => {
    if (r.target && !target) target = r.target;
  });
</script>

<div class="view" data-testid="runner-view">
  <header class="view-head">
    <h2>Runner</h2>
    <select class="field" bind:value={target} aria-label={t("O que rodar")} data-testid="runner-target">
      <option value="">{t("Tudo")}</option>
      {#each folders as f (f)}<option value={f}>{f}</option>{/each}
      {#if target && !folders.includes(target)}<option value={target}>{target}</option>{/if}
    </select>
    <select class="field" bind:value={env} aria-label={t("Ambiente")} data-testid="runner-env">
      <option value="">{t("Ambiente ativo")}{store.activeEnv ? ` (${store.activeEnv})` : ""}</option>
      {#each store.environments as e (e)}<option value={e}>{e}</option>{/each}
    </select>
    <span class="spacer"></span>
    <button class="btn primary" disabled={r.running || !!dataError} onclick={start} data-testid="runner-run">
      <Icon name="play" size={14} />{r.running ? t("Rodando…") : t("Rodar")}
    </button>
  </header>

  <div class="opts" data-testid="runner-options">
    <div class="opt data">
      <label for="run-data">{t("Dados")}</label>
      <div class="inline">
        <input
          id="run-data"
          class="field mono"
          placeholder={t("CSV ou JSON: cada linha vira uma volta")}
          bind:value={dataFile}
          onchange={loadData}
          spellcheck="false"
          data-testid="runner-data"
        />
        <button class="btn" onclick={pickData}>{t("Escolher…")}</button>
        {#if dataFile}<button class="icon" aria-label={t("Tirar dados")} title={t("Tirar dados")} onclick={clearData}><Icon name="x" size={14} /></button>{/if}
      </div>
      {#if dataError}
        <span class="err small">{dataError}</span>
      {:else if dataRows}
        <span class="muted small" data-testid="runner-data-info">{t("{n} linha(s)", { n: dataRows.length })} · {#each columns as c, i (c)}{i ? ", " : ""}<code>{`{{${c}}}`}</code>{/each}</span>
      {/if}
    </div>
    <div class="opt">
      <label for="run-iter">{t("Voltas")}</label>
      <input id="run-iter" class="field num" type="number" min="1" bind:value={iterations} disabled={!!dataRows} title={dataRows ? t("Com dados, uma volta por linha") : ""} data-testid="runner-iterations" />
    </div>
    <div class="opt">
      <label for="run-delay">{t("Atraso")}</label>
      <div class="inline"><input id="run-delay" class="field num" type="number" min="0" step="100" bind:value={delay} data-testid="runner-delay" /><span class="muted small">ms</span></div>
    </div>
    <label class="check"><input type="checkbox" bind:checked={bail} data-testid="runner-bail" /> {t("Parar na 1ª falha")}</label>
  </div>

  <div class="body">
    {#if r.running || r.items.length}
      <div class="summary" data-testid="runner-summary">
        {#if report}
          <span class="verdict" class:fail={!report.passed}>{report.passed ? t("Passou") : t("Falhou")}</span>
          <span>{t("{requests} requisições · {failed} com falha", { requests: report.requests, failed: report.failed_requests })}</span>
          <span>{t("{passed}/{total} testes", { passed: report.tests - report.failed_tests, total: report.tests })}</span>
          <span>{formatTime(report.duration_ms)}</span>
          {#if report.iterations > 1}<span>{t("{n} voltas", { n: report.iterations })}</span>{/if}
          {#if report.environment}<span>{t("ambiente {name}", { name: report.environment })}</span>{/if}
        {:else}
          <span>{t("Rodando {done}/{total}…", { done: r.items.length, total: r.total })}</span>
        {/if}
        <progress max={r.total || 1} value={r.items.length}></progress>
        {#if report}
          <button class="btn ghost" onclick={() => exportAs("html")} data-testid="runner-export-html"><Icon name="export" size={14} />HTML</button>
          <button class="btn ghost" onclick={() => exportAs("junit")} data-testid="runner-export-junit"><Icon name="export" size={14} />JUnit</button>
        {/if}
      </div>
      <ul class="items" data-testid="runner-items">
        {#each r.items as item, i (i)}
          {#if newIteration(i)}<li class="iter">{t("Volta {n}", { n: item.iteration + 1 })}</li>{/if}
          <li class:fail={!item.passed} data-testid="runner-item-{i}">
            <button class="row" onclick={() => (expanded[i] = !expanded[i])}>
              <span class="mark"><Icon name={item.passed ? "check" : "x"} size={16} /></span>
              <span class="method" style:color={methodColor(item.method)}>{item.method}</span>
              <span class="name">{item.name}</span>
              <span class="status {statusClass(item.status)}">{item.status ?? "—"}</span>
              <span class="time">{item.elapsed_ms != null ? formatTime(item.elapsed_ms) : ""}</span>
              <span class="tests">{item.tests.filter((x) => x.passed).length}/{item.tests.length}</span>
            </button>
            {#if expanded[i] || !item.passed}
              <div class="detail">
                {#if item.error}<p class="err mono">{item.error}</p>{/if}
                {#each item.tests as tt, j (j)}
                  <p class="t" class:fail={!tt.passed}>
                    <Icon name={tt.passed ? "check" : "x"} size={13} /> {tt.name}{#if !tt.passed && tt.error}<span class="mono">: {tt.error}</span>{/if}
                  </p>
                {/each}
                <button class="link" onclick={() => store.openRequest(item.path)}>{t("Abrir requisição")}</button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <EmptyState icon="runner" title={t("Rode uma pasta inteira de uma vez")}>
        {t("Roda as requisições em ordem, com scripts e testes, e mostra o relatório. Escolha uma pasta e clique em Rodar.")}
        {t("No terminal:")} <code>raven-cli run {target || ""}</code>.
      </EmptyState>
    {/if}
  </div>
</div>

<style>
  .body {
    overflow: auto;
    padding: 0 16px 24px;
  }

  .opts {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 12px 20px;
    padding: 0 16px 14px;
    border-bottom: 1px solid var(--border);
    margin-bottom: 4px;
  }

  .opt {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .opt label {
    font-size: 12px;
    color: var(--muted);
  }

  .opt.data {
    flex: 1 1 360px;
    min-width: 0;
  }

  .opt.data input {
    flex: 1;
    min-width: 0;
  }

  .inline {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .num {
    width: 90px;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    padding-bottom: 7px;
  }

  .small {
    font-size: 12px;
  }

  .iter {
    padding: 6px 10px;
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
    background: var(--surface-2);
  }

  .summary {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
    padding: 10px 0 14px;
    color: var(--muted);
  }

  .verdict {
    font-weight: 600;
    color: var(--ok);
    font-size: 16px;
  }

  .verdict.fail {
    color: var(--danger);
  }

  progress {
    flex: 1;
    min-width: 120px;
    accent-color: var(--accent);
  }

  .items {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .items li + li {
    border-top: 1px solid var(--border);
  }

  .row {
    width: 100%;
    display: grid;
    grid-template-columns: 20px 56px 1fr 60px 80px 50px;
    gap: 8px;
    align-items: center;
    border: 0;
    background: none;
    text-align: left;
    padding: 8px 10px;
  }

  .mark {
    font-weight: 600;
    color: var(--ok);
  }

  li.fail .mark {
    color: var(--danger);
  }

  .method {
    font-family: var(--mono);
    font-size: 11px;
    font-weight: 600;
  }

  .status,
  .time,
  .tests {
    font-variant-numeric: tabular-nums;
    font-size: 13px;
  }

  .time,
  .tests {
    color: var(--muted);
  }

  .detail {
    padding: 0 10px 10px 38px;
    font-size: 13px;
  }

  .detail p {
    margin: 2px 0;
  }

  .t {
    color: var(--ok);
  }

  .t.fail,
  .err {
    color: var(--danger);
  }

  .link {
    border: 0;
    background: none;
    color: var(--accent);
    padding: 4px 0 0;
    font-size: 13px;
  }

  code {
    font-family: var(--mono);
    font-size: 12px;
  }
</style>
