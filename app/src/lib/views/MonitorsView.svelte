<script lang="ts">
  import EmptyState from "$lib/components/EmptyState.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { formatDateTime, formatTime } from "$lib/format";
  import type { MonitorConfig } from "$lib/types";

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
      "Monitor salvo",
    );
    if (list) {
      store.monitors = list;
      editing = false;
    }
  }

  async function remove(name: string) {
    if (!(await store.confirm(`Apagar o monitor "${name}"?`, "Apagar"))) return;
    const list = await store.attempt(() => api.deleteMonitor(name));
    if (list) store.monitors = list;
  }
</script>

<div class="view" data-testid="monitors-view">
  <header class="view-head">
    <h2>Monitors</h2>
    <span class="spacer"></span>
    <button class="btn primary" onclick={() => edit()} data-testid="monitor-new">Novo monitor</button>
  </header>
  <div class="body">
    <p class="hint">Rodam uma pasta de tempos em tempos enquanto o app está aberto e avisam quando algo falha.</p>

    {#if editing}
      <form class="card form" onsubmit={save} data-testid="monitor-form">
        <label>Nome <input class="field" bind:value={form.name} required data-testid="monitor-name" /></label>
        <label>
          Pasta
          <select class="field" bind:value={form.target} data-testid="monitor-target">
            <option value="">Tudo</option>
            {#each folders as f (f)}<option value={f}>{f}</option>{/each}
          </select>
        </label>
        <label>
          Ambiente
          <select class="field" bind:value={form.environment} data-testid="monitor-env">
            <option value={null}>Ativo na hora</option>
            {#each store.environments as e (e)}<option value={e}>{e}</option>{/each}
          </select>
        </label>
        <label>A cada (segundos) <input class="field" type="number" min="5" bind:value={form.interval_secs} data-testid="monitor-interval" /></label>
        <label class="check"><input type="checkbox" bind:checked={form.enabled} data-testid="monitor-enabled" /> ligado</label>
        <div class="actions">
          <button type="button" class="btn" onclick={() => (editing = false)}>Cancelar</button>
          <button type="submit" class="btn primary" data-testid="monitor-save">Salvar</button>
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
            {m.config.target || "tudo"} · a cada {m.config.interval_secs} s{m.config.environment ? ` · ${m.config.environment}` : ""}
            {m.running ? "" : " · pausado"}
          </span>
          <span class="spacer"></span>
          <button class="btn" onclick={() => store.attempt(() => api.runMonitor(m.config.name))} data-testid="monitor-run-{m.config.name}">Rodar agora</button>
          <button class="btn" onclick={() => edit(m.config)}>Editar</button>
          <button class="btn danger-text" onclick={() => remove(m.config.name)}>Apagar</button>
        </div>
        {#if m.results.length}
          <ul class="results">
            {#each m.results.slice(0, 8) as r, i (i)}
              <li class:fail={!r.passed}>
                <span><Icon name={r.passed ? "check" : "x"} size={14} /></span>
                <span class="muted">{formatDateTime(r.ts)}</span>
                <span>{r.requests} req · {r.failed_requests} com falha · {formatTime(r.duration_ms)}</span>
                {#if r.summary}<span class="mono summary">{r.summary}</span>{/if}
              </li>
            {/each}
          </ul>
        {:else}
          <p class="muted small">Ainda não rodou.</p>
        {/if}
      </section>
    {:else}
      {#if !editing}
        <EmptyState icon="monitors" title="Nenhum monitor">
          Um monitor roda uma pasta a cada tantos minutos enquanto o app está aberto e avisa quando algum teste falha.
          {#snippet action()}<button class="btn primary" onclick={() => edit()}>Criar monitor</button>{/snippet}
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

  .summary {
    font-size: 12px;
  }

  .small {
    font-size: 13px;
    margin: 8px 0 0;
  }
</style>
