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

type Saved = { theme: ThemeChoice; density: Density; zoom: number; layout: Layout; split: number; side: number };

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
    };
  } catch {
    return { theme: "dark", density: "comfortable", zoom: 1, layout: "columns", split: 0.5, side: SIDE_DEFAULT };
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
        localStorage.setItem(
          KEY,
          JSON.stringify({ theme: this.theme, density: this.density, zoom: this.zoom, layout: this.layout, split: this.split, side: this.side }),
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

export const ui = new Ui();
