// Estado da tela. Tudo que muda no núcleo chega como evento "raven"
// (de um clique, do MCP ou de um monitor) e é tratado em `handle`.

import { pathParams } from "./query";
import { listen } from "@tauri-apps/api/event";
import { api, saveDialog } from "./api";
import { recordFrom, rowsFrom } from "./format";
import { i18n, tError, t } from "./i18n.svelte";
import type {
  GitFileState,
  GitStatus,
  Auth,
  RequestOptions,
  RunOptions,
  StreamInfo,
  StreamMessage,
  BodyMode,
  Example,
  ImportReport,
  McpInfo,
  MockHit,
  MockStatus,
  MonitorState,
  PartValue,
  RavenEvent,
  Request,
  Row,
  RunItem,
  RunReport,
  SendOutcome,
  TreeNode,
  WebhookEvent,
  WebhookStatus,
  VarInfo,
  WorkspaceInfo,
} from "./types";
import { streamKind } from "./types";

export type View =
  | "requests"
  | "environments"
  | "folder"
  | "runner"
  | "mock"
  | "webhook"
  | "monitors"
  | "history"
  | "settings"
  | "docs";

export interface PartRow {
  key: string;
  value: string;
  file: boolean;
}

export interface Tab {
  id: string;
  /** Caminho em collections/; `null` = requisição avulsa, ainda não salva. */
  path: string | null;
  name: string;
  method: string;
  url: string;
  headers: Row[];
  bodyMode: BodyMode;
  gqlQuery: string;
  gqlVars: string;
  bodyText: string;
  form: Row[];
  multipart: PartRow[];
  /** Caminho do arquivo do corpo binário. */
  binaryFile: string;
  pre: string;
  post: string;
  /** `null` = herda da pasta. */
  auth: Auth | null;
  options: RequestOptions;
  /** Valores dos `:nome` do caminho (guarda até os que saíram da URL, para não perder ao editar). */
  pathParams: Record<string, string>;
  /** Conexão WS/SSE avulsa (sem arquivo): o id que o núcleo deu. */
  streamId?: string;
  /** Mensagem sendo escrita (WebSocket). Não vai para o arquivo. */
  streamDraft?: string;
  examples: Example[];
  /** Documentação em Markdown. */
  docs: string;
  /** Snapshot do que está no disco, para saber se há alteração. */
  saved: string;
  outcome: SendOutcome | null;
  sending: boolean;
  /** Quando o envio começou (para o cronômetro) e o ticket para cancelar. */
  sentAt?: number;
  ticket?: string;
  /** Veio do MCP (avulsa). */
  fromAi?: boolean;
  /** Aba temporária (um clique na árvore): a próxima abertura a reaproveita. Editar fixa. */
  preview?: boolean;
}

export interface MenuItem {
  label: string;
  icon?: string;
  shortcut?: string;
  danger?: boolean;
  disabled?: boolean;
  run?: () => void;
  /** Linha divisória antes deste item. */
  separator?: boolean;
}

export interface Menu {
  x: number;
  y: number;
  items: MenuItem[];
}

export interface Toast {
  id: number;
  kind: "info" | "ok" | "error";
  text: string;
  action?: { label: string; run: () => void };
  /** Sumindo (fade de 0,4 s antes de sair da lista). */
  leaving?: boolean;
  /** Sobe a cada repetição da mesma mensagem (o aviso pisca de novo). */
  bump?: number;
}

export interface Dialog {
  kind: "prompt" | "confirm";
  title: string;
  /** Linha discreta abaixo do título (opcional). */
  detail?: string;
  value: string;
  okLabel: string;
  danger: boolean;
  resolve: (v: string | null) => void;
}

export interface RunState {
  running: boolean;
  target: string;
  total: number;
  items: RunItem[];
  report: RunReport | null;
}

let seq = 0;
const TOAST_MS = 4500;
const TOAST_FADE_MS = 400;
const TOAST_MAX = 5;
const toastTimers = new Map<number, ReturnType<typeof setTimeout>>();
const newId = () => `t${++seq}`;

export function toRequest(t: Tab): Request {
  const req: Request = {
    name: t.name,
    method: t.method,
    url: t.url,
    headers: recordFrom(t.headers),
  };
  if (t.bodyMode === "json") req.body = { json: t.bodyText };
  else if (t.bodyMode === "text") req.body = { text: t.bodyText };
  else if (t.bodyMode === "form") req.body = { form: recordFrom(t.form) };
  else if (t.bodyMode === "graphql")
    req.body = { graphql: t.gqlVars.trim() ? { query: t.gqlQuery, variables: t.gqlVars } : { query: t.gqlQuery } };
  else if (t.bodyMode === "multipart") {
    const parts: Record<string, PartValue> = {};
    for (const p of t.multipart) {
      if (p.key.trim()) parts[p.key.trim()] = p.file ? { file: p.value } : p.value;
    }
    req.body = { multipart: parts };
  } else if (t.bodyMode === "binary") req.body = { binary: t.binaryFile };
  const scripts: { pre?: string; post?: string } = {};
  if (t.pre.trim()) scripts.pre = t.pre;
  if (t.post.trim()) scripts.post = t.post;
  if (scripts.pre || scripts.post) req.scripts = scripts;
  if (t.auth && t.auth.type !== "inherit") req.auth = JSON.parse(JSON.stringify(t.auth));
  const o: RequestOptions = {};
  if (t.options.timeout_ms != null && t.options.timeout_ms > 0) o.timeout_ms = t.options.timeout_ms;
  if (t.options.follow_redirects != null) o.follow_redirects = t.options.follow_redirects;
  if (t.options.verify_tls != null) o.verify_tls = t.options.verify_tls;
  if (Object.keys(o).length) req.options = o;
  const pp: Record<string, string> = {};
  for (const n of pathParams(t.url)) if (t.pathParams[n]) pp[n] = t.pathParams[n];
  if (Object.keys(pp).length) req.path_params = pp;
  if (t.examples.length) req.examples = t.examples;
  if (t.docs.trim()) req.docs = t.docs;
  return req;
}

function tabFrom(path: string | null, req: Request, saved = true): Tab {
  const b = req.body ?? {};
  let bodyMode: BodyMode = "none";
  if (b.json != null) bodyMode = "json";
  else if (b.text != null) bodyMode = "text";
  else if (b.form != null) bodyMode = "form";
  else if (b.multipart != null) bodyMode = "multipart";
  else if (b.graphql != null) bodyMode = "graphql";
  else if (b.binary != null) bodyMode = "binary";
  const t: Tab = {
    id: newId(),
    path,
    name: req.name,
    method: (req.method || "GET").toUpperCase(),
    url: req.url ?? "",
    headers: rowsFrom(req.headers),
    bodyMode,
    bodyText: b.json ?? b.text ?? "",
    gqlQuery: b.graphql?.query ?? "",
    gqlVars: b.graphql?.variables ?? "",
    form: rowsFrom(b.form),
    multipart: Object.entries(b.multipart ?? {}).map(([key, v]) =>
      typeof v === "string" ? { key, value: v, file: false } : { key, value: v.file, file: true },
    ),
    binaryFile: b.binary ?? "",
    pre: req.scripts?.pre ?? "",
    post: req.scripts?.post ?? "",
    auth: req.auth ? JSON.parse(JSON.stringify(req.auth)) : null,
    options: { ...(req.options ?? {}) },
    pathParams: { ...(req.path_params ?? {}) },
    examples: req.examples ?? [],
    docs: req.docs ?? "",
    saved: "",
    outcome: null,
    sending: false,
  };
  t.saved = saved ? JSON.stringify(toRequest(t)) : "";
  return t;
}

/** Troca o conteúdo da aba pelo de `req` (ex.: curl colado). Fica como alteração não salva. */
export function fillTab(t: Tab, req: Request) {
  const fresh = tabFrom(t.path, req, false);
  Object.assign(t, {
    ...fresh,
    id: t.id,
    path: t.path,
    name: t.path ? t.name : fresh.name,
    examples: t.examples,
    docs: t.docs,
    saved: t.saved,
    outcome: t.outcome,
    sending: t.sending,
    preview: false,
  });
}

function updateTabFrom(t: Tab, req: Request) {
  const fresh = tabFrom(t.path, req);
  Object.assign(t, { ...fresh, id: t.id, outcome: t.outcome, sending: t.sending, fromAi: t.fromAi });
}

export function isDirty(t: Tab): boolean {
  return JSON.stringify(toRequest(t)) !== t.saved;
}

class Store {
  ready = $state(false);
  workspace = $state<WorkspaceInfo | null>(null);
  recent = $state<string[]>([]);
  tree = $state<TreeNode[]>([]);
  environments = $state<string[]>([]);
  activeEnv = $state<string | null>(null);
  tabs = $state<Tab[]>([]);
  activeTabId = $state<string | null>(null);
  view = $state<View>("requests");
  folderPath = $state("");
  envSelected = $state<string | null>(null);
  envVersion = $state(0);
  /** Conexões WS/SSE: estado e linha do tempo (fica depois de fechar). */
  streams = $state<Record<string, { info: StreamInfo | null; messages: StreamMessage[] }>>({});
  /** Relatório da última importação (os Ajustes mostram os avisos). */
  lastImport = $state<ImportReport | null>(null);
  /** Muda quando os cookies podem ter mudado (envio ou limpeza). */
  cookieVersion = $state(0);
  /** Git do workspace (null: ainda não leu ou deu erro). */
  git = $state<GitStatus | null>(null);
  /** Painel de commit aberto. */
  gitOpen = $state(false);
  private gitTimer: ReturnType<typeof setTimeout> | undefined;
  /** Arquivo da árvore (relativo a collections/) → estado no git. Pastas herdam dos filhos. */
  gitMarks = $derived.by(() => {
    const m = new Map<string, GitFileState>();
    for (const f of this.git?.files ?? []) {
      if (!f.path.startsWith("collections/")) continue;
      const rel = f.path.slice("collections/".length);
      m.set(rel, f.status);
      const parts = rel.split("/");
      for (let i = 1; i < parts.length; i++) {
        const dir = parts.slice(0, i).join("/");
        if (!m.has(dir)) m.set(dir, "modified");
      }
    }
    return m;
  });
  /** Muda a cada alteração na árvore (arquivos de requisição ou pasta). */
  treeVersion = $state(0);
  historyVersion = $state(0);
  recording = $state(false);
  mcp = $state<McpInfo | null>(null);
  run = $state<RunState>({ running: false, target: "", total: 0, items: [], report: null });
  mock = $state<MockStatus | null>(null);
  mockHits = $state<MockHit[]>([]);
  webhook = $state<WebhookStatus | null>(null);
  webhookEvents = $state<WebhookEvent[]>([]);
  monitors = $state<MonitorState[]>([]);
  toasts = $state<Toast[]>([]);
  dialog = $state<Dialog | null>(null);
  /** Última ação vinda do MCP, para o indicador na barra. */
  aiActivity = $state<{ text: string; ts: number } | null>(null);
  /** Testes automáticos: o assistente de primeira execução não abre sozinho. */
  setupDisabled = $state(false);
  /** Seção dos Ajustes para rolar até ela ao abrir ("ai", "account"…). */
  settingsFocus = $state<string | null>(null);
  menu = $state<Menu | null>(null);
  /** Variáveis que valem para a aba ativa (destaque e autocompletar de {{...}}). */
  vars = $state<VarInfo[]>([]);
  private varsKey = "";
  /** Paleta aberta: comandos (Ctrl+K) ou requisições (Ctrl+P). */
  palette = $state<"commands" | "requests" | null>(null);
  /** Aba cujo código está sendo mostrado (diálogo "Gerar código"). */
  codeFor = $state<string | null>(null);
  /** Pasta da documentação gerada ("" = workspace). */
  docsTarget = $state("");
  showDocs(target: string) {
    this.docsTarget = target;
    this.view = "docs";
  }
  /** Aba cujo "Comparar respostas" está aberto. */
  compareFor = $state<string | null>(null);
  /** Filtro da árvore. */
  treeFilter = $state("");
  /** Caminhos de abas fechadas, para Ctrl+Shift+T. */
  private closed: string[] = [];

  private opening = new Map<string, Promise<Tab | null>>();

  get activeTab(): Tab | null {
    return this.tabs.find((t) => t.id === this.activeTabId) ?? null;
  }

  async init() {
    await listen<RavenEvent>("raven", (e) => this.handle(e.payload));
    await listen("raven-ready", () => this.refreshApp());
    await this.refreshApp();
    this.ready = true;
  }

  async refreshApp() {
    const s = await api.appState();
    i18n.system = s.system_lang ?? null;
    document.documentElement.lang = i18n.locale;
    this.recent = s.recent;
    this.recording = s.recording;
    this.mcp = s.mcp;
    this.setupDisabled = !!s.setup_disabled;
    if (s.workspace && s.workspace.root !== this.workspace?.root) {
      await this.loadWorkspace(s.workspace);
    }
  }

  /** Relê o status do git (agrupa chamadas seguidas). */
  refreshGit() {
    clearTimeout(this.gitTimer);
    this.gitTimer = setTimeout(async () => {
      if (!this.workspace) return void (this.git = null);
      this.git = await api.gitStatus().catch(() => null);
    }, 250);
  }

  private async loadWorkspace(info: WorkspaceInfo) {
    this.workspace = info;
    this.git = null;
    this.refreshGit();
    this.environments = info.environments;
    this.activeEnv = info.active_environment;
    this.tabs = [];
    this.activeTabId = null;
    this.view = "requests";
    this.run = { running: false, target: "", total: 0, items: [], report: null };
    this.mockHits = [];
    this.webhookEvents = [];
    this.envSelected = info.active_environment ?? info.environments[0] ?? null;
    const app = await api.appState();
    this.recent = app.recent;
    await Promise.all([
      this.refreshTree(),
      api.mockStatus().then((m) => (this.mock = m)).catch(() => {}),
      api.webhookStatus().then((w) => (this.webhook = w)),
      api.monitors().then((m) => (this.monitors = m)).catch(() => {}),
    ]);
  }

  /** Pede um texto. `null` = cancelou. */
  ask(title: string, value = "", okLabel = "OK", detail?: string): Promise<string | null> {
    return new Promise((resolve) => {
      this.dialog = { kind: "prompt", title, detail, value, okLabel, danger: false, resolve };
    });
  }

  /**
   * Pede confirmação. Por padrão é destrutiva, com o botão "Sim, fazer": aí
   * Enter não confirma (só o clique ou Tab até o botão). `detail` é a linha
   * discreta sob o título.
   */
  async confirm(title: string, okLabel?: string, danger = true, detail?: string): Promise<boolean> {
    const label = okLabel ?? (danger ? t("Sim, fazer") : t("Confirmar"));
    const r = await new Promise<string | null>((resolve) => {
      this.dialog = { kind: "confirm", title, detail, value: "", okLabel: label, danger, resolve };
    });
    return r !== null;
  }

  closeDialog(value: string | null) {
    const d = this.dialog;
    this.dialog = null;
    d?.resolve(value);
  }

  /**
   * Aviso no canto. Erros ficam até fechar; os outros somem em 4,5 s (o mouse
   * em cima segura). A mesma mensagem reinicia o aviso que já está na tela em
   * vez de empilhar, e ficam no máximo 5 (sai o mais antigo que não é erro).
   * A primeira linha do texto é o título; as seguintes viram o detalhe.
   */
  toast(kind: Toast["kind"], text: string, action?: Toast["action"]) {
    const body = kind === "error" ? tError(text) : text;
    const same = this.toasts.find((x) => x.kind === kind && x.text === body);
    if (same) {
      same.leaving = false;
      same.bump = (same.bump ?? 0) + 1;
      if (action) same.action = action;
      this.armToast(same.id);
      return;
    }
    const id = ++seq;
    this.toasts.push({ id, kind, text: body, action });
    while (this.toasts.length > TOAST_MAX) {
      const old = this.toasts.find((x) => x.kind !== "error") ?? this.toasts[0];
      this.dropToast(old.id);
    }
    this.armToast(id);
  }

  /** (Re)começa a contagem para sumir. Erros não somem sozinhos. */
  armToast(id: number) {
    this.holdToast(id);
    const x = this.toasts.find((x) => x.id === id);
    if (!x || x.kind === "error") return;
    toastTimers.set(id, setTimeout(() => this.dismiss(id), TOAST_MS));
  }

  /** Segura o aviso (mouse em cima): para a contagem e cancela o fade. */
  holdToast(id: number) {
    clearTimeout(toastTimers.get(id));
    toastTimers.delete(id);
    const x = this.toasts.find((x) => x.id === id);
    if (x?.leaving) x.leaving = false;
  }

  /** Tira da lista na hora, sem fade. */
  private dropToast(id: number) {
    clearTimeout(toastTimers.get(id));
    toastTimers.delete(id);
    this.toasts = this.toasts.filter((x) => x.id !== id);
  }

  /** Menu de contexto na posição do evento (ou embaixo do elemento, pelo teclado). */
  openMenu(e: MouseEvent | KeyboardEvent, items: MenuItem[]) {
    e.preventDefault();
    e.stopPropagation();
    let x = 0;
    let y = 0;
    if (e instanceof MouseEvent && (e.clientX || e.clientY)) {
      x = e.clientX;
      y = e.clientY;
    } else {
      const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
      x = r.left + 12;
      y = r.bottom;
    }
    this.menu = { x, y, items };
  }

  /** Fecha o aviso com fade de 0,4 s. */
  dismiss(id: number) {
    const x = this.toasts.find((x) => x.id === id);
    if (!x || x.leaving) return;
    clearTimeout(toastTimers.get(id));
    x.leaving = true;
    toastTimers.set(
      id,
      setTimeout(() => {
        // Se voltou a ser segurado durante o fade (mouse ou repetição), fica.
        if (this.toasts.find((y) => y.id === id)?.leaving) this.dropToast(id);
      }, TOAST_FADE_MS),
    );
  }

  /** Roda uma ação e mostra o erro, se houver. */
  async attempt<T>(fn: () => Promise<T>, okText?: string): Promise<T | undefined> {
    try {
      const r = await fn();
      if (okText) this.toast("ok", okText);
      return r;
    } catch (e) {
      this.toast("error", String(e));
      return undefined;
    }
  }

  private ai(text: string) {
    this.aiActivity = { text, ts: Date.now() };
  }

  // ---------- eventos ----------

  async handle(e: RavenEvent) {
    switch (e.type) {
      case "workspace_opened":
        await this.loadWorkspace(e.info);
        break;
      case "workspace_closed":
        this.workspace = null;
        this.tree = [];
        this.tabs = [];
        this.activeTabId = null;
        this.recent = (await api.appState()).recent;
        break;
      case "stream_message": {
        const s = (this.streams[e.id] ??= { info: null, messages: [] });
        s.messages.push(e.message);
        if (s.messages.length > 2000) s.messages.splice(0, s.messages.length - 2000);
        break;
      }
      case "stream_state": {
        const s = (this.streams[e.info.id] ??= { info: null, messages: [] });
        s.info = e.info;
        break;
      }
      case "cookies_changed":
        this.cookieVersion++;
        break;
      case "oauth_login":
        this.toast("info", t("Abri o login no navegador. Se não abriu, o link foi copiado."));
        navigator.clipboard.writeText(e.url).catch(() => {});
        break;
      case "git_changed":
        this.refreshGit();
        break;
      case "tree_changed":
        this.refreshGit();
        this.treeVersion++;
        this.refreshVars(true);
        await this.refreshTree();
        await this.reloadCleanTabs();
        this.mock = await api.mockStatus().catch(() => this.mock);
        break;
      case "environments_changed":
        this.refreshGit();
        this.environments = await api.listEnvironments().catch(() => this.environments);
        if (!this.envSelected || !this.environments.includes(this.envSelected)) {
          this.envSelected = e.name ?? this.activeEnv ?? this.environments[0] ?? null;
        }
        this.envVersion++;
        break;
      case "active_environment":
        this.activeEnv = e.name;
        if (!this.envSelected) this.envSelected = e.name;
        break;
      case "open_request":
        this.view = "requests";
        await this.openRequest(e.path);
        break;
      case "request_sent":
        await this.onSent(e.outcome);
        this.historyVersion++;
        this.cookieVersion++;
        break;
      case "run_started":
        this.view = "runner";
        this.run = { running: true, target: e.target, total: e.total, items: [], report: null };
        break;
      case "run_progress":
        this.run.items.push(e.item);
        this.run.total = e.total;
        break;
      case "run_finished":
        this.run.running = false;
        this.run.report = e.report;
        this.historyVersion++;
        break;
      case "mock":
        this.mock = e.status;
        break;
      case "mock_hit":
        this.mockHits.unshift(e.hit);
        this.mockHits.length = Math.min(this.mockHits.length, 200);
        break;
      case "webhook":
        this.webhook = e.status;
        break;
      case "webhook_received":
        this.webhookEvents.unshift(e.event);
        this.webhookEvents.length = Math.min(this.webhookEvents.length, 200);
        break;
      case "monitor_result": {
        this.monitors = await api.monitors().catch(() => this.monitors);
        const r = e.result;
        if (!r.passed) this.toast("error", t("Monitor \"{nome}\" falhou: {resumo}", { nome: r.monitor, resumo: r.summary ?? "" }));
        break;
      }
      case "recording_mode":
        this.recording = e.enabled;
        break;
    }
  }

  private async onSent(o: SendOutcome) {
    let tab: Tab | null = null;
    if (o.path) {
      tab = this.tabs.find((t) => t.path === o.path) ?? (await this.openRequest(o.path));
    } else {
      tab = this.tabs.find((t) => t.path === null && t.sending) ?? null;
      if (!tab) {
        // Requisição avulsa disparada pela IA: abre numa aba nova.
        tab = this.newScratch(false);
        const req: Request = {
          name: o.name || t("Avulsa (IA)"),
          method: o.sent?.method ?? "GET",
          url: o.sent?.url ?? "",
          headers: o.sent?.headers ?? {},
        };
        if (o.sent?.body) req.body = { text: o.sent.body };
        updateTabFrom(tab, req);
        tab.saved = "";
        tab.fromAi = true;
        this.ai(t("enviou {metodo} {url}", { metodo: req.method, url: req.url }));
      }
    }
    if (!tab) return;
    tab.outcome = o;
    tab.sending = false;
    this.view = "requests";
    this.activeTabId = tab.id;
  }

  // ---------- workspace ----------

  async refreshTree() {
    this.tree = this.workspace ? await api.tree().catch(() => []) : [];
  }

  /** Abas sem alteração acompanham o disco (ex.: a IA editou o arquivo). */
  private async reloadCleanTabs() {
    for (const t of [...this.tabs]) {
      if (!t.path || isDirty(t)) continue;
      try {
        const req = await api.readRequest(t.path);
        if (JSON.stringify(req) !== JSON.stringify(JSON.parse(t.saved))) updateTabFrom(t, req);
      } catch {
        // Arquivo sumiu: fecha a aba.
        this.tabs = this.tabs.filter((x) => x.id !== t.id);
        if (this.activeTabId === t.id) this.activeTabId = this.tabs.at(-1)?.id ?? null;
      }
    }
  }

  async openWorkspace(path: string) {
    await this.attempt(() => api.openWorkspace(path));
  }

  async createWorkspace(path: string, name: string) {
    await this.attempt(() => api.createWorkspace(path, name), t("Workspace criado"));
  }

  async setEnvironment(name: string | null) {
    await this.attempt(() => api.setActiveEnvironment(name));
  }

  // ---------- abas ----------

  /** Abre (ou foca) a aba da requisição. `preview`: aba temporária, reaproveitada pela próxima. */
  openRequest(path: string, preview = false): Promise<Tab | null> {
    const existing = this.tabs.find((t) => t.path === path);
    if (existing) {
      if (!preview) existing.preview = false;
      this.activeTabId = existing.id;
      this.view = "requests";
      return Promise.resolve(existing);
    }
    const pending = this.opening.get(path);
    if (pending) return pending;
    const p = (async () => {
      try {
        const req = await api.readRequest(path);
        const again = this.tabs.find((t) => t.path === path);
        if (again) return again;
        const tab = tabFrom(path, req);
        tab.preview = preview;
        const old = preview ? this.tabs.findIndex((t) => t.preview && !isDirty(t)) : -1;
        if (old >= 0) this.tabs[old] = tab;
        else this.tabs.push(tab);
        this.activeTabId = tab.id;
        this.view = "requests";
        return this.tabs.find((t) => t.id === tab.id) ?? null;
      } catch (e) {
        this.toast("error", String(e));
        return null;
      } finally {
        this.opening.delete(path);
      }
    })();
    this.opening.set(path, p);
    return p;
  }

  pin(t: Tab) {
    t.preview = false;
  }

  moveTab(fromId: string, toId: string) {
    const from = this.tabs.findIndex((t) => t.id === fromId);
    const to = this.tabs.findIndex((t) => t.id === toId);
    if (from < 0 || to < 0 || from === to) return;
    const [t] = this.tabs.splice(from, 1);
    this.tabs.splice(to, 0, t);
  }

  async closeTabs(ids: string[]) {
    for (const id of ids) await this.closeTab(id);
  }

  async reopenClosed() {
    while (this.closed.length) {
      const path = this.closed.pop()!;
      if (await this.openRequest(path).catch(() => null)) return;
    }
  }

  newScratch(activate = true): Tab {
    const tab = tabFrom(null, { name: t("Nova requisição"), method: "GET", url: "", headers: {} });
    this.tabs.push(tab);
    if (activate) {
      this.activeTabId = tab.id;
      this.view = "requests";
    }
    return this.tabs.find((t) => t.id === tab.id)!;
  }

  async closeTab(id: string) {
    const tab = this.tabs.find((x) => x.id === id);
    if (tab && isDirty(tab) && !(await this.confirm(t("\"{nome}\" tem alterações não salvas. Fechar mesmo assim?", { nome: tab.name }), t("Fechar"))))
      return;
    const i = this.tabs.findIndex((x) => x.id === id);
    if (tab?.path) this.closed.push(tab.path);
    this.tabs = this.tabs.filter((x) => x.id !== id);
    if (this.activeTabId === id) this.activeTabId = this.tabs[Math.max(0, i - 1)]?.id ?? null;
  }

  /** Salva. Aba avulsa vai para `folder` (padrão: raiz). */
  async saveTab(tab: Tab, folder = "") {
    tab.preview = false;
    const req = toRequest(tab);
    if (tab.path) {
      const ok = await this.attempt(() => api.saveRequest(tab.path!, req));
      if (ok !== undefined) tab.saved = JSON.stringify(req);
    } else {
      const path = await this.attempt(() => api.createRequest(folder, req));
      if (path) {
        tab.path = path;
        tab.saved = JSON.stringify(req);
        tab.fromAi = false;
        this.toast("ok", t("Salvo em {caminho}", { caminho: path }));
      }
    }
  }

  streamOf(t: Tab) {
    const id = t.path ?? t.streamId;
    return id ? (this.streams[id] ?? null) : null;
  }

  /** Conecta (ou desconecta, se já está aberta) uma requisição WS/SSE. */
  async toggleStream(t: Tab) {
    const cur = this.streamOf(t);
    if (cur?.info?.open) {
      await api.streamClose(cur.info.id);
      return;
    }
    if (!t.url.trim()) return;
    // Conexão nova, linha do tempo nova.
    if (t.path) this.streams[t.path] = { info: null, messages: [] };
    const info = await this.attempt(() => api.streamOpen(t.path, toRequest(t)));
    if (!info) return;
    t.streamId = info.id;
    const s = (this.streams[info.id] ??= { info: null, messages: [] });
    s.info ??= info;
  }

  async streamSend(t: Tab, text: string) {
    const id = this.streamOf(t)?.info?.id;
    if (!id || !text.trim()) return false;
    return (await this.attempt(() => api.streamSend(id, text))) !== undefined;
  }

  async send(cur: Tab) {
    if (streamKind(cur.method, cur.url)) return this.toggleStream(cur);
    if (cur.sending || !cur.url.trim()) return;
    const ticket = `${cur.id}-${Date.now()}`;
    cur.sending = true;
    cur.preview = false;
    cur.sentAt = Date.now();
    cur.ticket = ticket;
    try {
      const outcome = await api.sendRequest(cur.path, toRequest(cur), ticket);
      const tab = this.tabs.find((x) => x.id === cur.id);
      if (tab && tab.ticket === ticket) {
        tab.outcome = outcome;
        tab.sending = false;
      }
    } catch (e) {
      const tab = this.tabs.find((x) => x.id === cur.id);
      if (tab && tab.ticket === ticket) tab.sending = false;
      if (String(e) === "cancelada") this.toast("info", t("Envio cancelado"));
      else this.toast("error", String(e));
    } finally {
      this.refreshVars(true);
    }
  }

  cancel(t: Tab) {
    if (t.ticket) api.cancelRequest(t.ticket);
  }

  /** Recarrega as variáveis da aba ativa (quando muda aba, ambiente ou arquivo). */
  async refreshVars(force = false) {
    if (!this.workspace) {
      this.vars = [];
      return;
    }
    const path = this.activeTab?.path ?? null;
    const key = `${path}|${this.activeEnv}|${this.envVersion}`;
    if (!force && key === this.varsKey) return;
    this.varsKey = key;
    this.vars = await api.variables(path).catch(() => []);
  }

  /** Depois de renomear: corrige caminhos das abas abertas. */
  movePaths(from: string, to: string) {
    for (const t of this.tabs) {
      if (!t.path) continue;
      if (t.path === from) t.path = to;
      else if (t.path.startsWith(from + "/")) t.path = to + t.path.slice(from.length);
    }
  }

  /** Apaga (lixeira) com "Desfazer" no aviso. */
  async deleteItem(path: string, name: string) {
    const id = await this.attempt(() => api.deleteItem(path));
    if (id === undefined) return;
    this.toast("info", t("\"{nome}\" foi para a lixeira", { nome: name }), {
      label: t("Desfazer"),
      run: async () => {
        const back = await this.attempt(() => api.restoreItem(id));
        if (back && back.endsWith(".yaml")) await this.openRequest(back);
      },
    });
  }

  async moveItem(path: string, folder: string) {
    const to = await this.attempt(() => api.moveItem(path, folder));
    if (to && to !== path) this.movePaths(path, to);
  }

  async duplicateItem(path: string) {
    const to = await this.attempt(() => api.duplicateItem(path));
    if (to && to.endsWith(".yaml")) await this.openRequest(to);
  }

  async renameItem(path: string, current: string) {
    const name = await this.ask(t("Novo nome"), current, t("Renomear"));
    if (!name || name === current) return;
    const to = await this.attempt(() => api.renameItem(path, name));
    if (to) {
      this.movePaths(path, to);
      for (const t of this.tabs) if (t.path === to) t.name = name;
    }
  }

  async newFolderIn(parent: string) {
    const name = await this.ask(t("Nome da pasta"), "", t("Criar"));
    if (name) await this.attempt(() => api.createFolder(parent, name));
  }

  async createRequestIn(folder: string) {
    const path = await this.attempt(() =>
      api.createRequest(folder, { name: t("Nova requisição"), method: "GET", url: "{{base_url}}/", headers: {} }),
    );
    if (path) await this.openRequest(path);
  }

  /** Importa um arquivo (ou pasta do Bruno) em `into` e avisa o que veio. */
  async importInto(file: string, into = ""): Promise<ImportReport | undefined> {
    // Exportação completa do Postman: vira um workspace por workspace do Postman.
    if (await api.isPostmanExport(file).catch(() => false)) return this.importPostmanExport(file);
    const r = await this.attempt(() => api.importFile(file, into));
    if (!r) return undefined;
    const fmt: Record<string, string> = {
      collection: "Postman",
      environment: "Postman",
      openapi: "OpenAPI",
      insomnia: "Insomnia",
      bruno: "Bruno",
      har: "HAR",
    };
    if (r.kind === "dump")
      this.toast(
        "ok",
        t("Postman: {c} collections, {e} ambientes, {requisicoes} requisições", { c: r.collections, e: r.environments, requisicoes: r.requests }) +
          (r.warnings.length ? " · " + t("{n} aviso(s) nos Ajustes", { n: r.warnings.length }) : ""),
      );
    else if (r.kind === "environment") this.toast("ok", t("Ambiente \"{nome}\" importado: {n} variáveis", { nome: r.target, n: r.variables }));
    else
      this.toast(
        "ok",
        t("{formato}: {requisicoes} requisições em {pastas} pastas", { formato: fmt[r.kind] ?? r.kind, requisicoes: r.requests, pastas: r.folders }) +
          (r.warnings.length ? " · " + t("{n} aviso(s) nos Ajustes", { n: r.warnings.length }) : ""),
      );
    this.lastImport = r;
    return r;
  }

  /** Exportação do Postman (zip ou pasta): cria os workspaces na pasta do Raven e abre o maior. */
  async importPostmanExport(file: string): Promise<ImportReport | undefined> {
    const out = await this.attempt(() => api.importPostmanExport(file));
    if (!out?.length) return undefined;
    const avisos = out.reduce((n, w) => n + w.report.warnings.length, 0);
    const nomes = out.map((w) => w.name).join(", ");
    this.toast(
      "ok",
      (out.length === 1
        ? t("Postman importado no workspace {nomes}", { nomes })
        : t("Postman importado em {n} workspaces: {nomes}", { n: out.length, nomes })) +
        (avisos ? " · " + t("{n} aviso(s) nos Ajustes", { n: avisos }) : ""),
    );
    this.lastImport = out[0].report;
    return out[0].report;
  }

  /** Cria um workspace com esse nome na pasta do Raven e abre. */
  async newWorkspace(name: string) {
    await this.attempt(() => api.newWorkspace(name), t("Workspace criado"));
  }

  /** Grava o OpenAPI de uma pasta (pergunta onde). */
  async exportOpenapi(target: string) {
    const base = (target.split("/").pop() || this.workspace?.name || "api").replace(/[^\w.-]+/g, "-");
    const file = await saveDialog({
      title: t("Exportar OpenAPI"),
      defaultPath: `${base}.openapi.yaml`,
      filters: [{ name: "OpenAPI (YAML)", extensions: ["yaml", "yml"] }],
    });
    if (!file) return;
    const warnings = await this.attempt(() => api.exportOpenapi(target, file));
    if (warnings === undefined) return;
    this.toast(warnings.length ? "info" : "ok", warnings.length ? t("OpenAPI salvo, com avisos: {avisos}", { avisos: warnings.join("; ") }) : t("OpenAPI salvo em {arquivo}", { arquivo: file }));
  }

  async runTarget(target: string, environment: string | null = null, options: RunOptions | null = null, dataFile: string | null = null) {
    this.view = "runner";
    await this.attempt(() => api.runCollection(target, environment, options, dataFile));
  }
}

export const store = new Store();
