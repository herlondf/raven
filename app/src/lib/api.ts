// Chamadas aos commands do Tauri (app/src-tauri/src/lib.rs).

import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type * as T from "./types";
import { i18n, t } from "./i18n.svelte";

export const api = {
  appState: () => invoke<T.AppSnapshot>("app_state"),
  systemAccent: () => invoke<string | null>("system_accent"),
  setMenu: (menus: { label: string; items: { id?: string; label?: string; enabled?: boolean }[] }[], visible: boolean, dark: boolean) =>
    invoke<void>("set_menu", { menus, visible, dark }),
  ravenHome: () => invoke<T.RavenHome>("raven_home"),
  setRavenHome: (path: string | null) => invoke<T.RavenHome>("set_raven_home", { path }),
  newWorkspace: (name: string) => invoke<T.WorkspaceInfo>("new_workspace", { name }),
  isPostmanExport: (path: string) => invoke<boolean>("is_postman_export", { path }),
  importPostmanExport: (path: string) => invoke<T.ImportedWorkspace[]>("import_postman_export", { path }),
  quit: () => invoke<void>("quit"),
  openSite: () => invoke<void>("open_site"),
  setMcp: (enabled: boolean, port: number, newToken = false) =>
    invoke<T.McpInfo>("set_mcp", { enabled, port, newToken }),
  setRecording: (enabled: boolean) => invoke<void>("set_recording", { enabled }),

  openWorkspace: (path: string) => invoke<T.WorkspaceInfo>("open_workspace", { path }),
  createWorkspace: (path: string, name: string) =>
    invoke<T.WorkspaceInfo>("create_workspace", { path, name }),
  closeWorkspace: () => invoke<void>("close_workspace"),
  forgetWorkspace: (path: string) => invoke<string[]>("forget_workspace", { path }),

  tree: () => invoke<T.TreeNode[]>("tree"),
  readRequest: (path: string) => invoke<T.Request>("read_request", { path }),
  saveRequest: (path: string, request: T.Request) => invoke<void>("save_request", { path, request }),
  createRequest: (folder: string, request: T.Request) =>
    invoke<string>("create_request", { folder, request }),
  createFolder: (parent: string, name: string) => invoke<string>("create_folder", { parent, name }),
  renameItem: (path: string, name: string) => invoke<string>("rename_item", { path, name }),
  /** Vai para a lixeira; devolve o id para `restoreItem`. */
  deleteItem: (path: string) => invoke<string>("delete_item", { path }),
  restoreItem: (trashId: string) => invoke<string>("restore_item", { trashId }),
  moveItem: (path: string, folder: string) => invoke<string>("move_item", { path, folder }),
  duplicateItem: (path: string) => invoke<string>("duplicate_item", { path }),
  folderConfig: (path: string) => invoke<T.FolderConfig>("folder_config", { path }),
  saveFolderConfig: (path: string, config: T.FolderConfig) =>
    invoke<void>("save_folder_config", { path, config }),
  importPostman: (file: string, into: string) => invoke<T.ImportReport>("import_postman", { file, into }),
  importFile: (file: string, into: string) => invoke<T.ImportReport>("import_file", { file, into }),
  exportOpenapi: (target: string, file: string) => invoke<string[]>("export_openapi", { target, file }),
  saveExample: (path: string, example: T.Example) => invoke<T.Request>("save_example", { path, example }),

  listEnvironments: () => invoke<string[]>("list_environments"),
  readEnvironment: (name: string) => invoke<T.Environment>("read_environment", { name }),
  saveEnvironment: (environment: T.Environment) => invoke<void>("save_environment", { environment }),
  deleteEnvironment: (name: string) => invoke<void>("delete_environment", { name }),
  setActiveEnvironment: (name: string | null) => invoke<void>("set_active_environment", { name }),

  sendRequest: (path: string | null, request: T.Request, ticket?: string) =>
    invoke<T.SendOutcome>("send_request", { path, request, ticket }),
  cookies: () => invoke<T.Cookie[]>("cookies"),
  deleteCookies: (domain: string | null, name: string | null) => invoke<number>("delete_cookies", { domain, name }),
  networkConfig: () => invoke<T.NetworkConfig>("network_config"),
  setNetworkConfig: (network: T.NetworkConfig) => invoke<void>("set_network_config", { network }),
  renderMarkdown: (text: string) => invoke<string>("render_markdown", { text }),
  docsPage: (target: string) => invoke<T.DocsPage>("docs_page", { target }),
  exportDocs: (target: string, file: string) => invoke<void>("export_docs", { target, file }),
  aiSettings: () => invoke<T.AiSettings>("ai_settings"),
  saveAiSettings: (settings: T.AiSettings) => invoke<void>("save_ai_settings", { settings }),
  /** Lista os modelos e diz para onde vão os dados; não manda nada do workspace. */
  aiTest: (settings: T.AiSettings) => invoke<T.AiTestResult>("ai_test", { settings }),
  assistantSend: (text: string, attach: T.AssistantAttach) =>
    invoke<void>("assistant_send", { text, attach, lang: i18n.lang }),
  assistantDecide: (id: string, approve: boolean) => invoke<void>("assistant_decide", { id, approve, lang: i18n.lang }),
  cloudState: () => invoke<T.CloudState>("cloud_state"),
  cloudSignIn: () => invoke<void>("cloud_sign_in"),
  cloudCancelSignIn: () => invoke<void>("cloud_cancel_sign_in"),
  /** `erase` também apaga o arquivo sincronizado no Drive. */
  cloudSignOut: (erase: boolean) => invoke<void>("cloud_sign_out", { erase }),
  cloudSyncNow: () => invoke<void>("cloud_sync_now"),
  cloudSetPassword: (password: string) => invoke<void>("cloud_set_password", { password }),
  cloudUnlock: (password: string) => invoke<void>("cloud_unlock", { password }),
  cloudOptions: (secrets: boolean, off: T.CloudSection[]) => invoke<T.CloudState>("cloud_options", { secrets, off }),
  /** A tela manda a aparência (tema, idioma…) para entrar na sincronização. */
  cloudPutAppearance: (data: unknown) => invoke<void>("cloud_put_appearance", { data }),
  suggestions: () => invoke<T.Suggestion[]>("suggestions"),
  assistantUndo: (id: string) => invoke<void>("assistant_undo", { id }),
  assistantCancel: () => invoke<void>("assistant_cancel"),
  assistantReset: () => invoke<void>("assistant_reset"),
  gitStatus: () => invoke<T.GitStatus>("git_status"),
  gitDiff: (file: string) => invoke<T.DiffLine[]>("git_diff", { file }),
  gitCommit: (message: string, files: string[]) => invoke<string>("git_commit", { message, files }),
  gitInit: () => invoke<void>("git_init"),
  compareHistory: (a: number, b: number, sortKeys: boolean) => invoke<T.Comparison>("compare_history", { a, b, sortKeys }),
  compareEnvironments: (path: string | null, request: T.Request, envA: string, envB: string, sortKeys: boolean) =>
    invoke<T.Comparison>("compare_environments", { path, request, envA, envB, sortKeys }),
  streamOpen: (path: string | null, request: T.Request) => invoke<T.StreamInfo>("stream_open", { path, request }),
  streamSend: (id: string, text: string) => invoke<string>("stream_send", { id, text }),
  streamClose: (id: string) => invoke<boolean>("stream_close", { id }),
  graphqlSchema: (path: string | null, request: T.Request) =>
    invoke<Record<string, unknown>>("graphql_schema", { path, request }),
  parseCurl: (curl: string) => invoke<T.Request>("parse_curl", { curl }),
  generateCode: (path: string | null, request: T.Request, lang: string) =>
    invoke<string>("generate_code", { path, request, lang }),
  inheritedAuth: (path: string) => invoke<{ auth: T.Auth; from: string } | null>("inherited_auth", { path }),
  clearOauthTokens: () => invoke<void>("clear_oauth_tokens"),
  saveFile: (path: string, text: string | null, base64: string | null) =>
    invoke<void>("save_file", { path, text, base64 }),
  cancelRequest: (ticket: string) => invoke<void>("cancel_request", { ticket }),
  variables: (path: string | null) => invoke<T.VarInfo[]>("variables", { path }),
  runCollection: (target: string, environment: string | null, options: T.RunOptions | null = null, dataFile: string | null = null) =>
    invoke<T.RunReport>("run_collection", { target, environment, options, dataFile }),
  loadRunData: (path: string) => invoke<Record<string, string>[]>("load_run_data", { path }),
  exportRun: (path: string, format: "junit" | "html" | "json") => invoke<void>("export_run", { path, format }),

  mockStatus: () => invoke<T.MockStatus>("mock_status"),
  startMock: (port: number | null) => invoke<T.MockStatus>("start_mock", { port }),
  stopMock: () => invoke<T.MockStatus>("stop_mock"),
  webhookStatus: () => invoke<T.WebhookStatus>("webhook_status"),
  startWebhook: (port: number | null) => invoke<T.WebhookStatus>("start_webhook", { port }),
  stopWebhook: () => invoke<T.WebhookStatus>("stop_webhook"),
  webhookEvents: () => invoke<T.WebhookEvent[]>("webhook_events"),
  clearWebhookEvents: () => invoke<void>("clear_webhook_events"),
  monitors: () => invoke<T.MonitorState[]>("monitors"),
  saveMonitor: (config: T.MonitorConfig) => invoke<T.MonitorState[]>("save_monitor", { config }),
  deleteMonitor: (name: string) => invoke<T.MonitorState[]>("delete_monitor", { name }),
  runMonitor: (name: string) => invoke<T.MonitorResult>("run_monitor", { name }),

  history: (limit = 200) => invoke<T.HistoryEntry[]>("history", { limit }),
  historyItem: (id: number) => invoke<T.SendOutcome>("history_item", { id }),
  clearHistory: () => invoke<void>("clear_history"),

  // Atualização pelo app (src-tauri/src/update.rs).
  checkUpdate: (auto: boolean) => invoke<T.UpdateCheck | null>("check_update", { auto }),
  installUpdate: () => invoke<"quit" | "restart">("install_update"),
  cancelUpdate: () => invoke<void>("cancel_update"),
  restartAfterUpdate: () => invoke<void>("restart_after_update"),
  openReleasePage: (url: string) => invoke<void>("open_release_page", { url }),
};

export async function pickFolder(title: string): Promise<string | null> {
  const picked = await open({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}

export async function pickJson(title: string): Promise<string | null> {
  const picked = await open({
    multiple: false,
    directory: false,
    title,
    filters: [{ name: "JSON", extensions: ["json"] }],
  });
  return typeof picked === "string" ? picked : null;
}

/** Arquivo para importar (Postman, inclusive o zip da exportação completa, OpenAPI, Insomnia, HAR). */
export async function pickImport(title: string): Promise<string | null> {
  const picked = await open({
    multiple: false,
    directory: false,
    title,
    filters: [
      { name: "Postman, OpenAPI, Insomnia, HAR", extensions: ["json", "yaml", "yml", "har", "zip"] },
      { name: t("Todos"), extensions: ["*"] },
    ],
  });
  return typeof picked === "string" ? picked : null;
}

export async function pickAnyFile(title: string): Promise<string | null> {
  const picked = await open({ multiple: false, directory: false, title });
  return typeof picked === "string" ? picked : null;
}

export { save as saveDialog };
