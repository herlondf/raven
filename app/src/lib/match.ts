// Busca aproximada (letras na ordem, sem acento e sem caixa), com as posições
// encontradas para destacar. Usada na árvore e na paleta de comandos.

import type { TreeNode } from "./types";

export function norm(s: string): string {
  return s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

export interface Match {
  score: number;
  hits: number[];
}

/** `null` se não casa. Pontua mais trecho contínuo e início de palavra. */
export function fuzzy(text: string, query: string): Match | null {
  const q = norm(query.trim());
  if (!q) return { score: 0, hits: [] };
  const t = norm(text);
  // Trecho contínuo ganha sempre.
  const at = t.indexOf(q);
  if (at >= 0) {
    const wordStart = at === 0 || /[\s/_\-.]/.test(t[at - 1]);
    return {
      score: 1000 - at + (wordStart ? 200 : 0) - t.length / 100,
      hits: [...Array(q.length).keys()].map((i) => at + i),
    };
  }
  const hits: number[] = [];
  let score = 0;
  let prev = -2;
  for (let i = 0, j = 0; i < t.length && j < q.length; i++) {
    if (t[i] !== q[j]) continue;
    hits.push(i);
    score += i === prev + 1 ? 8 : 1;
    if (i === 0 || /[\s/_\-.]/.test(t[i - 1])) score += 6;
    prev = i;
    j++;
  }
  return hits.length === q.length ? { score: score - t.length / 100, hits } : null;
}

/** Árvore só com as requisições que casam (e as pastas que as contêm). */
export function filterTree(nodes: TreeNode[], query: string): TreeNode[] {
  if (!query.trim()) return nodes;
  const out: TreeNode[] = [];
  for (const n of nodes) {
    if (n.kind === "folder") {
      if (norm(n.name).includes(norm(query.trim()))) {
        out.push(n);
        continue;
      }
      const children = filterTree(n.children, query);
      if (children.length) out.push({ ...n, children });
    } else if (fuzzy(`${n.method} ${n.name}`, query) || fuzzy(n.path, query)) {
      out.push(n);
    }
  }
  return out;
}

export function countRequests(n: TreeNode): number {
  return n.kind === "request" ? 1 : n.children.reduce((a, c) => a + countRequests(c), 0);
}

export function allRequests(nodes: TreeNode[], parent = ""): { name: string; method: string; path: string; folder: string }[] {
  return nodes.flatMap((n) =>
    n.kind === "request"
      ? [{ name: n.name, method: n.method, path: n.path, folder: parent }]
      : allRequests(n.children, parent ? `${parent} / ${n.name}` : n.name),
  );
}
