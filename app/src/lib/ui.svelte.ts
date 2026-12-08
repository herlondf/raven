// Aparência: tema, densidade e zoom. Fica no localStorage do WebView (por máquina),
// e vale antes do primeiro desenho (app.html aplica o tema salvo).

export type ThemeChoice = "system" | "dark" | "light" | "contrast";
export type Density = "compact" | "comfortable";
/** Resposta ao lado (colunas) ou embaixo (linhas). */
export type Layout = "columns" | "rows";

const KEY = "raven.ui";
const ZOOMS = [0.8, 0.9, 1, 1.1, 1.25, 1.4];

type Saved = { theme: ThemeChoice; density: Density; zoom: number; layout: Layout; split: number };

function load(): Saved {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return {
      theme: ["system", "dark", "light", "contrast"].includes(s.theme) ? s.theme : "dark",
      density: s.density === "compact" ? "compact" : "comfortable",
      zoom: ZOOMS.includes(s.zoom) ? s.zoom : 1,
      layout: s.layout === "rows" ? "rows" : "columns",
      split: typeof s.split === "number" && s.split >= 0.2 && s.split <= 0.8 ? s.split : 0.5,
    };
  } catch {
    return { theme: "dark", density: "comfortable", zoom: 1, layout: "columns", split: 0.5 };
  }
}

class Ui {
  theme = $state<ThemeChoice>("dark");
  density = $state<Density>("comfortable");
  zoom = $state(1);
  layout = $state<Layout>("columns");
  /** Fração da área da requisição (o resto é da resposta). */
  split = $state(0.5);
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
          JSON.stringify({ theme: this.theme, density: this.density, zoom: this.zoom, layout: this.layout, split: this.split }),
        );
      });
    });
  }

  zoomIn() {
    this.zoom = ZOOMS[Math.min(ZOOMS.indexOf(this.zoom) + 1, ZOOMS.length - 1)];
  }

  zoomOut() {
    this.zoom = ZOOMS[Math.max(ZOOMS.indexOf(this.zoom) - 1, 0)];
  }

  zoomReset() {
    this.zoom = 1;
  }
}

export const ui = new Ui();
