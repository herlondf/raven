<script lang="ts">
  // Estado vazio das telas: ícone, título, explicação e (opcional) uma ação.
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  let {
    icon,
    title,
    children,
    action,
    compact = false,
    testid,
  }: { icon: string; title: string; children?: Snippet; action?: Snippet; compact?: boolean; testid?: string } = $props();
</script>

<div class="empty-state" class:compact data-testid={testid}>
  <span class="ic"><Icon name={icon} size={compact ? 20 : 26} /></span>
  <div class="txt">
    <strong>{title}</strong>
    {#if children}<p>{@render children()}</p>{/if}
  </div>
  {#if action}<div class="act">{@render action()}</div>{/if}
</div>

<style>
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
    padding: 36px 24px;
    margin: 4px 0;
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-large);
    color: var(--muted);
  }

  .empty-state.compact {
    flex-direction: row;
    text-align: left;
    padding: 14px 16px;
    gap: 12px;
  }

  .ic {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 12px;
    background: var(--surface-2);
    color: var(--faint);
  }

  .compact .ic {
    width: 36px;
    height: 36px;
    flex: none;
  }

  .txt {
    max-width: 520px;
  }

  strong {
    color: var(--text);
    font-weight: 600;
  }

  p {
    margin: 4px 0 0;
    font-size: 12.5px;
    line-height: 1.55;
  }

  .compact .act {
    margin-left: auto;
  }

  p :global(code) {
    font-family: var(--mono);
    font-size: 12px;
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--surface-2);
  }
</style>
