<script lang="ts">
  // Campo de texto que entende {{variáveis}}: pinta cada uma (verde-acento se
  // resolve, vermelho se falta), mostra valor e origem ao passar o mouse e
  // autocompleta depois de digitar "{{".
  import { store } from "$lib/store.svelte";
  import { fuzzy } from "$lib/match";
  import { DYNAMIC_VARS } from "$lib/dynamic";
  import { t } from "$lib/i18n.svelte";
  import Highlight from "./Highlight.svelte";
  import { tick } from "svelte";

  let {
    value = $bindable(""),
    placeholder = "",
    testid,
    ariaLabel,
    input = $bindable(null),
    sensitive = false,
    oninput,
    onkeydown,
    onpaste,
  }: {
    value?: string;
    placeholder?: string;
    testid?: string;
    ariaLabel?: string;
    input?: HTMLInputElement | null;
    sensitive?: boolean;
    oninput?: () => void;
    onkeydown?: (e: KeyboardEvent) => void;
    onpaste?: (e: ClipboardEvent) => void;
  } = $props();

  let mirror = $state<HTMLDivElement | null>(null);
  let scroll = $state(0);
  let hover = $state<{ key: string; x: number; y: number } | null>(null);
  let suggest = $state<{ start: number; query: string; x: number; y: number } | null>(null);
  let selected = $state(0);

  const known = $derived(new Map(store.vars.map((v) => [v.key, v])));

  const parts = $derived.by(() => {
    const out: { text: string; key?: string }[] = [];
    const re = /\{\{([^{}]*)\}\}/g;
    let last = 0;
    for (let m; (m = re.exec(value)); ) {
      if (m.index > last) out.push({ text: value.slice(last, m.index) });
      out.push({ text: m[0], key: m[1].trim() });
      last = m.index + m[0].length;
    }
    if (last < value.length) out.push({ text: value.slice(last) });
    return out;
  });

  function varState(key: string): "ok" | "dyn" | "missing" {
    if (known.has(key)) return "ok";
    if (key.startsWith("$") && DYNAMIC_VARS.some((d) => d.key === key)) return "dyn";
    return "missing";
  }

  const options = $derived.by(() => {
    if (!suggest) return [];
    const all = [
      ...store.vars.map((v) => ({ key: v.key, detail: v.source, secret: v.secret, value: v.value })),
      ...DYNAMIC_VARS.map((d) => ({ key: d.key, detail: t(d.label), secret: false, value: "" })),
    ];
    return all
      .map((o) => ({ o, m: fuzzy(o.key, suggest!.query) }))
      .filter((x) => x.m)
      .sort((a, b) => b.m!.score - a.m!.score)
      .slice(0, 12)
      .map((x) => x.o);
  });

  function syncScroll() {
    scroll = input?.scrollLeft ?? 0;
  }

  /** Abre/fecha o autocompletar conforme o texto antes do cursor. */
  function checkSuggest() {
    if (!input) return;
    const caret = input.selectionStart ?? value.length;
    const before = value.slice(0, caret);
    const open = before.lastIndexOf("{{");
    if (open < 0 || before.slice(open).includes("}}") || /\s/.test(before.slice(open + 2))) {
      suggest = null;
      return;
    }
    const r = input.getBoundingClientRect();
    const x = Math.min(r.left + 10 + textWidth(value.slice(0, open)) - (input.scrollLeft ?? 0), r.right - 280);
    suggest = { start: open + 2, query: before.slice(open + 2), x: Math.max(r.left, x), y: r.bottom + 4 };
    selected = 0;
  }

  let canvas: HTMLCanvasElement | undefined;
  function textWidth(s: string): number {
    if (!input) return 0;
    canvas ??= document.createElement("canvas");
    const ctx = canvas.getContext("2d")!;
    const cs = getComputedStyle(input);
    ctx.font = `${cs.fontSize} ${cs.fontFamily}`;
    return ctx.measureText(s).width;
  }

  async function accept(key: string) {
    if (!suggest || !input) return;
    const caret = input.selectionStart ?? value.length;
    const after = value.slice(caret);
    const close = after.startsWith("}}") ? "" : "}}";
    value = value.slice(0, suggest.start) + key + close + after;
    const pos = suggest.start + key.length + 2;
    suggest = null;
    oninput?.();
    await tick();
    input.setSelectionRange(pos, pos);
    input.focus();
  }

  function keydown(e: KeyboardEvent) {
    if (suggest && options.length) {
      if (e.key === "ArrowDown") selected = (selected + 1) % options.length;
      else if (e.key === "ArrowUp") selected = (selected - 1 + options.length) % options.length;
      else if (e.key === "Enter" || e.key === "Tab") accept(options[selected].key);
      else if (e.key === "Escape") suggest = null;
      else {
        onkeydown?.(e);
        return;
      }
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    onkeydown?.(e);
  }

  function mousemove(e: MouseEvent) {
    if (!mirror) return;
    for (const el of mirror.querySelectorAll<HTMLElement>("[data-var]")) {
      const r = el.getBoundingClientRect();
      if (e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom) {
        hover = { key: el.dataset.var!, x: r.left, y: r.bottom + 6 };
        return;
      }
    }
    hover = null;
  }

  const hovered = $derived(hover ? known.get(hover.key) : undefined);
  const hoveredDyn = $derived(hover ? DYNAMIC_VARS.find((d) => d.key === hover!.key) : undefined);
</script>

<div class="var-input field" class:focus={false}>
  <div class="mirror" aria-hidden="true" bind:this={mirror} style:transform="translateX({-scroll}px)">
    {#each parts as p, i (i)}{#if p.key !== undefined}<span class="v {varState(p.key)}" data-var={p.key}>{p.text}</span>{:else}{p.text}{/if}{/each}
  </div>
  <input
    bind:this={input}
    bind:value
    {placeholder}
    spellcheck="false"
    autocomplete="off"
    aria-label={ariaLabel}
    data-testid={testid}
    data-sensitive={sensitive || undefined}
    oninput={() => {
      oninput?.();
      checkSuggest();
      syncScroll();
    }}
    onkeydown={keydown}
    {onpaste}
    onkeyup={(e) => (e.key === "ArrowLeft" || e.key === "ArrowRight" || e.key === "Home" || e.key === "End") && checkSuggest()}
    onclick={checkSuggest}
    onscroll={syncScroll}
    onselect={syncScroll}
    onblur={() => setTimeout(() => (suggest = null), 120)}
    onmousemove={mousemove}
    onmouseleave={() => (hover = null)}
  />
</div>

{#if hover && !suggest}
  <div class="tip" style:left="{hover.x}px" style:top="{hover.y}px" role="tooltip">
    <div class="tip-key">{hover.key}</div>
    {#if hovered}
      <div class="tip-value mono" data-sensitive>{hovered.secret ? "••••••" : hovered.value || t("(vazio)")}</div>
      <div class="tip-src">{t("de {source}", { source: hovered.source })}{hovered.secret ? ` · ${t("secreta")}` : ""}</div>
    {:else if hoveredDyn}
      <div class="tip-src">{t("dinâmica: {label}", { label: t(hoveredDyn.label) })}</div>
    {:else}
      <div class="tip-missing">{t("Não definida no workspace, nas pastas nem no ambiente {env}. Vai como está.", { env: store.activeEnv ?? t("(nenhum ativo)") })}</div>
    {/if}
  </div>
{/if}

{#if suggest && options.length}
  <div class="suggest" style:left="{suggest.x}px" style:top="{suggest.y}px" role="listbox" data-testid="var-suggest">
    {#each options as o, i (o.key)}
      <button
        role="option"
        aria-selected={i === selected}
        class:sel={i === selected}
        onmousedown={(e) => {
          e.preventDefault();
          accept(o.key);
        }}
        data-testid="var-option-{o.key}"
      >
        <span class="o-key mono"><Highlight text={o.key} query={suggest.query} /></span>
        <span class="o-detail">{o.detail}</span>
        {#if o.value || o.secret}<span class="o-value mono" data-sensitive>{o.secret ? "••••" : o.value}</span>{/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .var-input {
    position: relative;
    display: flex;
    align-items: center;
    padding: 0;
    overflow: hidden;
    font-family: var(--mono);
    font-size: 12.5px;
  }

  .var-input:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .mirror,
  input {
    font: inherit;
    letter-spacing: 0;
    padding: 0 10px;
    white-space: pre;
  }

  .mirror {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    pointer-events: none;
    color: var(--text);
  }

  input {
    position: relative;
    width: 100%;
    height: 100%;
    border: 0;
    outline: none;
    background: transparent;
    color: transparent;
    caret-color: var(--text);
  }

  input::placeholder {
    color: var(--faint);
  }

  input::selection {
    color: transparent;
  }

  .v {
    border-radius: 3px;
  }

  .v.ok {
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 14%, transparent);
  }

  .v.dyn {
    color: var(--patch);
    background: color-mix(in srgb, var(--patch) 15%, transparent);
  }

  .v.missing {
    color: var(--danger);
    text-decoration: underline wavy color-mix(in srgb, var(--danger) 70%, transparent);
    text-underline-offset: 3px;
  }

  .tip,
  .suggest {
    position: fixed;
    z-index: 80;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-large);
    box-shadow: var(--shadow);
  }

  .tip {
    max-width: 380px;
    padding: 8px 10px;
    font-size: 12.5px;
    pointer-events: none;
  }

  .tip-key {
    font-family: var(--mono);
    font-weight: 600;
    color: var(--text);
  }

  .tip-value {
    margin-top: 4px;
    word-break: break-all;
  }

  .tip-src {
    margin-top: 4px;
    color: var(--faint);
    font-size: 11.5px;
  }

  .tip-missing {
    margin-top: 4px;
    color: var(--danger);
  }

  .suggest {
    width: 360px;
    max-height: 300px;
    overflow: auto;
    padding: 4px;
  }

  .suggest button {
    width: 100%;
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 5px 8px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: left;
    font-size: 12.5px;
  }

  .suggest button.sel {
    background: var(--accent-soft);
  }

  .o-key {
    font-size: 12.5px;
  }

  .o-detail {
    color: var(--faint);
    font-size: 11px;
    white-space: nowrap;
  }

  .o-value {
    margin-left: auto;
    max-width: 120px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
    font-size: 11.5px;
  }
</style>
