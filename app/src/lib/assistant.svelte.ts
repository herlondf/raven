// Assistente de IA do painel lateral: a conversa, os cartões de ação e o que chega
// do Rust pelo evento "assistant". A conversa fica só na memória (fecha o app, some).

import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { t } from "./i18n.svelte";
import { ui } from "./ui.svelte";
import type { AiSettings, AssistantAttach, AssistantEvent, Suggestion } from "./types";

export type CardState = "waiting" | "running" | "done" | "failed" | "declined";

export type Item =
  | { kind: "user"; text: string; attach: string[] }
  | { kind: "assistant"; text: string }
  | { kind: "tool"; id: string; label: string; status: "running" | "ok" | "error"; output?: string }
  | {
      kind: "card";
      id: string;
      name: string;
      label: string;
      reason: string;
      args: unknown;
      danger: boolean;
      state: CardState;
      output?: string;
      undo?: boolean;
    }
  | { kind: "notice"; text: string }
  | { kind: "error"; text: string };

const KEY = "raven.assistant";
const DISMISSED = "raven.suggestions.off";
const MIN_WIDTH = 280;

class Assistant {
  open = $state(false);
  /** Largura escolhida arrastando a divisória; null = automática. */
  private custom = $state<number | null>(null);
  /** Largura da janela em px de layout (o zoom do app divide). */
  private vw = $state(typeof window !== "undefined" ? window.innerWidth : 1200);
  items = $state<Item[]>([]);
  busy = $state(false);
  settings = $state<AiSettings | null>(null);
  /** Anexar a requisição aberta (e a resposta dela) à próxima mensagem. */
  attachRequest = $state(true);
  /** Pede o foco na caixa de texto (o painel observa). */
  focusTick = $state(0);
  /** Sugestões calculadas sem IA (requisições sem teste, variável faltando…). */
  suggestions = $state<Suggestion[]>([]);
  /** Escondidas só nesta sessão ("Agora não"). */
  private later = $state<string[]>([]);
  /** "Não perguntar de novo", por workspace: "raiz\nchave". */
  private off = $state<string[]>(loadOff());
  private timer: ReturnType<typeof setTimeout> | undefined;

  /** Sugestões que ainda valem para este workspace. */
  visibleSuggestions = $derived(
    this.suggestions.filter((s) => !this.later.includes(s.key) && !this.off.includes(`${this.root}\n${s.key}`)),
  );
  root = $state("");

  /** Cartões esperando o OK do usuário. */
  waiting = $derived(this.items.filter((i) => i.kind === "card" && i.state === "waiting").length);
  ready = $derived(!!this.settings?.enabled);
  /** Última ação do assistente que dá para desfazer. */
  lastUndo = $derived(
    this.items.findLast((i) => i.kind === "card" && i.state === "done" && i.undo) as Extract<Item, { kind: "card" }> | undefined,
  );

  constructor() {
    try {
      const s = JSON.parse(localStorage.getItem(KEY) ?? "{}");
      this.open = !!s.open;
      // 380 era a largura fixa antiga, gravada sempre: vale como "automática".
      if (typeof s.width === "number" && s.width !== 380) this.custom = Math.max(MIN_WIDTH, s.width);
    } catch {
      /* primeira vez */
    }
    if (typeof window !== "undefined") window.addEventListener("resize", () => (this.vw = window.innerWidth));
  }

  /**
   * Largura do painel em px. Sem escolha do usuário, segue o Spider: 30% da
   * janela, entre 280 e 360. Arrastando, vale o que o usuário puxou (mínimo 280).
   */
  get width(): number {
    if (this.custom !== null) return this.custom;
    return Math.round(Math.min(360, Math.max(MIN_WIDTH, (this.vw / (ui.zoom || 1)) * 0.3)));
  }

  set width(v: number) {
    this.custom = Math.max(MIN_WIDTH, Math.round(v));
  }

  persist() {
    localStorage.setItem(KEY, JSON.stringify(this.custom === null ? { open: this.open } : { open: this.open, width: this.custom }));
  }

  async init() {
    await listen<AssistantEvent>("assistant", (e) => this.onEvent(e.payload));
    await this.loadSettings();
  }

  async loadSettings() {
    try {
      this.settings = await api.aiSettings();
    } catch {
      this.settings = null;
    }
  }

  /** Recalcula as sugestões (com uma pequena espera para juntar mudanças). */
  refreshSuggestions(root: string | null) {
    clearTimeout(this.timer);
    if (!root) {
      this.suggestions = [];
      return;
    }
    this.root = root;
    this.timer = setTimeout(async () => {
      try {
        this.suggestions = await api.suggestions();
      } catch {
        this.suggestions = [];
      }
    }, 600);
  }

  dismiss(key: string, forever: boolean) {
    if (forever) {
      this.off.push(`${this.root}\n${key}`);
      localStorage.setItem(DISMISSED, JSON.stringify(this.off));
    } else this.later.push(key);
  }

  toggle(force?: boolean) {
    this.open = force ?? !this.open;
    if (this.open) this.focusTick++;
    this.persist();
  }

  async send(text: string, attach: AssistantAttach, labels: string[]) {
    const msg = text.trim();
    if (!msg || this.busy) return;
    // Mensagem nova recusa os cartões que ainda esperam (como no Spider).
    for (const i of this.items) if (i.kind === "card" && i.state === "waiting") i.state = "declined";
    this.items.push({ kind: "user", text: msg, attach: labels });
    this.busy = true;
    try {
      await api.assistantSend(msg, attach);
    } catch (e) {
      this.items.push({ kind: "error", text: String(e) });
      this.busy = false;
    }
  }

  async decide(id: string, approve: boolean) {
    const card = this.card(id);
    if (!card || card.state !== "waiting") return;
    card.state = approve ? "running" : "declined";
    this.busy = true;
    try {
      await api.assistantDecide(id, approve);
    } catch (e) {
      card.state = "failed";
      card.output = String(e);
      this.busy = false;
    }
  }

  async undo(id: string) {
    const card = this.card(id);
    try {
      await api.assistantUndo(id);
      if (card) card.undo = false;
      this.items.push({ kind: "notice", text: t("Desfeito: os arquivos voltaram a como estavam antes de \"{acao}\".", { acao: card ? toolLabel(card.label) : "" }) });
    } catch (e) {
      this.items.push({ kind: "error", text: String(e) });
    }
  }

  async cancel() {
    await api.assistantCancel().catch(() => {});
  }

  async reset() {
    await api.assistantReset().catch(() => {});
    this.items = [];
    this.busy = false;
    this.focusTick++;
  }

  private card(id: string) {
    return this.items.find((i) => i.kind === "card" && i.id === id) as Extract<Item, { kind: "card" }> | undefined;
  }

  private onEvent(e: AssistantEvent) {
    switch (e.type) {
      case "text": {
        const last = this.items.at(-1);
        if (last?.kind === "assistant") last.text += e.delta;
        else this.items.push({ kind: "assistant", text: e.delta });
        break;
      }
      case "tool": {
        const found = this.items.find((i) => i.kind === "tool" && i.id === e.id) as Extract<Item, { kind: "tool" }> | undefined;
        if (found) {
          found.status = e.status;
          found.output = e.output;
        } else this.items.push({ kind: "tool", id: e.id, label: e.label, status: e.status, output: e.output });
        break;
      }
      case "card":
        this.items.push({ kind: "card", id: e.id, name: e.name, label: e.label, reason: e.reason, args: e.args, danger: e.danger, state: "waiting" });
        this.busy = false;
        break;
      case "card_state": {
        const card = this.card(e.id);
        if (card) {
          card.state = e.state === "running" ? "running" : e.state;
          card.output = e.output;
          card.undo = e.undo;
        }
        break;
      }
      case "notice":
        this.items.push({ kind: "notice", text: e.text });
        break;
      case "error":
        this.items.push({ kind: "error", text: e.message });
        this.busy = false;
        break;
      case "done":
        this.busy = false;
        break;
    }
  }
}

function loadOff(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(DISMISSED) ?? "[]");
    return Array.isArray(v) ? v : [];
  } catch {
    return [];
  }
}

export const assistant = new Assistant();

/**
 * Rótulo de ferramenta no idioma da tela. O núcleo manda "Título · alvo" com o
 * título em português (tools.rs); só o título é traduzido, o alvo fica como veio.
 */
export function toolLabel(label: string): string {
  const i = label.indexOf(" · ");
  return i < 0 ? t(label) : t(label.slice(0, i)) + label.slice(i);
}
