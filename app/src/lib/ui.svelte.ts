// Aparência: tema, densidade, zoom e largura da lateral. Fica no localStorage do WebView
// (por máquina), e vale antes do primeiro desenho (app.html aplica o tema salvo).

export type ThemeChoice = "system" | "dark" | "light" | "contrast";
export type Density = "compact" | "comfortable";
/** Resposta ao lado (colunas) ou embaixo (linhas). */
export type Layout = "columns" | "rows";

const KEY = "raven.ui";
/** Zoom: de 70% a 160%, de 5 em 5 (o controle deslizante dos Ajustes). */
export const ZOOM_MIN = 0.7;
export const ZOOM_MAX = 1.6;
/** Paradas de Ctrl+= e Ctrl+-. */
export const ZOOMS = [0.7, 0.8, 0.9, 1, 1.1, 1.25, 1.4, 1.6];
/** Lateral: largura padrão e limites ao arrastar. */
export const SIDE_DEFAULT = 230;
export const SIDE_MIN = 180;
export const SIDE_MAX = 480;

/** Cor de destaque: o carmim do Raven ou a do sistema operacional. */
export type AccentChoice = "raven" | "system";

type Saved = {
  theme: ThemeChoice;
  density: Density;
  zoom: number;
  layout: Layout;
  split: number;
  side: number;
  accent: AccentChoice;
  menuBar: boolean;
};

/** Arredonda para 5% e prende entre 70% e 160%. */
function clampZoom(z: number): number {
  return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.round(z * 20) / 20));
}

function clampSide(w: number): number {
  return Math.round(Math.min(SIDE_MAX, Math.max(SIDE_MIN, w)));
}

function load(): Saved {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return {
      theme: ["system", "dark", "light", "contrast"].includes(s.theme) ? s.theme : "dark",
      density: s.density === "compact" ? "compact" : "comfortable",
      zoom: typeof s.zoom === "number" && isFinite(s.zoom) ? clampZoom(s.zoom) : 1,
      layout: s.layout === "rows" ? "rows" : "columns",
      split: typeof s.split === "number" && s.split >= 0.2 && s.split <= 0.8 ? s.split : 0.5,
      side: typeof s.side === "number" && isFinite(s.side) ? clampSide(s.side) : SIDE_DEFAULT,
      accent: s.accent === "system" ? "system" : "raven",
      menuBar: s.menuBar !== false,
    };
  } catch {
    return { theme: "dark", density: "comfortable", zoom: 1, layout: "columns", split: 0.5, side: SIDE_DEFAULT, accent: "raven", menuBar: true };
  }
}

class Ui {
  theme = $state<ThemeChoice>("dark");
  density = $state<Density>("comfortable");
  zoom = $state(1);
  layout = $state<Layout>("columns");
  /** Fração da área da requisição (o resto é da resposta). */
  split = $state(0.5);
  /** Largura da lateral, em px. */
  side = $state(SIDE_DEFAULT);
  systemDark = $state(true);
  accent = $state<AccentChoice>("raven");
  /** Cor do sistema já lida (#rrggbb), ou null se o sistema não informa. */
  systemAccent = $state<string | null>(null);
  /** Barra de menus nativa (Arquivo, Exibir…). */
  menuBar = $state(true);

  /** Tema efetivo (resolve "system"). */
  resolved = $derived<"dark" | "light" | "contrast">(
    this.theme === "system" ? (this.systemDark ? "dark" : "light") : this.theme,
  );

  init() {
    const s = load();
    this.theme = s.theme;
    this.density = s.density;
    this.zoom = s.zoom;
    this.layout = s.layout;
    this.split = s.split;
    this.side = s.side;
    this.accent = s.accent;
    this.menuBar = s.menuBar;
    const mq = matchMedia("(prefers-color-scheme: dark)");
    this.systemDark = mq.matches;
    mq.addEventListener("change", (e) => (this.systemDark = e.matches));
    $effect.root(() => {
      $effect(() => {
        const root = document.documentElement;
        root.dataset.theme = this.resolved;
        root.dataset.density = this.density;
        root.style.zoom = String(this.zoom);
        root.style.setProperty("--zoom", String(this.zoom));
        applyAccent(root, this.accent === "system" ? this.systemAccent : null, this.resolved);
        localStorage.setItem(
          KEY,
          JSON.stringify({
            theme: this.theme,
            density: this.density,
            zoom: this.zoom,
            layout: this.layout,
            split: this.split,
            side: this.side,
            accent: this.accent,
            menuBar: this.menuBar,
          }),
        );
      });
    });
  }

  /** Zoom em porcentagem (70–160). */
  setZoom(percent: number) {
    this.zoom = clampZoom(percent / 100);
  }

  zoomIn() {
    this.zoom = ZOOMS.find((z) => z > this.zoom + 0.001) ?? ZOOM_MAX;
  }

  zoomOut() {
    this.zoom = [...ZOOMS].reverse().find((z) => z < this.zoom - 0.001) ?? ZOOM_MIN;
  }

  zoomReset() {
    this.zoom = 1;
  }

  setSide(w: number) {
    this.side = clampSide(w);
  }
}

// ----- cor de destaque do sistema -----
// Mesmas derivações do Spider (theme.rs): a seleção, o texto selecionado e os links saem
// da cor de destaque misturada com preto, branco ou o painel.

type RGB = [number, number, number];

function parse(hex: string): RGB | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function mix(a: RGB, b: RGB, t: number): RGB {
  return [0, 1, 2].map((i) => Math.round(a[i] + (b[i] - a[i]) * t)) as RGB;
}

const css = (c: RGB) => `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
const BLACK: RGB = [0, 0, 0];
const WHITE: RGB = [255, 255, 255];
const PANEL: Record<"dark" | "light" | "contrast", RGB> = {
  dark: [0x1e, 0x1f, 0x23],
  light: [0xf7, 0xf7, 0xf8],
  contrast: [0, 0, 0],
};
const ACCENT_VARS = [
  "--accent",
  "--accent-hover",
  "--accent-active",
  "--accent-fg",
  "--accent-soft",
  "--selection-bg",
  "--selection-fg",
  "--selection",
];

/** Põe (ou tira) as variáveis da cor do sistema no <html>. */
function applyAccent(root: HTMLElement, hex: string | null, theme: "dark" | "light" | "contrast") {
  const base = hex ? parse(hex) : null;
  if (!base) {
    for (const v of ACCENT_VARS) root.style.removeProperty(v);
    return;
  }
  const a = theme === "light" ? mix(base, BLACK, 0.1) : theme === "contrast" ? mix(base, WHITE, 0.15) : base;
  const vars: Record<string, string> = {
    "--accent": css(a),
    "--accent-hover": css(mix(a, WHITE, 0.12)),
    "--accent-active": css(mix(a, BLACK, 0.12)),
    "--accent-soft": `rgba(${a.join(", ")}, ${theme === "light" ? 0.1 : 0.16})`,
    "--selection": `rgba(${a.join(", ")}, ${theme === "contrast" ? 0.45 : 0.3})`,
  };
  if (theme === "light") {
    vars["--accent-fg"] = css(mix(a, BLACK, 0.15));
    vars["--selection-bg"] = css(mix(a, WHITE, 0.8));
    vars["--selection-fg"] = css(mix(a, BLACK, 0.55));
  } else if (theme === "contrast") {
    vars["--accent-fg"] = css(mix(a, WHITE, 0.4));
    vars["--selection-bg"] = css(mix(a, BLACK, 0.45));
    vars["--selection-fg"] = "#ffffff";
  } else {
    vars["--accent-fg"] = css(mix(a, WHITE, 0.3));
    vars["--selection-bg"] = css(mix(mix(a, BLACK, 0.5), PANEL.dark, 0.25));
    vars["--selection-fg"] = css(mix(a, WHITE, 0.82));
  }
  for (const [k, v] of Object.entries(vars)) root.style.setProperty(k, v);
}

export const ui = new Ui();
