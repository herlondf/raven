<script lang="ts">
  // Indicador de carregamento: um arco na cor de destaque, como o spinner do Spider.
  // Tamanhos: 16 (botões da barra) e 12 (abas e barra de status). Sempre seguido
  // de um verbo discreto ("Enviando…") por quem usa.
  let { size = 16, label }: { size?: 12 | 16; label?: string } = $props();
</script>

<svg
  class="spinner"
  width={size}
  height={size}
  viewBox="0 0 16 16"
  role={label ? "img" : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : "true"}
>
  <circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width={size === 12 ? 2.67 : 2} stroke-linecap="round" stroke-dasharray="26.4 37.7" />
</svg>

<style>
  .spinner {
    flex: none;
    color: var(--accent-fg);
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 2.4s;
    }
  }
</style>
