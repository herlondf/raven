<script lang="ts">
  // Dois painéis com divisória arrastável. Duplo clique na divisória volta ao meio.
  import type { Snippet } from "svelte";
  import { t } from "$lib/i18n.svelte";

  let {
    vertical = false,
    ratio = $bindable(0.5),
    first,
    second,
  }: { vertical?: boolean; ratio?: number; first: Snippet; second: Snippet } = $props();

  let box = $state<HTMLDivElement | null>(null);
  let dragging = $state(false);

  function down(e: PointerEvent) {
    dragging = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function move(e: PointerEvent) {
    if (!dragging || !box) return;
    const r = box.getBoundingClientRect();
    const f = vertical ? (e.clientY - r.top) / r.height : (e.clientX - r.left) / r.width;
    ratio = Math.min(0.8, Math.max(0.2, f));
  }

  function key(e: KeyboardEvent) {
    const step = e.shiftKey ? 0.1 : 0.03;
    if (e.key === (vertical ? "ArrowUp" : "ArrowLeft")) ratio = Math.max(0.2, ratio - step);
    else if (e.key === (vertical ? "ArrowDown" : "ArrowRight")) ratio = Math.min(0.8, ratio + step);
    else return;
    e.preventDefault();
  }
</script>

<div
  class="split"
  class:vertical
  class:dragging
  bind:this={box}
  style:grid-template-columns={vertical ? undefined : `minmax(0, ${ratio}fr) 1px minmax(0, ${1 - ratio}fr)`}
  style:grid-template-rows={vertical ? `minmax(0, ${ratio}fr) 1px minmax(0, ${1 - ratio}fr)` : undefined}
>
  <div class="pane">{@render first()}</div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="divider"
    role="separator"
    aria-orientation={vertical ? "horizontal" : "vertical"}
    aria-valuenow={Math.round(ratio * 100)}
    aria-valuemin={20}
    aria-valuemax={80}
    tabindex="0"
    title={t("Arraste para redimensionar (duplo clique: meio a meio)")}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={() => (dragging = false)}
    ondblclick={() => (ratio = 0.5)}
    onkeydown={key}
    data-testid="split-divider"
  ></div>
  <div class="pane">{@render second()}</div>
</div>

<style>
  .split {
    flex: 1;
    display: grid;
    min-height: 0;
    border-top: 1px solid var(--border);
  }

  .pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .divider {
    position: relative;
    background: var(--border);
    z-index: 2;
  }

  .divider::before {
    content: "";
    position: absolute;
    inset: 0 -4px;
    cursor: col-resize;
  }

  .vertical .divider::before {
    inset: -4px 0;
    cursor: row-resize;
  }

  .divider:hover,
  .divider:focus-visible,
  .dragging .divider {
    background: var(--accent);
    outline: none;
  }

  .dragging {
    user-select: none;
    cursor: col-resize;
  }

  .dragging.vertical {
    cursor: row-resize;
  }
</style>
