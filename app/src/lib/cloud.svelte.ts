// Conta Google e sincronização: o estado vem do Rust (evento "cloud"); a aparência
// (tema, densidade, zoom, idioma) mora no localStorage da tela, então a tela manda
// as mudanças para o Rust e aplica o que chega de outro computador.

import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { assistant } from "./assistant.svelte";
import { i18n, type LangChoice } from "./i18n.svelte";
import type { CloudSection, CloudState } from "./types";
import { ui, type Density, type Layout, type ThemeChoice } from "./ui.svelte";

type Appearance = { theme: ThemeChoice; density: Density; zoom: number; layout: Layout; lang: LangChoice };

class Cloud {
  state = $state<CloudState | null>(null);
  /** Aparência acabou de chegar do Drive: não devolve na hora. */
  private applying = false;
  private timer: ReturnType<typeof setTimeout> | undefined;

  async init() {
    await listen<CloudState>("cloud", (e) => (this.state = e.payload));
    await listen<Appearance>("cloud-appearance", (e) => this.apply(e.payload));
    await listen("cloud-ai", () => assistant.loadSettings());
    try {
      this.state = await api.cloudState();
    } catch {
      this.state = null;
    }
    // Mudou a aparência aqui: manda para o Rust (que decide se sincroniza).
    $effect.root(() => {
      $effect(() => {
        const a: Appearance = { theme: ui.theme, density: ui.density, zoom: ui.zoom, layout: ui.layout, lang: i18n.choice };
        if (this.applying) return;
        clearTimeout(this.timer);
        this.timer = setTimeout(() => api.cloudPutAppearance(a).catch(() => {}), 500);
      });
    });
  }

  private apply(a: Appearance) {
    this.applying = true;
    if (a.theme) ui.theme = a.theme;
    if (a.density) ui.density = a.density;
    if (typeof a.zoom === "number") ui.zoom = a.zoom;
    if (a.layout) ui.layout = a.layout;
    if (a.lang && a.lang !== i18n.choice) i18n.set(a.lang);
    setTimeout(() => (this.applying = false), 0);
  }

  async options(secrets: boolean, off: CloudSection[]) {
    this.state = await api.cloudOptions(secrets, off);
  }
}

export const cloud = new Cloud();
