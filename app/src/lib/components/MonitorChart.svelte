<script lang="ts">
  // Duração de cada rodada (barra), com p95 tracejado. Falha = barra vermelha e ✕.
  import Icon from "./Icon.svelte";
  import { formatDateTime, formatTime } from "$lib/format";
  import { t } from "$lib/i18n.svelte";
  import type { MonitorResult } from "$lib/types";

  let { results, p95 }: { results: MonitorResult[]; p95: number } = $props();

  const H = 150;
  const PAD = { top: 14, right: 8, bottom: 18, left: 44 };
  let width = $state(600);
  let hover = $state<number | null>(null);

  // Mais antiga à esquerda.
  const runs = $derived([...results].reverse());
  const max = $derived(niceMax(Math.max(1, p95, ...runs.map((r) => r.duration_ms))));
  const plotW = $derived(Math.max(10, width - PAD.left - PAD.right));
  const plotH = H - PAD.top - PAD.bottom;
  const band = $derived(plotW / Math.max(runs.length, 1));
  const barW = $derived(Math.max(2, Math.min(14, band - 2)));
  const y = (ms: number) => PAD.top + plotH - (ms / max) * plotH;
  const ticks = $derived([0, max / 2, max]);

  function niceMax(v: number) {
    const p = 10 ** Math.floor(Math.log10(v));
    for (const m of [1, 2, 2.5, 5, 10]) if (m * p >= v) return m * p;
    return 10 * p;
  }

  /** Barra com topo arredondado (4px) e base reta no eixo. */
  function bar(x: number, top: number, w: number) {
    const base = PAD.top + plotH;
    const h = Math.max(1, base - top);
    const r = Math.min(4, w / 2, h);
    return `M${x},${base}V${top + r}Q${x},${top} ${x + r},${top}H${x + w - r}Q${x + w},${top} ${x + w},${top + r}V${base}Z`;
  }

  function move(e: PointerEvent) {
    const rect = (e.currentTarget as SVGElement).getBoundingClientRect();
    const i = Math.floor((e.clientX - rect.left - PAD.left) / band);
    hover = i >= 0 && i < runs.length ? i : null;
  }

  const tip = $derived(hover === null ? null : runs[hover]);
</script>

{#snippet cross(cx: number, cy: number)}
  <path class="fail-mark" d="M{cx - 3},{cy - 3}L{cx + 3},{cy + 3}M{cx + 3},{cy - 3}L{cx - 3},{cy + 3}" />
{/snippet}

<div class="chart" bind:clientWidth={width}>
  <svg {width} height={H} role="img" aria-label={t("Duração das rodadas")} onpointermove={move} onpointerleave={() => (hover = null)}>
    {#each ticks as tk, i (i)}
      <line class="grid" x1={PAD.left} x2={width - PAD.right} y1={y(tk)} y2={y(tk)} />
      <text class="axis" x={PAD.left - 6} y={y(tk) + 3.5} text-anchor="end">{formatTime(Math.round(tk))}</text>
    {/each}
    {#if p95 > 0}
      <line class="p95" x1={PAD.left} x2={width - PAD.right} y1={y(p95)} y2={y(p95)} />
      <text class="axis" x={width - PAD.right} y={y(p95) - 4} text-anchor="end">p95 {formatTime(p95)}</text>
    {/if}
    {#each runs as r, i (i)}
      {@const x = PAD.left + i * band + (band - barW) / 2}
      {#if hover === i}<rect class="hl" x={PAD.left + i * band} y={PAD.top} width={band} height={plotH} />{/if}
      {#if r.error}
        {@render cross(x + barW / 2, PAD.top + plotH - 6)}
      {:else}
        <path d={bar(x, y(r.duration_ms), barW)} class:fail={!r.passed} class="b" />
        {#if !r.passed}{@render cross(x + barW / 2, y(r.duration_ms) - 7)}{/if}
      {/if}
    {/each}
    {#if runs.length}
      <text class="axis" x={PAD.left} y={H - 4}>{formatDateTime(runs[0].ts)}</text>
      <text class="axis" x={width - PAD.right} y={H - 4} text-anchor="end">{formatDateTime(runs[runs.length - 1].ts)}</text>
    {/if}
  </svg>
  {#if tip && hover !== null}
    <div class="tip" style:left="{Math.min(width - 230, Math.max(0, PAD.left + hover * band - 100))}px">
      <div class="st" class:fail={!tip.passed}><Icon name={tip.passed ? "check" : "x"} size={13} /><strong>{tip.passed ? t("passou") : t("falhou")}</strong><span class="muted">· {formatDateTime(tip.ts)}</span></div>
      <div class="muted">{tip.error ? t("não rodou") : t("{time} · {requests} req · {failed} com falha", { time: formatTime(tip.duration_ms), requests: tip.requests, failed: tip.failed_requests })}</div>
      {#if tip.summary}<div class="mono sum">{tip.summary}</div>{/if}
    </div>
  {/if}
</div>

<style>
  .chart {
    position: relative;
    margin-top: 10px;
  }

  svg {
    display: block;
    overflow: visible;
  }

  .grid {
    stroke: var(--border);
    stroke-width: 1;
  }

  .p95 {
    stroke: var(--muted);
    stroke-width: 1;
    stroke-dasharray: 4 4;
    opacity: 0.7;
  }

  .axis {
    fill: var(--muted);
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
  }

  .b {
    fill: color-mix(in srgb, var(--ok) 75%, transparent);
  }

  .b.fail {
    fill: var(--danger);
  }

  .fail-mark {
    stroke: var(--danger);
    stroke-width: 2;
    stroke-linecap: round;
  }

  .st {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .st :global(svg) {
    color: var(--ok);
  }

  .st.fail :global(svg) {
    color: var(--danger);
  }

  .hl {
    fill: var(--text, #fff);
    opacity: 0.06;
  }

  .tip {
    position: absolute;
    top: -6px;
    width: 230px;
    pointer-events: none;
    padding: 7px 9px;
    font-size: 12px;
    line-height: 1.5;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    box-shadow: var(--shadow);
    z-index: 2;
  }

  .sum {
    font-size: 11px;
    color: var(--danger);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
