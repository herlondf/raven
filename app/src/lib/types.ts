// Espelha os tipos do raven-core (crates/raven-core/src).

export type PartValue = string | { file: string };

/** Resultado da procura por atualização (app/src-tauri/src/update.rs). */
export interface UpdateCheck {
  current: string;
  latest: string;
  available: boolean;
  /** Página da release. */
  url: string;
  /** Como esta cópia se atualiza: instalador do Windows, AppImage ou pela página. */
  install: "windows" | "appimage" | "manual";
}

export interface Body {
  json?: string;
  text?: string;
  form?: Record<string, string>;
  multipart?: Record<string, PartValue>;
  graphql?: { query: string; variables?: string; operation_name?: string };
  /** Arquivo enviado como bytes crus (relativo ao workspace ou absoluto). */
  binary?: string;
}

export interface Scripts {
  pre?: string;
  post?: string;
}

export interface ExampleWhen {
  params?: Record<string, string>;
  query?: Record<string, string>;
  headers?: Record<string, string>;
  body?: string;
}

export interface Example {
  name: string;
  status: number;
  headers?: Record<string, string>;
  body: string;
  when?: ExampleWhen;
  delay_ms?: number;
}

export type Auth =
  | { type: "inherit" }
  | { type: "none" }
  | { type: "bearer"; token: string }
  | { type: "basic"; username: string; password: string }
  | { type: "api_key"; key: string; value: string; in?: "header" | "query" }
  | {
      type: "oauth2";
      grant?: "client_credentials" | "password" | "authorization_code";
      token_url: string;
      client_id: string;
      client_secret?: string;
      scope?: string;
      username?: string;
      password?: string;
      auth_url?: string;
      redirect_uri?: string;
    }
  | {
      type: "awsv4";
      access_key: string;
      secret_key: string;
      region: string;
      service: string;
      session_token?: string;
    }
  | { type: "digest"; username: string; password: string }
  | {
      type: "oauth1";
      consumer_key: string;
      consumer_secret: string;
      token?: string;
      token_secret?: string;
      realm?: string;
    };

export type AuthType = Auth["type"];

export interface RequestOptions {
  timeout_ms?: number | null;
  follow_redirects?: boolean | null;
  verify_tls?: boolean | null;
  /** Headers automáticos desligados: "user-agent", "accept-encoding", "connection". */
  off_headers?: string[];
}

export interface NetworkConfig {
  proxy: string;
  verify_tls: boolean;
  ca_cert: string;
  timeout_ms: number;
  cookies: boolean;
  certificates?: ClientCert[];
}

export interface ClientCert {
  host: string;
  cert: string;
  key?: string;
}

export interface Cookie {
  name: string;
  value: string;
  domain: string;
  host_only: boolean;
  path: string;
  expires?: number;
  secure: boolean;
  http_only: boolean;
}

export interface Request {
  name: string;
  method: string;
  url: string;
  headers: Record<string, string>;
  body?: Body;
  scripts?: Scripts;
  /** Ausente: herda da pasta. */
  auth?: Auth;
  options?: RequestOptions;
  path_params?: Record<string, string>;
  examples?: Example[];
  docs?: string;
}

export interface Header {
  name: string;
  value: string;
}

export interface Response {
  status: number;
  status_text: string;
  headers: Header[];
  body: string;
  size: number;
  elapsed_ms: number;
  /** Corpo em base64 quando não é texto (imagem, PDF...). */
  body_base64?: string;
}

export interface TestResult {
  name: string;
  passed: boolean;
  error: string | null;
}

export interface SentRequest {
  method: string;
  url: string;
  headers: Record<string, string>;
  body: string | null;
}

export interface SendOutcome {
  path: string | null;
  name: string;
  environment: string | null;
  sent: SentRequest | null;
  response: Response | null;
  error: string | null;
  tests: TestResult[];
  logs: string[];
}

export type TreeNode =
  | { kind: "folder"; name: string; path: string; children: TreeNode[] }
  | { kind: "request"; name: string; method: string; path: string };

export interface WorkspaceInfo {
  root: string;
  name: string;
  environments: string[];
  active_environment: string | null;
}

export interface EnvVar {
  key: string;
  value: string;
  secret: boolean;
}

export interface Environment {
  name: string;
  variables: EnvVar[];
}

export interface FolderConfig {
  auth?: Auth | null;
  name?: string | null;
  variables?: Record<string, string>;
  headers?: Record<string, string>;
  scripts?: Scripts | null;
  docs?: string | null;
}

export interface DocsPage {
  title: string;
  html: string;
  toc: { depth: number; title: string; id: string; method?: string }[];
}

export interface RunOptions {
  iterations?: number | null;
  delay_ms?: number;
  bail?: boolean;
}

export interface RunItem {
  iteration: number;
  path: string;
  name: string;
  method: string;
  status: number | null;
  elapsed_ms: number | null;
  error: string | null;
  tests: TestResult[];
  passed: boolean;
}

export interface RunReport {
  target: string;
  environment: string | null;
  iterations: number;
  items: RunItem[];
  requests: number;
  failed_requests: number;
  tests: number;
  failed_tests: number;
  duration_ms: number;
  passed: boolean;
}

export interface MockRoute {
  method: string;
  pattern: string;
  path: string;
  examples: string[];
}

export interface MockStatus {
  running: boolean;
  port: number | null;
  url: string | null;
  routes: MockRoute[];
}

export interface MockHit {
  ts: number;
  method: string;
  path: string;
  status: number;
  matched: string | null;
  example: string | null;
}

export interface WebhookStatus {
  running: boolean;
  port: number | null;
  url: string | null;
}

export interface WebhookEvent {
  id: number;
  ts: number;
  method: string;
  path: string;
  query: string | null;
  headers: Header[];
  body: string;
  size: number;
}

export interface MonitorConfig {
  name: string;
  target: string;
  environment?: string | null;
  interval_secs: number;
  enabled: boolean;
}

export interface MonitorResult {
  monitor: string;
  ts: number;
  passed: boolean;
  requests: number;
  failed_requests: number;
  failed_tests: number;
  duration_ms: number;
  summary: string | null;
  error: string | null;
  timings?: { path: string; name: string; elapsed_ms: number | null; passed: boolean }[];
}

export interface MonitorStats {
  runs: number;
  uptime: number;
  avg_ms: number;
  p50_ms: number;
  p95_ms: number;
  requests: { path: string; name: string; runs: number; failures: number; avg_ms: number; p95_ms: number }[];
}

export interface MonitorState {
  config: MonitorConfig;
  running: boolean;
  results: MonitorResult[];
  stats: MonitorStats;
}

export type GitFileState = "modified" | "added" | "deleted" | "renamed" | "untracked";

export interface GitFile {
  path: string;
  status: GitFileState;
  staged: boolean;
  from?: string;
}

export interface GitStatus {
  available: boolean;
  repo: boolean;
  branch: string | null;
  ahead: number | null;
  behind: number | null;
  files: GitFile[];
  recent: { hash: string; subject: string; author: string; when: string }[];
}

export interface DiffLine {
  op: "same" | "add" | "del";
  a?: number;
  b?: number;
  text: string;
}

export interface CompareSide {
  label: string;
  status: number | null;
  elapsed_ms: number | null;
  size: number | null;
  error: string | null;
}

export interface Comparison {
  a: CompareSide;
  b: CompareSide;
  headers: { name: string; a: string | null; b: string | null }[];
  body: DiffLine[];
  added: number;
  removed: number;
  same: boolean;
}

export interface HistoryEntry {
  id: number;
  ts: number;
  path: string | null;
  name: string;
  method: string;
  url: string;
  status: number | null;
  elapsed_ms: number | null;
  error: string | null;
  passed: boolean;
}

export interface ImportReport {
  kind: "collection" | "environment" | "dump" | "openapi" | "insomnia" | "bruno" | "har";
  name: string;
  target: string;
  requests: number;
  folders: number;
  variables: number;
  warnings: string[];
  /** Exportação completa do Postman (zip ou pasta). */
  collections: number;
  environments: number;
}

export interface McpInfo {
  enabled: boolean;
  running: boolean;
  port: number;
  url: string | null;
  token: string;
  error: string | null;
}

export interface AppSnapshot {
  system_lang?: string | null;
  setup_disabled?: boolean;
  workspace: WorkspaceInfo | null;
  recent: string[];
  recording: boolean;
  mcp: McpInfo;
}

export type RavenEvent =
  | { type: "workspace_opened"; info: WorkspaceInfo }
  | { type: "workspace_closed" }
  | { type: "tree_changed" }
  | { type: "git_changed" }
  | { type: "oauth_login"; url: string }
  | { type: "cookies_changed" }
  | { type: "stream_message"; id: string; message: StreamMessage }
  | { type: "stream_state"; info: StreamInfo }
  | { type: "environments_changed"; name: string | null }
  | { type: "active_environment"; name: string | null }
  | { type: "open_request"; path: string }
  | { type: "request_sent"; outcome: SendOutcome }
  | { type: "run_started"; target: string; total: number }
  | { type: "run_progress"; item: RunItem; done: number; total: number }
  | { type: "run_finished"; report: RunReport }
  | { type: "mock"; status: MockStatus }
  | { type: "mock_hit"; hit: MockHit }
  | { type: "webhook"; status: WebhookStatus }
  | { type: "webhook_received"; event: WebhookEvent }
  | { type: "monitor_result"; result: MonitorResult }
  | { type: "recording_mode"; enabled: boolean };

export interface Row {
  key: string;
  value: string;
}

export type BodyMode = "none" | "json" | "text" | "form" | "multipart" | "graphql" | "binary";

/** Content-Type pela extensão do arquivo (o mesmo palpite do núcleo, nos tipos mais comuns). */
export function mimeFor(path: string): string {
  const ext = path.split(/[\\/]/).pop()?.split(".").slice(1).pop()?.toLowerCase() ?? "";
  const known: Record<string, string> = {
    json: "application/json",
    xml: "text/xml",
    txt: "text/plain",
    csv: "text/csv",
    html: "text/html",
    htm: "text/html",
    pdf: "application/pdf",
    zip: "application/zip",
    gz: "application/gzip",
    png: "image/png",
    jpg: "image/jpeg",
    jpeg: "image/jpeg",
    gif: "image/gif",
    webp: "image/webp",
    svg: "image/svg+xml",
    mp3: "audio/mpeg",
    mp4: "video/mp4",
    wav: "audio/wav",
  };
  return known[ext] ?? "application/octet-stream";
}

export const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "WS", "SSE"];

export type StreamKind = "ws" | "sse";

/** WebSocket pelo método ou pelo esquema ws://; SSE pelo método. */
export function streamKind(method: string, url: string): StreamKind | null {
  const m = method.toUpperCase();
  if (m === "WS") return "ws";
  if (m === "SSE") return "sse";
  return /^\s*wss?:\/\//i.test(url) ? "ws" : null;
}

export interface StreamInfo {
  id: string;
  kind: StreamKind;
  url: string;
  open: boolean;
  opened_at: number;
  messages: number;
}

export interface StreamMessage {
  seq: number;
  dir: "in" | "out" | "info" | "error";
  data: string;
  event?: string;
  ts: number;
}

/** Variável como a requisição a enxerga (comando `variables`). */
export interface VarInfo {
  key: string;
  value: string;
  /** "workspace", "pasta X", "ambiente dev" ou "script (vars.set)". */
  source: string;
  secret: boolean;
}

// Inteligência artificial (assistente do Raven).
export type AiProviderKind = "anthropic" | "openai" | "gemini" | "local" | "cli";
export type AiEffort = "low" | "medium" | "high";
export interface AiSettings {
  /** Desligada até o usuário ligar: nada é enviado antes disso. */
  enabled: boolean;
  provider: AiProviderKind;
  anthropic_key: string;
  anthropic_model: string;
  effort: AiEffort;
  openai_key: string;
  openai_model: string;
  gemini_key: string;
  gemini_model: string;
  local_kind: "ollama" | "openai";
  local_url: string;
  local_model: string;
  local_key: string;
  cli_command: string;
  /** Contexto máximo por pedido, em KB. */
  max_kb: number;
}
export interface AiTestResult {
  models: string[];
  /** Para onde vão os dados ("Nuvem · Anthropic", "Local · localhost"…). */
  destination: string;
}
export interface AssistantAttach {
  /** Requisição aberta (caminho e conteúdo atual, mesmo sem salvar). */
  request?: { path: string | null; request: Request };
  /** Última resposta da requisição anexada. */
  response?: SendOutcome;
}
export type AssistantEvent =
  | { type: "text"; delta: string }
  | { type: "tool"; id: string; name: string; label: string; status: "running" | "ok" | "error"; output?: string }
  | { type: "card"; id: string; name: string; label: string; reason: string; args: unknown; danger: boolean }
  | { type: "card_state"; id: string; state: "running" | "done" | "failed" | "declined"; output?: string; undo?: boolean }
  | { type: "notice"; text: string }
  | { type: "error"; message: string }
  | { type: "done" };

export interface Suggestion {
  key: string;
  kind: "no_tests" | "undefined_vars" | "monitor_failing" | "no_docs";
  count: number;
  names: string[];
  paths: string[];
}

// Conta Google e sincronização dos ajustes.
export type CloudSection = "appearance" | "ai" | "files" | "workspaces" | "secrets";
export interface CloudState {
  /** Este build tem o client do Google (login possível). */
  available: boolean;
  signed_in: boolean;
  email: string | null;
  name: string | null;
  /** Login em andamento (navegador aberto). */
  signing_in: boolean;
  syncing: boolean;
  /** Última sincronização que deu certo (ms). */
  last_sync: number | null;
  error: string | null;
  /** Os segredos sincronizados estão trancados: falta a senha neste computador. */
  needs_password: boolean;
  /** Já existe senha de sincronização (nesta conta). */
  has_password: boolean;
  /** Sincroniza os segredos (chaves de API e variáveis secretas), cifrados. */
  secrets: boolean;
  /** Partes que não sincronizam. */
  off: CloudSection[];
}

/** Pasta do Raven: onde os workspaces moram por padrão (~/Raven). */
export interface RavenHome {
  path: string;
  default: boolean;
  workspaces: { path: string; name: string }[];
}

/** Workspace criado a partir da exportação completa do Postman. */
export interface ImportedWorkspace {
  path: string;
  name: string;
  report: ImportReport;
}
