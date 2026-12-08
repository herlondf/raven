import { i18n } from "./i18n.svelte";

export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

export function formatTime(ms: number): string {
  return ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(2)} s`;
}

export function formatClock(ts: number): string {
  return new Date(ts).toLocaleTimeString(i18n.locale);
}

export function formatDateTime(ts: number): string {
  const d = new Date(ts);
  return `${d.toLocaleDateString(i18n.locale)} ${d.toLocaleTimeString(i18n.locale)}`;
}

/** Indenta JSON. Se não for JSON válido, devolve o texto como veio. */
export function prettyJson(text: string): string {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
}

export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

export function statusClass(status: number | null | undefined): string {
  const s = status ?? 0;
  if (s >= 500) return "server-error";
  if (s >= 400) return "client-error";
  if (s >= 300) return "redirect";
  if (s >= 100) return "ok";
  return "none";
}

export function methodColor(method: string): string {
  const m = method.toLowerCase();
  return ["get", "post", "put", "patch", "delete", "ws", "sse"].includes(m) ? `var(--${m})` : "var(--other)";
}

export function rowsFrom(record: Record<string, string> | undefined | null): { key: string; value: string }[] {
  return Object.entries(record ?? {}).map(([key, value]) => ({ key, value }));
}

export function recordFrom(rows: { key: string; value: string }[]): Record<string, string> {
  return Object.fromEntries(rows.filter((r) => r.key.trim()).map((r) => [r.key.trim(), r.value]));
}

/** "a/b/c.yaml" → "a/b". */
export function parentOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i < 0 ? "" : path.slice(0, i);
}
