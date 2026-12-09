// Idioma da tela: português (o texto do código) ou inglês.
//
// Uso: t("Salvar") devolve "Save" em inglês. A chave é o próprio texto em
// português, então o código continua legível e texto sem tradução aparece
// em português em vez de sumir. Variáveis: t("{n} mudanças", { n: 3 }).
// Os dicionários ficam em i18n/en/*.ts (um por área da tela) e são somados aqui.

export type LangChoice = "system" | "pt" | "en";
export type Lang = "pt" | "en";

const KEY = "raven.lang";

const modules = import.meta.glob<{ default: Record<string, string> }>("./i18n/en/*.ts", { eager: true });
const EN: Record<string, string> = Object.assign({}, ...Object.values(modules).map((m) => m.default));

function systemLang(sys: string | null): Lang {
  const l = sys || (typeof navigator !== "undefined" && (navigator.languages?.[0] ?? navigator.language)) || "pt";
  return l.toLowerCase().startsWith("pt") ? "pt" : "en";
}

class I18n {
  choice = $state<LangChoice>(load());
  /** Idioma do sistema informado pelo app (variáveis de ambiente), se houver. */
  system = $state<string | null>(null);
  lang = $derived<Lang>(this.choice === "system" ? systemLang(this.system) : this.choice);
  /** Para datas e números (Intl). */
  locale = $derived(this.lang === "pt" ? "pt-BR" : "en-US");

  set(c: LangChoice) {
    this.choice = c;
    localStorage.setItem(KEY, c);
    document.documentElement.lang = this.locale;
  }
}

function load(): LangChoice {
  try {
    const v = localStorage.getItem(KEY);
    return v === "pt" || v === "en" || v === "system" ? v : "system";
  } catch {
    return "system";
  }
}

export const i18n = new I18n();

/** Texto no idioma da tela. `vars` troca `{nome}` pelo valor. */
export function t(pt: string, vars?: Record<string, string | number>): string {
  let s = i18n.lang === "en" ? (EN[pt] ?? pt) : pt;
  if (vars) for (const [k, v] of Object.entries(vars)) s = s.replaceAll(`{${k}}`, String(v));
  return s;
}

/** Singular ou plural: tn(n, "{n} arquivo", "{n} arquivos"). */
export function tn(n: number, one: string, many: string, vars?: Record<string, string | number>): string {
  return t(n === 1 ? one : many, { n, ...vars });
}

// Prefixos dos erros do núcleo (Rust). O núcleo fala português também com o MCP e a CLI,
// então a tradução é só na hora de mostrar.
const ERROR_PREFIXES: [string, string][] = [
  ["falha na requisição: ", "request failed: "],
  ["método HTTP inválido: ", "invalid HTTP method: "],
  ["URL inválida: ", "invalid URL: "],
  ["header inválido: ", "invalid header: "],
  ["não foi possível ler ou gravar ", "could not read or write "],
  ["YAML inválido em ", "invalid YAML in "],
  ["nenhum workspace aberto", "no workspace open"],
  ["não é um workspace do Raven (falta raven.yaml): ", "not a Raven workspace (raven.yaml missing): "],
  ["caminho inválido: ", "invalid path: "],
  ["não encontrado: ", "not found: "],
  ["já existe: ", "already exists: "],
  ["erro no script: ", "script error: "],
];

/** Erro vindo do núcleo, no idioma da tela (troca o prefixo conhecido; o detalhe fica). */
export function tError(msg: string): string {
  if (i18n.lang === "pt") return msg;
  const full = EN[msg];
  if (full) return full;
  for (const [pt, en] of ERROR_PREFIXES) if (msg.startsWith(pt)) return en + msg.slice(pt.length);
  return msg;
}

/** Chaves do dicionário (para o script que confere traduções). */
export const EN_KEYS = Object.keys(EN);
