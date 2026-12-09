// Dica temática (`use:tip`): substitui o `title` nativo nos botões de ícone.
// Aparece depois de 500 ms, no fundo de janela, com o atalho ao lado.
//
//   <button use:tip={{ text: t("Fechar aba"), shortcut: "Ctrl+W" }}>…</button>
//   <button use:tip={t("Nova requisição")}>…</button>
//
// O texto já vem traduzido por quem chama. Mantenha o aria-label no botão:
// a dica é só visual.

export type TipOptions = string | { text: string; shortcut?: string } | null | undefined;

const DELAY = 500;
const GAP = 6;
let styled = false;
let el: HTMLDivElement | null = null;
// Quem está mostrando a dica agora (há um só elemento para todas).
let owner: HTMLElement | null = null;

function ensure(): HTMLDivElement {
  if (!styled) {
    styled = true;
    const s = document.createElement("style");
    s.textContent = `
.raven-tip {
  position: fixed;
  z-index: 90;
  max-width: 320px;
  padding: 4px 8px;
  background: var(--window);
  color: var(--text);
  border: 1px solid var(--border-strong);
  border-radius: 8px;
  box-shadow: var(--shadow-popup);
  font: 12.5px/1.4 var(--font);
  pointer-events: none;
  white-space: normal;
  overflow-wrap: anywhere;
  animation: raven-tip-in 0.08s ease-out;
}
.raven-tip .sc { margin-left: 6px; color: var(--muted); white-space: nowrap; }
@keyframes raven-tip-in { from { opacity: 0; } }`;
    document.head.appendChild(s);
  }
  if (!el) {
    el = document.createElement("div");
    el.className = "raven-tip";
    el.setAttribute("role", "tooltip");
  }
  return el;
}

function normalize(o: TipOptions): { text: string; shortcut?: string } | null {
  if (!o) return null;
  return typeof o === "string" ? { text: o } : o.text ? o : null;
}

export function tip(node: HTMLElement, options: TipOptions) {
  let opts = normalize(options);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let shown = false;

  function show() {
    if (!opts || !node.isConnected) return;
    const t = ensure();
    t.textContent = opts.text;
    if (opts.shortcut) {
      const sc = document.createElement("span");
      sc.className = "sc";
      sc.textContent = `(${opts.shortcut})`;
      t.appendChild(sc);
    }
    t.style.left = "0px";
    t.style.top = "0px";
    document.body.appendChild(t);
    const r = node.getBoundingClientRect();
    const w = t.offsetWidth;
    const h = t.offsetHeight;
    const left = Math.max(8, Math.min(r.left + r.width / 2 - w / 2, window.innerWidth - w - 8));
    const below = r.bottom + GAP + h <= window.innerHeight - 8;
    t.style.left = `${Math.round(left)}px`;
    t.style.top = `${Math.round(below ? r.bottom + GAP : r.top - GAP - h)}px`;
    shown = true;
    owner = node;
  }

  function hide() {
    clearTimeout(timer);
    timer = undefined;
    if (shown && owner === node) {
      el?.remove();
      owner = null;
    }
    shown = false;
  }

  function arm() {
    clearTimeout(timer);
    if (opts) timer = setTimeout(show, DELAY);
  }

  function onFocus() {
    // Só pelo teclado: um clique também foca e não deve abrir a dica.
    if (node.matches(":focus-visible")) arm();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") hide();
  }

  node.addEventListener("mouseenter", arm);
  node.addEventListener("mouseleave", hide);
  node.addEventListener("pointerdown", hide);
  node.addEventListener("focus", onFocus);
  node.addEventListener("blur", hide);
  node.addEventListener("keydown", onKey);

  return {
    update(o: TipOptions) {
      opts = normalize(o);
      if (shown) {
        if (opts) show();
        else hide();
      }
    },
    destroy() {
      hide();
      node.removeEventListener("mouseenter", arm);
      node.removeEventListener("mouseleave", hide);
      node.removeEventListener("pointerdown", hide);
      node.removeEventListener("focus", onFocus);
      node.removeEventListener("blur", hide);
      node.removeEventListener("keydown", onKey);
    },
  };
}
