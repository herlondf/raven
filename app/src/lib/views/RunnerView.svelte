<script lang="ts">
  import EmptyState from "$lib/components/EmptyState.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import { store } from "$lib/store.svelte";
  import { formatTime, methodColor, statusClass } from "$lib/format";

  let target = $state("");
  let env = $state<string>("");
  let expanded = $state<Record<number, boolean>>({});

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
    <select class="field" bind:value={target} aria-label="O que rodar" data-testid="runner-target">
      <option value="">Tudo</option>
      {#each folders as f (f)}<option value={f}>{f}</option>{/each}
      {#if target && !folders.includes(target)}<option value={target}>{target}</option>{/if}
    </select>
    <select class="field" bind:value={env} aria-label="Ambiente" data-testid="runner-env">
      <option value="">Ambiente ativo{store.activeEnv ? ` (${store.activeEnv})` : ""}</option>
      {#each store.environments as e (e)}<option value={e}>{e}</option>{/each}
    </select>
    <button class="btn primary" disabled={r.running} onclick={() => store.runTarget(target, env || null)} data-testid="runner-run">
      {r.running ? "Rodando…" : "Rodar"}
    </button>
  </header>

  <div class="body">
    {#if r.running || r.items.length}
      <div class="summary" data-testid="runner-summary">
        {#if report}
          <span class="verdict" class:fail={!report.passed}>{report.passed ? "Passou" : "Falhou"}</span>
          <span>{report.requests} requisições · {report.failed_requests} com falha</span>
          <span>{report.tests - report.failed_tests}/{report.tests} testes</span>
          <span>{formatTime(report.duration_ms)}</span>
          {#if report.environment}<span>ambiente {report.environment}</span>{/if}
        {:else}
          <span>Rodando {r.items.length}/{r.total}…</span>
        {/if}
        <progress max={r.total || 1} value={r.items.length}></progress>
      </div>
      <ul class="items" data-testid="runner-items">
        {#each r.items as item, i (i)}
          <li class:fail={!item.passed} data-testid="runner-item-{i}">
            <button class="row" onclick={() => (expanded[i] = !expanded[i])}>
              <span class="mark"><Icon name={item.passed ? "check" : "x"} size={16} /></span>
              <span class="method" style:color={methodColor(item.method)}>{item.method}</span>
              <span class="name">{item.name}</span>
              <span class="status {statusClass(item.status)}">{item.status ?? "—"}</span>
              <span class="time">{item.elapsed_ms != null ? formatTime(item.elapsed_ms) : ""}</span>
              <span class="tests">{item.tests.filter((t) => t.passed).length}/{item.tests.length}</span>
            </button>
            {#if expanded[i] || !item.passed}
              <div class="detail">
                {#if item.error}<p class="err mono">{item.error}</p>{/if}
                {#each item.tests as t, j (j)}
                  <p class="t" class:fail={!t.passed}>
                    <Icon name={t.passed ? "check" : "x"} size={13} /> {t.name}{#if !t.passed && t.error}<span class="mono">: {t.error}</span>{/if}
                  </p>
                {/each}
                <button class="link" onclick={() => store.openRequest(item.path)}>Abrir requisição</button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <EmptyState icon="runner" title="Rode uma pasta inteira de uma vez">
        Roda as requisições em ordem, com scripts e testes, e mostra o relatório. Escolha uma pasta e clique em Rodar.
        No terminal: <code>raven-cli run {target || ""}</code>.
      </EmptyState>
    {/if}
  </div>
</div>

<style>
  .body {
    overflow: auto;
    padding: 0 16px 24px;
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
    font-weight: 700;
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
    font-weight: 700;
    color: var(--ok);
  }

  li.fail .mark {
    color: var(--danger);
  }

  .method {
    font-family: var(--mono);
    font-size: 11px;
    font-weight: 700;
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
