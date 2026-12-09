// Atalhos de teclado: a tabela que a tela principal usa para decidir o que cada tecla faz.
//
// Uma combinação é texto como "Mod+Shift+P": "Mod" é Ctrl (ou Cmd no macOS), a tecla vem
// por último, em maiúscula ("K", "Enter", "Tab", ",", "Plus"). O usuário pode trocar as
// teclas de qualquer ação em Ajustes › Atalhos; a troca fica no localStorage desta máquina.

export interface KeyAction {
  id: string;
  /** Texto em português; traduzido na hora de mostrar com t(). */
  label: string;
  default: string[];
  /** Vale mesmo com a paleta ou um menu aberto. */
  global?: boolean;
  /** Só com um workspace aberto. */
  workspace?: boolean;
}

export const KEYMAP: KeyAction[] = [
  { id: "palette", label: "Paleta de comandos", default: ["Mod+K", "Mod+Shift+P"], global: true },
  { id: "quick-open", label: "Abrir requisição…", default: ["Mod+P"], global: true },
  { id: "assistant", label: "Abrir ou fechar o assistente", default: ["Mod+Shift+I"], global: true },
  { id: "settings", label: "Ajustes", default: ["Mod+,", "Mod+8"] },
  { id: "quit", label: "Sair do Raven", default: ["Mod+Q"], global: true },
  { id: "send", label: "Enviar", default: ["Mod+Enter"] },
  { id: "save", label: "Salvar", default: ["Mod+S"] },
  { id: "new-tab", label: "Nova requisição avulsa", default: ["Mod+T", "Mod+N"] },
  { id: "close-tab", label: "Fechar aba", default: ["Mod+W"] },
  { id: "reopen-tab", label: "Reabrir aba fechada", default: ["Mod+Shift+T"] },
  { id: "next-tab", label: "Próxima aba", default: ["Mod+Tab"] },
  { id: "prev-tab", label: "Aba anterior", default: ["Mod+Shift+Tab"] },
  { id: "focus-url", label: "Ir para a URL", default: ["Mod+L"] },
  { id: "code", label: "Gerar código", default: ["Mod+Shift+C"] },
  { id: "filter-tree", label: "Filtrar a árvore", default: ["Mod+Shift+F"], workspace: true },
  { id: "zoom-in", label: "Aumentar o zoom", default: ["Mod+=", "Mod+Plus", "Mod+Shift+Plus"] },
  { id: "zoom-out", label: "Diminuir o zoom", default: ["Mod+-"] },
  { id: "zoom-reset", label: "Restaurar zoom", default: ["Mod+0"] },
  { id: "view-requests", label: "Ir para Requisições", default: ["Mod+1"], workspace: true },
  { id: "view-environments", label: "Ir para Ambientes", default: ["Mod+2"], workspace: true },
  { id: "view-runner", label: "Ir para o Runner", default: ["Mod+3"], workspace: true },
  { id: "view-mock", label: "Ir para o Mock server", default: ["Mod+4"], workspace: true },
  { id: "view-webhook", label: "Ir para Webhooks", default: ["Mod+5"], workspace: true },
  { id: "view-monitors", label: "Ir para Monitors", default: ["Mod+6"], workspace: true },
  { id: "view-history", label: "Ir para o Histórico", default: ["Mod+7"], workspace: true },
];

const KEY = "raven.keys";

export const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

function loadOverrides(): Record<string, string[]> {
  try {
    const o = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return o && typeof o === "object" ? o : {};
  } catch {
    return {};
  }
}

let overrides: Record<string, string[]> = typeof localStorage !== "undefined" ? loadOverrides() : {};

function persist() {
  localStorage.setItem(KEY, JSON.stringify(overrides));
}

/** Teclas atuais de uma ação (as do usuário ou as padrão). */
export function bindings(id: string): string[] {
  return overrides[id] ?? KEYMAP.find((a) => a.id === id)?.default ?? [];
}

export function isCustom(id: string): boolean {
  return id in overrides;
}

/** Troca as teclas de uma ação; `null` volta ao padrão. */
export function setBindings(id: string, combos: string[] | null) {
  const def = KEYMAP.find((a) => a.id === id)?.default ?? [];
  if (combos === null || JSON.stringify(combos) === JSON.stringify(def)) delete overrides[id];
  else overrides[id] = combos;
  persist();
}

export function resetAll() {
  overrides = {};
  persist();
}

/** Combinação de um evento de teclado ("Mod+Shift+P"), ou null se for só um modificador. */
export function comboFromEvent(e: KeyboardEvent): string | null {
  let k = e.key;
  if (["Control", "Shift", "Alt", "Meta", "AltGraph", "OS"].includes(k)) return null;
  // Com Shift, "1" vira "!": para números vale a tecla física.
  if (/^Digit\d$/.test(e.code) && e.shiftKey) k = e.code.slice(5);
  if (k === "+") k = "Plus";
  else if (k === " ") k = "Space";
  else if (k.length === 1) k = k.toUpperCase();
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("Mod");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  parts.push(k);
  return parts.join("+");
}

/** Ação ligada a esta combinação. */
export function actionFor(combo: string): KeyAction | undefined {
  return KEYMAP.find((a) => bindings(a.id).includes(combo));
}

/** Outras ações que usam a mesma combinação. */
export function conflicts(combo: string, exceptId: string): KeyAction[] {
  return KEYMAP.filter((a) => a.id !== exceptId && bindings(a.id).includes(combo));
}

/** Combinação para mostrar: "Ctrl+Shift+P" (ou "⌘⇧P" no macOS). */
export function display(combo: string): string {
  const parts = combo.split("+").map((p) => (p === "Plus" ? "+" : p));
  if (isMac) {
    const sym: Record<string, string> = { Mod: "⌘", Shift: "⇧", Alt: "⌥", Enter: "↩", Tab: "⇥" };
    return parts.map((p) => sym[p] ?? p).join("");
  }
  return parts.map((p) => (p === "Mod" ? "Ctrl" : p)).join("+");
}

/** Primeira combinação de uma ação, pronta para mostrar ("" se não tiver). */
export function shortcut(id: string): string {
  const b = bindings(id)[0];
  return b ? display(b) : "";
}
