<script lang="ts">
  // Texto com as letras encontradas pela busca em destaque.
  import { fuzzy } from "$lib/match";

  let { text, query = "" }: { text: string; query?: string } = $props();

  const parts = $derived.by(() => {
    const m = query.trim() ? fuzzy(text, query) : null;
    if (!m || !m.hits.length) return [{ s: text, hit: false }];
    const set = new Set(m.hits);
    const out: { s: string; hit: boolean }[] = [];
    for (let i = 0; i < text.length; i++) {
      const hit = set.has(i);
      const last = out.at(-1);
      if (last && last.hit === hit) last.s += text[i];
      else out.push({ s: text[i], hit });
    }
    return out;
  });
</script>

{#each parts as p, i (i)}{#if p.hit}<mark>{p.s}</mark>{:else}{p.s}{/if}{/each}

<style>
  mark {
    background: none;
    color: var(--accent-fg);
    font-weight: 600;
  }
</style>
