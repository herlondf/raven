// Assistente de primeira execução: em que passo parou e se já terminou.
// Fica no localStorage (por computador), como no Spider.

const KEY = "raven.setup";

export const STEPS = ["welcome", "account", "ai", "mcp", "workspace", "ready"] as const;
export type Step = (typeof STEPS)[number];

type Saved = { done: boolean; started: boolean; step: number; skipped: Step[] };

function load(): Saved | null {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "null");
    return v && typeof v === "object" ? v : null;
  } catch {
    return null;
  }
}

class Setup {
  open = $state(false);
  step = $state(0);
  skipped = $state<Step[]>([]);

  /**
   * Na partida: primeira vez abre no passo 0; começado e não terminado reabre no
   * passo salvo. Quem já usava o Raven (tem workspaces recentes) não é interrompido.
   * `disabled` vale para testes automáticos.
   */
  start(hasHistory: boolean, disabled: boolean): "opened" | "new-feature" | null {
    const s = load();
    if (disabled || s?.done) return null;
    if (s?.started) {
      this.step = Math.min(s.step, STEPS.length - 1);
      this.skipped = s.skipped ?? [];
      this.open = true;
      return "opened";
    }
    if (hasHistory) {
      this.save({ done: true });
      return "new-feature";
    }
    this.show(0);
    return "opened";
  }

  show(step = 0) {
    this.step = step;
    this.open = true;
    this.save({ started: true });
  }

  go(step: number) {
    this.step = Math.max(0, Math.min(step, STEPS.length - 1));
    this.save({ started: true });
  }

  skip() {
    const id = STEPS[this.step];
    if (!this.skipped.includes(id)) this.skipped.push(id);
    this.go(this.step + 1);
  }

  next() {
    const id = STEPS[this.step];
    this.skipped = this.skipped.filter((s) => s !== id);
    this.go(this.step + 1);
  }

  /** Fecha sem terminar: reabre no mesmo passo na próxima vez. */
  later() {
    this.open = false;
    this.save({ started: true });
  }

  finish() {
    this.open = false;
    this.save({ done: true, started: false });
  }

  private save(patch: Partial<Saved>) {
    const cur = load() ?? { done: false, started: false, step: 0, skipped: [] };
    localStorage.setItem(KEY, JSON.stringify({ ...cur, step: this.step, skipped: this.skipped, ...patch }));
  }
}

export const setup = new Setup();
