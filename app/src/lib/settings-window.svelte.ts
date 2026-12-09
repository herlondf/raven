// Janela de Ajustes: aberta ou não, e em qual seção.
// Abre com Ctrl+, (ou Ctrl+8), pelo ⚙ da barra de ferramentas e pela paleta.

export type SettingsSection =
  | "general"
  | "appearance"
  | "account"
  | "network"
  | "cookies"
  | "import"
  | "ai"
  | "mcp"
  | "recording"
  | "shortcuts"
  | "workspace"
  | "about";

/** Seções, na ordem da lista à esquerda: [id, rótulo em português, ícone, só com workspace]. */
export const SECTIONS: [SettingsSection, string, string, boolean][] = [
  ["general", "Geral", "settings", false],
  ["appearance", "Aparência", "sun", false],
  ["account", "Conta e sincronização", "cloud-check", false],
  ["network", "Rede", "globe", true],
  ["cookies", "Cookies", "cookie", true],
  ["import", "Importar e exportar", "import", true],
  ["ai", "Inteligência artificial", "sparkle", false],
  ["mcp", "Controle por IA (MCP)", "robot", false],
  ["recording", "Modo gravação", "record", false],
  ["shortcuts", "Atalhos", "keyboard", false],
  ["workspace", "Workspace", "folder", true],
  ["about", "Sobre", "info", false],
];

const IDS = new Set<string>(SECTIONS.map((s) => s[0]));

class SettingsWindow {
  open = $state(false);
  section = $state<SettingsSection>("general");
  /** Gravando um atalho: as teclas não disparam ações. */
  recording = $state(false);

  /** Abre; `focus` escolhe a seção (aceita os nomes de `store.settingsFocus`). */
  show(focus?: string | null) {
    if (focus && IDS.has(focus)) this.section = focus as SettingsSection;
    this.open = true;
  }

  close() {
    this.open = false;
    this.recording = false;
  }

  toggle() {
    if (this.open) this.close();
    else this.show();
  }
}

export const settingsWin = new SettingsWindow();
