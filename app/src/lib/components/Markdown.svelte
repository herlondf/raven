<script lang="ts">
  // Markdown renderizado pelo núcleo (HTML seguro: sem HTML cru nem javascript:).
  // Enquanto o texto chega aos poucos, renderiza no máximo a cada 80 ms.
  import { api } from "$lib/api";
  import { store } from "$lib/store.svelte";
  import { t } from "$lib/i18n.svelte";

  let { text }: { text: string } = $props();
  let html = $state("");
  let timer: ReturnType<typeof setTimeout> | undefined;
  let last = 0;

  $effect(() => {
    const v = text;
    clearTimeout(timer);
    const wait = Math.max(0, 80 - (Date.now() - last));
    timer = setTimeout(() => {
      last = Date.now();
      api.renderMarkdown(v).then((h) => (html = h));
    }, wait);
  });

  /** Link não navega dentro do app: copia o endereço. */
  function onClick(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest("a");
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute("href") ?? "";
    if (href && href !== "#") navigator.clipboard.writeText(href).then(() => store.toast("info", t("Link copiado: {href}", { href })));
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<article class="prose compact" onclick={onClick}>{@html html || ""}</article>
