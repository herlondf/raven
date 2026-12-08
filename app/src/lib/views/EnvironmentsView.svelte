<script lang="ts">
  import EmptyState from "$lib/components/EmptyState.svelte";
  import { untrack } from "svelte";
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import type { EnvVar } from "$lib/types";

  let vars = $state<EnvVar[]>([]);
  let saved = $state("[]");
  let loadedFor: string | null | undefined = undefined;
  let reveal = $state(false);
  const dirty = $derived(JSON.stringify(clean(vars)) !== saved);

  function clean(v: EnvVar[]) {
    return v.filter((x) => x.key.trim());
  }

  async function load(name: string | null) {
    if (!name) {
      vars = [];
      saved = "[]";
      return;
    }
    const env = await store.attempt(() => api.readEnvironment(name));
    vars = env?.variables ?? [];
    saved = JSON.stringify(clean(vars));
  }

  // Trocar de ambiente sempre recarrega. Se o arquivo mudou (script ou IA),
  // recarrega só quando não há edição em andamento.
  $effect(() => {
    void store.envVersion;
    const name = store.envSelected;
    untrack(() => {
      if (name !== loadedFor || !dirty) {
        loadedFor = name;
        load(name);
      }
    });
  });

  $effect(() => {
    const last = vars[vars.length - 1];
    if (!last || last.key || last.value) vars.push({ key: "", value: "", secret: false });
  });

  async function save() {
    if (!store.envSelected) return;
    const env = { name: store.envSelected, variables: clean(vars) };
    const ok = await store.attempt(() => api.saveEnvironment(env), t("Ambiente salvo"));
    if (ok !== undefined) saved = JSON.stringify(env.variables);
  }

  async function create() {
    const name = await store.ask(t("Nome do ambiente (ex.: dev, homolog, prod)"), "", t("Criar"));
    if (!name) return;
    const slug = name.trim().toLowerCase().replace(/[^a-z0-9_-]+/g, "-");
    const ok = await store.attempt(() => api.saveEnvironment({ name: slug, variables: [] }));
    if (ok !== undefined) {
      store.envSelected = slug;
      if (!store.activeEnv) await store.setEnvironment(slug);
    }
  }

  async function remove() {
    const name = store.envSelected;
    if (!name || !(await store.confirm(t("Apagar o ambiente \"{name}\"?", { name }), t("Apagar")))) return;
    await store.attempt(() => api.deleteEnvironment(name));
  }
</script>

<div class="view" data-testid="environments-view">
  <header class="view-head">
    <h2>{t("Ambientes")}</h2>
    <button class="btn" onclick={create} data-testid="env-create">{t("Novo ambiente")}</button>
  </header>

  <div class="layout">
    <ul class="list">
      {#each store.environments as env (env)}
        <li>
          <button class:selected={env === store.envSelected} onclick={() => (store.envSelected = env)} data-testid="env-item-{env}">
            {env}
            {#if env === store.activeEnv}<span class="badge">{t("ativo")}</span>{/if}
          </button>
        </li>
      {:else}
        <li class="empty">{t("Nenhum ambiente.")}</li>
      {/each}
    </ul>

    {#if store.envSelected}
      <section class="panel">
        <div class="panel-head">
          <strong>{store.envSelected}</strong>
          <span class="spacer"></span>
          {#if store.envSelected !== store.activeEnv}
            <button class="btn" onclick={() => store.setEnvironment(store.envSelected)} data-testid="env-activate">{t("Usar este")}</button>
          {/if}
          <label class="check" class:hidden={store.recording}>
            <input type="checkbox" bind:checked={reveal} data-testid="env-reveal" /> {t("mostrar segredos")}
          </label>
          <button class="btn danger-text" onclick={remove} data-testid="env-delete">{t("Apagar")}</button>
          <button class="btn primary" onclick={save} disabled={!dirty} data-testid="env-save">{t("Salvar")}</button>
        </div>
        <div class="grid head-row"><span>{t("Variável")}</span><span>{t("Valor")}</span><span title={t("Fica em .secret.yaml, fora do git")}>{t("Secreta")}</span><span></span></div>
        {#each vars as v, i (i)}
          <div class="grid">
            <input class="field mono" placeholder={t("nome")} bind:value={v.key} spellcheck="false" data-testid="env-key-{i}" />
            <input
              class="field mono"
              placeholder={t("valor")}
              type={v.secret && (!reveal || store.recording) ? "password" : "text"}
              bind:value={v.value}
              spellcheck="false"
              data-sensitive={v.secret ? "" : undefined}
              data-testid="env-value-{i}"
            />
            <input type="checkbox" bind:checked={v.secret} title={t("Secreta")} data-testid="env-secret-{i}" />
            <button class="icon" disabled={i === vars.length - 1} onclick={() => vars.splice(i, 1)} aria-label={t("Remover")} data-testid="env-remove-{i}">×</button>
          </div>
        {/each}
        <p class="hint">
          {t("Use")} <code>{"{{nome}}"}</code> {t("em URL, headers e corpo. Variáveis secretas ficam em")}
          <code>environments/{store.envSelected}.secret.yaml</code>{t(", que o git ignora. Scripts que criam variáveis novas")}
          (<code>env.set</code>) {t("gravam lá também.")}
        </p>
      </section>
    {:else}
      <EmptyState icon="environments" title={t("Nenhum ambiente ainda")}>
        {t("Um ambiente guarda variáveis como")} <code>{"{{base_url}}"}</code> {t("e")} <code>{"{{token}}"}</code>. {t("Crie um para trocar de dev para produção com um clique.")}
      </EmptyState>
    {/if}
  </div>
</div>

<style>
  .layout {
    display: grid;
    grid-template-columns: 200px 1fr;
    gap: 16px;
    padding: 0 16px 16px;
    min-height: 0;
    overflow: auto;
  }

  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .list button {
    width: 100%;
    text-align: left;
    border: 0;
    background: none;
    padding: 6px 10px;
    border-radius: var(--radius);
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .list button.selected {
    background: var(--surface-2);
    font-weight: 600;
  }

  .badge {
    font-size: 11px;
    color: var(--ok);
  }

  .panel {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .panel-head {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
  }

  .grid {
    display: grid;
    grid-template-columns: minmax(140px, 1fr) 2fr 60px 28px;
    gap: 6px;
    align-items: center;
  }

  .head-row {
    font-size: 12px;
    color: var(--muted);
  }

  .grid input[type="checkbox"] {
    justify-self: center;
  }

  .hidden {
    visibility: hidden;
  }
</style>
