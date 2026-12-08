<script lang="ts">
  // Um exemplo de resposta: o que o mock devolve, quando e com qual atraso.
  import { untrack } from "svelte";
  import CodeEditor from "./CodeEditor.svelte";
  import Icon from "./Icon.svelte";
  import type { Example, ExampleWhen } from "$lib/types";
  import { t } from "$lib/i18n.svelte";

  let { ex, pathNames = [] }: { ex: Example; pathNames?: string[] } = $props();

  type Kind = "params" | "query" | "headers" | "body";
  type RuleRow = { kind: Kind; key: string; value: string };
  const KINDS: [Kind, string][] = [
    ["params", "Parâmetro"],
    ["query", "Query"],
    ["headers", "Header"],
    ["body", "Corpo contém"],
  ];

  function fromWhen(w: ExampleWhen | undefined | null): RuleRow[] {
    if (!w) return [];
    const out: RuleRow[] = [];
    for (const k of ["params", "query", "headers"] as const) for (const [key, value] of Object.entries(w[k] ?? {})) out.push({ kind: k, key, value });
    if (w.body) out.push({ kind: "body", key: "", value: w.body });
    return out;
  }

  // Lido uma vez: o editor é recriado ({#key}) para cada exemplo.
  let rules = $state<RuleRow[]>(untrack(() => fromWhen(ex.when)));

  function sync() {
    const w: ExampleWhen = {};
    for (const r of rules) {
      if (r.kind === "body") {
        if (r.value) w.body = r.value;
      } else if (r.key.trim()) (w[r.kind] ??= {})[r.key.trim()] = r.value;
    }
    ex.when = Object.keys(w).length ? w : undefined;
  }

  function add() {
    rules.push({ kind: pathNames.length ? "params" : "query", key: pathNames[0] ?? "", value: "" });
  }

  function remove(i: number) {
    rules.splice(i, 1);
    sync();
  }

  const TEMPLATES = ["{{request.params.id}}", "{{request.query.x}}", "{{request.headers.x}}", "{{request.body.campo}}", "{{$uuid}}", "{{$isoTimestamp}}", "{{$randomInt}}"];
</script>

<div class="ex-edit" data-testid="example-editor">
  <div class="row">
    <label class="f grow">{t("Nome")}<input class="field" bind:value={ex.name} spellcheck="false" data-testid="example-name" /></label>
    <label class="f">Status<input class="field mono" type="number" min="100" max="599" bind:value={ex.status} data-testid="example-status" /></label>
    <label class="f">{t("Atraso (ms)")}
      <input
        class="field mono"
        type="number"
        min="0"
        step="100"
        value={ex.delay_ms ?? ""}
        oninput={(e) => {
          const n = Number((e.target as HTMLInputElement).value);
          ex.delay_ms = n > 0 ? n : undefined;
        }}
        placeholder="0"
        data-testid="example-delay"
      />
    </label>
  </div>

  <h5>{t("Responder quando")}</h5>
  {#if rules.length}
    <div class="rules">
      {#each rules as r, i (i)}
        <div class="rule">
          <select class="field" bind:value={r.kind} onchange={sync} aria-label={t("Onde")}>
            {#each KINDS as [k, label] (k)}<option value={k}>{t(label)}</option>{/each}
          </select>
          {#if r.kind !== "body"}
            <input class="field mono" bind:value={r.key} oninput={sync} placeholder={r.kind === "params" ? "id" : r.kind === "headers" ? t("X-Plano") : t("pagina")} list={r.kind === "params" ? "ex-path-names" : undefined} aria-label={t("Nome")} />
            <span class="eq">=</span>
          {/if}
          <input class="field mono" class:wide={r.kind === "body"} bind:value={r.value} oninput={sync} placeholder={r.kind === "body" ? t("texto") : t("valor ou *")} aria-label={t("Valor")} data-testid="example-rule-value-{i}" />
          <button class="icon" onclick={() => remove(i)} aria-label={t("Tirar regra")}><Icon name="x" size={13} /></button>
        </div>
      {/each}
    </div>
  {/if}
  <button class="btn ghost small" onclick={add} data-testid="example-rule-add"><Icon name="plus" size={13} />{t("Regra")}</button>
  <p class="hint">
    {rules.length ? t("Responde com este exemplo quando tudo bate (* = só precisa existir).") : t("Sem regras: é a resposta padrão.")}
    {t("O header")} <code>X-Raven-Example</code> {t("escolhe pelo nome.")}
  </p>
  <datalist id="ex-path-names">{#each pathNames as n (n)}<option value={n}></option>{/each}</datalist>

  <h5>{t("Corpo")}</h5>
  <div class="body">
    <CodeEditor bind:value={ex.body} language="json" testid="example-body" />
  </div>
  <p class="hint">Templates: {#each TEMPLATES as tp, i (tp)}<code>{tp}</code>{i < TEMPLATES.length - 1 ? " " : ""}{/each}</p>
</div>

<style>
  .ex-edit {
    padding: 4px 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .row {
    display: flex;
    gap: 8px;
  }

  .f {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 11.5px;
    color: var(--muted);
    width: 110px;
  }

  .f.grow {
    flex: 1;
    width: auto;
  }

  h5 {
    margin: 8px 0 2px;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  .rules {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .rule {
    display: grid;
    grid-template-columns: 130px minmax(0, 1fr) 14px minmax(0, 1fr) 26px;
    gap: 6px;
    align-items: center;
  }

  .rule .wide {
    grid-column: 2 / 5;
  }

  .eq {
    color: var(--muted);
    text-align: center;
  }

  .small {
    align-self: flex-start;
    font-size: 12px;
    padding: 3px 8px;
  }

  .hint {
    margin: 0;
    font-size: 11.5px;
    color: var(--faint);
    line-height: 1.7;
  }

  .hint code {
    font-family: var(--mono);
    font-size: 11px;
    padding: 0 3px;
    border-radius: 3px;
    background: var(--surface);
  }

  .body {
    display: flex;
    height: 180px;
  }
</style>
