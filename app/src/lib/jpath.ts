// Filtro de JSON da resposta: um pedaço de JSONPath e de jq que cobre o dia a dia.
//   $.data.items[0].name   .data.items[].id   items[*].tags   $..id   length
// Devolve os valores encontrados (vários quando há [*], [] ou ..).

import { t } from "./i18n.svelte";

type Step = { kind: "key"; key: string } | { kind: "index"; i: number } | { kind: "all" } | { kind: "deep"; key: string } | { kind: "length" };

export function parsePath(expr: string): Step[] {
  let s = expr.trim().replace(/^\$/, "").replace(/\s*\|\s*length$/, ".length");
  const steps: Step[] = [];
  while (s.length) {
    let m: RegExpMatchArray | null;
    if ((m = s.match(/^\.\.([A-Za-z_$][\w$-]*)/))) steps.push({ kind: "deep", key: m[1] });
    else if ((m = s.match(/^\.?length$/))) steps.push({ kind: "length" });
    else if ((m = s.match(/^\.?\[\s*(\*)?\s*\]/))) steps.push({ kind: "all" });
    else if ((m = s.match(/^\.?\[\s*(-?\d+)\s*\]/))) steps.push({ kind: "index", i: Number(m[1]) });
    else if ((m = s.match(/^\.?\[\s*["']([^"']*)["']\s*\]/))) steps.push({ kind: "key", key: m[1] });
    else if ((m = s.match(/^\.\*/))) steps.push({ kind: "all" });
    else if ((m = s.match(/^\.?([^.[\s]+)/))) steps.push({ kind: "key", key: m[1] });
    else throw new Error(t("não entendi \"{s}\"", { s }));
    s = s.slice(m[0].length);
  }
  return steps;
}

function deep(v: unknown, key: string, out: unknown[]) {
  if (Array.isArray(v)) v.forEach((x) => deep(x, key, out));
  else if (v && typeof v === "object") {
    for (const [k, x] of Object.entries(v)) {
      if (k === key) out.push(x);
      deep(x, key, out);
    }
  }
}

/** Aplica o filtro. `multi` diz se o resultado é uma lista de achados. */
export function queryJson(root: unknown, expr: string): { values: unknown[]; multi: boolean } {
  let cur: unknown[] = [root];
  let multi = false;
  for (const st of parsePath(expr)) {
    const next: unknown[] = [];
    for (const v of cur) {
      if (st.kind === "key") {
        if (v && typeof v === "object" && !Array.isArray(v) && st.key in v) next.push((v as Record<string, unknown>)[st.key]);
      } else if (st.kind === "index") {
        if (Array.isArray(v)) {
          const x = v[st.i < 0 ? v.length + st.i : st.i];
          if (x !== undefined) next.push(x);
        }
      } else if (st.kind === "all") {
        multi = true;
        if (Array.isArray(v)) next.push(...v);
        else if (v && typeof v === "object") next.push(...Object.values(v));
      } else if (st.kind === "deep") {
        multi = true;
        deep(v, st.key, next);
      } else if (st.kind === "length") {
        if (Array.isArray(v) || typeof v === "string") next.push(v.length);
        else if (v && typeof v === "object") next.push(Object.keys(v).length);
      }
    }
    cur = next;
  }
  return { values: cur, multi };
}

/** Caminho JSONPath de uma chave/índice, para copiar e usar no filtro. */
export function pathOf(parts: (string | number)[]): string {
  return (
    "$" +
    parts
      .map((p) => (typeof p === "number" ? `[${p}]` : /^[A-Za-z_$][\w$]*$/.test(p) ? `.${p}` : `["${p}"]`))
      .join("")
  );
}

/** Expressão para usar no script: res.json().data[0].name */
export function scriptPathOf(parts: (string | number)[]): string {
  return (
    "res.json()" +
    parts.map((p) => (typeof p === "number" ? `[${p}]` : /^[A-Za-z_$][\w$]*$/.test(p) ? `.${p}` : `["${p}"]`)).join("")
  );
}
