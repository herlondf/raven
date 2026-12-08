// Confere a tradução: chaves de t()/tn() sem inglês e texto solto na tela.
// Uso: node scripts/i18n-check.mjs [arquivos...]   (sem argumentos: tudo em src/)
// Sai com erro se faltar tradução de alguma chave.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const root = new URL("../src/", import.meta.url).pathname;
const walk = (d) =>
  readdirSync(d).flatMap((f) => {
    const p = join(d, f);
    return statSync(p).isDirectory() ? walk(p) : [p];
  });

// Dicionário: linhas `"chave": "valor"` ou `chave: "valor"`.
const keys = new Set();
for (const f of walk(join(root, "lib/i18n/en"))) {
  const re = /^\s*("(?:[^"\\]|\\.)*"|[A-Za-zÀ-ÿ_$][\wÀ-ÿ$]*)\s*:\s*["`]/gm;
  for (const m of readFileSync(f, "utf8").matchAll(re)) keys.add(m[1].startsWith('"') ? JSON.parse(m[1]) : m[1]);
}

const quiet = process.argv.includes("--quiet");
const args = process.argv.slice(2).filter((a) => a !== "--quiet");
const files = args.length
  ? args
  : walk(root).filter((f) => /\.(svelte|ts)$/.test(f) && !f.includes("i18n"));
const str = String.raw`"((?:[^"\\]|\\.)*)"`;
const callRe = new RegExp(String.raw`\bt\(\s*${str}|\btn\([^,]+,\s*${str}\s*,\s*${str}`, "g");
let missing = 0;
let loose = 0;
for (const f of files) {
  const src = readFileSync(f, "utf8");
  const rel = f.replace(root, "");
  for (const m of src.matchAll(callRe)) {
    for (const k of [m[1], m[2], m[3]].filter((x) => x !== undefined)) {
      const key = JSON.parse(`"${k}"`);
      if (!keys.has(key)) {
        console.log(`sem inglês  ${rel}: ${key}`);
        missing++;
      }
    }
  }
  if (!f.endsWith(".svelte")) continue;
  // Texto solto: tira script e style e procura texto e atributos com letras.
  const markup = src.replace(/<script[\s\S]*?<\/script>/g, (s) => s.replace(/[^\n]/g, " ")).replace(/<style[\s\S]*?<\/style>/g, "");
  const lines = markup.split("\n");
  lines.forEach((line, i) => {
    const hits = [];
    for (const m of line.matchAll(/>([^<>{}]*[A-Za-zÀ-ÿ]{2}[^<>{}]*)</g)) hits.push(m[1].trim());
    for (const m of line.matchAll(/\b(?:title|placeholder|aria-label|label)="([^"{]*[A-Za-zÀ-ÿ]{2}[^"{]*)"/g)) hits.push(m[1]);
    // Texto no fim da linha depois de uma tag (ex.: `<Icon .../>Salvar`).
    for (const m of line.matchAll(/\/>([^<>{}]*[A-Za-zÀ-ÿ]{2}[^<>{}]*)$/g)) hits.push(m[1].trim());
    for (const h of hits.filter((h) => h && !/^[\w.-]+$/.test(h) === false ? /[À-ÿ ]/.test(h) || /^[A-Z]/.test(h) : h)) {
      if (!quiet) console.log(`texto solto ${rel}:${i + 1}: ${h}`);
      loose++;
    }
  });
}
console.log(`\n${keys.size} chaves no dicionário · ${missing} sem inglês · ${loose} textos soltos`);
process.exit(missing ? 1 : 0);
