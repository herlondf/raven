// Query string da URL como linhas editáveis, sem codificar nada (a URL pode
// ter {{variáveis}}; quem codifica é o envio).
import type { Row } from "./types";

export function splitUrl(url: string): { base: string; query: string; hash: string } {
  const h = url.indexOf("#");
  const hash = h >= 0 ? url.slice(h) : "";
  const rest = h >= 0 ? url.slice(0, h) : url;
  const q = rest.indexOf("?");
  return q >= 0 ? { base: rest.slice(0, q), query: rest.slice(q + 1), hash } : { base: rest, query: "", hash };
}

export function parseQuery(url: string): Row[] {
  const { query } = splitUrl(url);
  if (!query) return [];
  return query
    .split("&")
    .filter((p) => p !== "")
    .map((p) => {
      const i = p.indexOf("=");
      return i >= 0 ? { key: p.slice(0, i), value: p.slice(i + 1) } : { key: p, value: "" };
    });
}

export function withQuery(url: string, rows: Row[]): string {
  const { base, hash } = splitUrl(url);
  const q = rows
    .filter((r) => r.key !== "" || r.value !== "")
    .map((r) => (r.value === "" && !r.key.includes("=") ? r.key : `${r.key}=${r.value}`))
    .join("&");
  return base + (q ? `?${q}` : "") + hash;
}

/** `:id` e `{{id}}` no caminho (antes do `?`). */
export function pathParams(url: string): string[] {
  const { base } = splitUrl(url);
  const path = base.replace(/^[a-z]+:\/\/[^/]*/i, "").replace(/^\{\{[^}]+\}\}/, "");
  return [...path.matchAll(/(?:^|\/):([A-Za-z_][\w-]*)/g)].map((m) => m[1]);
}
