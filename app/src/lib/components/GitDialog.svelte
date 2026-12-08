<script lang="ts">
  // Mudanças do workspace no git: escolher arquivos, ver o diff do YAML e commitar.
  import Icon from "./Icon.svelte";
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { t, tn } from "$lib/i18n.svelte";
  import type { DiffLine, GitFile } from "$lib/types";

  const LETTER: Record<string, string> = { modified: "M", added: "A", deleted: "D", renamed: "R", untracked: "U" };
  // Rótulos em português; traduzidos com t() na hora de mostrar.
  const LABEL: Record<string, string> = { modified: "alterado", added: "novo", deleted: "apagado", renamed: "renomeado", untracked: "novo" };

  const files = $derived(store.git?.files ?? []);
  let picked = $state<Set<string>>(new Set());
  let selected = $state<string | null>(null);
  let diff = $state<DiffLine[]>([]);
  let message = $state("");
  let error = $state("");
  let done = $state("");
  let busy = $state(false);

  // Ao abrir (ou quando a lista muda), marca tudo e mostra o primeiro.
  let seen = "";
  $effect(() => {
    if (!store.gitOpen) {
      seen = "";
      return;
    }
    const key = files.map((f) => f.path).join("\n");
    if (key === seen) return;
    seen = key;
    picked = new Set(files.map((f) => f.path));
    if (!selected || !files.some((f) => f.path === selected)) selected = files[0]?.path ?? null;
  });

  $effect(() => {
    const f = selected;
    if (!store.gitOpen || !f) return void (diff = []);
    void store.git;
    api.gitDiff(f).then(
      (d) => (diff = d),
      () => (diff = []),
    );
  });

  /** Nome bonito: tira "collections/" e ".yaml". */
  function pretty(p: string) {
    return p.replace(/^collections\//, "").replace(/\.ya?ml$/, "");
  }

  function toggle(f: GitFile) {
    const s = new Set(picked);
    if (s.has(f.path)) s.delete(f.path);
    else s.add(f.path);
    picked = s;
  }

  const allPicked = $derived(files.length > 0 && files.every((f) => picked.has(f.path)));

  async function commit() {
    if (!message.trim() || !picked.size) return;
    busy = true;
    error = "";
    try {
      // Tudo marcado: commita o workspace inteiro (pega também apagados e renomeados).
      // Renomeado leva junto o caminho antigo (senão o apagado fica para trás).
      const list = allPicked ? [] : files.filter((f) => picked.has(f.path)).flatMap((f) => (f.from ? [f.path, f.from] : [f.path]));
      const hash = await api.gitCommit(message.trim(), list);
      done = t("Commit {hash} feito.", { hash });
      message = "";
      store.refreshGit();
      setTimeout(() => (done = ""), 3000);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const added = $derived(diff.filter((l) => l.op === "add").length);
  const removed = $derived(diff.filter((l) => l.op === "del").length);

  let dialog = $state<HTMLDivElement | null>(null);
  let back: HTMLElement | null = null;
  $effect(() => {
    if (!store.gitOpen || !dialog) return;
    back = document.activeElement as HTMLElement | null;
    dialog.querySelector<HTMLElement>("textarea")?.focus();
    return () => back?.focus();
  });

  function trap(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
      return;
    }
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      commit();
      return;
    }
    if (e.key !== "Tab" || !dialog) return;
    const items = [...dialog.querySelectorAll<HTMLElement>("button:not([disabled]), input, textarea")];
    if (!items.length) return;
    const i = items.indexOf(document.activeElement as HTMLElement);
    const next = e.shiftKey ? (i <= 0 ? items.length - 1 : i - 1) : i === items.length - 1 ? 0 : i + 1;
    items[next].focus();
    e.preventDefault();
  }

  function close() {
    store.gitOpen = false;
    error = "";
  }
</script>

{#if store.gitOpen && store.git}
  {@const g = store.git}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={close}>
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="dialog" role="dialog" tabindex="-1" aria-modal="true" aria-label={t("Mudanças no git")} bind:this={dialog} onkeydown={trap} onclick={(e) => e.stopPropagation()} data-testid="git-dialog">
      <header>
        <Icon name="git" size={18} />
        <h3>{t("Mudanças")}</h3>
        {#if g.branch}<span class="branch mono">{g.branch}</span>{/if}
        {#if g.ahead}<span class="sub" title={t("Commits a mandar (git push)")}>↑{g.ahead}</span>{/if}
        {#if g.behind}<span class="sub" title={t("Commits a receber (git pull)")}>↓{g.behind}</span>{/if}
        <span class="spacer"></span>
        <button class="icon" onclick={() => store.refreshGit()} title={t("Reler")} aria-label={t("Reler")}><Icon name="refresh" size={15} /></button>
        <button class="icon" onclick={close} aria-label={t("Fechar")}><Icon name="x" size={16} /></button>
      </header>

      <div class="body">
        <div class="left">
          {#if files.length}
            <label class="all">
              <input type="checkbox" checked={allPicked} onchange={() => (picked = allPicked ? new Set() : new Set(files.map((f) => f.path)))} />
              {tn(files.length, "{n} arquivo", "{n} arquivos")}
            </label>
            <ul class="files" data-testid="git-files">
              {#each files as f (f.path)}
                <li class:sel={selected === f.path}>
                  <input type="checkbox" checked={picked.has(f.path)} onchange={() => toggle(f)} aria-label={t("Incluir {name}", { name: pretty(f.path) })} />
                  <button class="file" onclick={() => (selected = f.path)} title={f.from ? `${f.from} → ${f.path}` : f.path}>
                    <span class="path">{pretty(f.path)}</span>
                    <span class="st {f.status}" title={t(LABEL[f.status])}>{LETTER[f.status]}</span>
                  </button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="muted small pad"><Icon name="check-circle" size={14} /> {t("Nada para commitar.")}</p>
          {/if}

          {#if g.recent.length}
            <h4>{t("Últimos commits")}</h4>
            <ul class="log">
              {#each g.recent as c (c.hash)}
                <li title="{c.author} · {c.when}"><span class="mono hash">{c.hash}</span> <span class="subj">{c.subject}</span></li>
              {/each}
            </ul>
          {/if}
        </div>

        <div class="right">
          {#if selected}
            <div class="dhead">
              <span class="mono">{selected}</span>
              <span class="spacer"></span>
              <span class="add">+{added}</span> <span class="del">−{removed}</span>
            </div>
            <div class="lines mono" data-testid="git-diff" data-sensitive>
              {#each diff as l, i (i)}
                <div class="ln {l.op}"><span class="n">{l.a ?? ""}</span><span class="n">{l.b ?? ""}</span><span class="sign">{l.op === "add" ? "+" : l.op === "del" ? "−" : ""}</span><span class="t">{l.text}</span></div>
              {/each}
            </div>
          {/if}
        </div>
      </div>

      <footer>
        <textarea bind:value={message} rows="2" placeholder={t("Mensagem do commit (Ctrl+Enter commita)")} spellcheck="false" data-testid="git-message"></textarea>
        <div class="actions">
          {#if error}<span class="err">{error}</span>{:else if done}<span class="ok"><Icon name="check" size={14} /> {done}</span>{:else}<span class="muted small">{t("Só commit local. Push fica com você.")}</span>{/if}
          <span class="spacer"></span>
          <button class="btn primary" onclick={commit} disabled={busy || !message.trim() || !picked.size} data-testid="git-commit">
            <Icon name="check" size={15} />Commit{picked.size && !allPicked ? ` (${picked.size})` : ""}
          </button>
        </div>
      </footer>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, #000 45%, transparent);
    backdrop-filter: blur(2px);
  }

  .dialog {
    width: min(1000px, calc(100vw - 48px));
    height: min(640px, calc(100vh - 64px));
    display: flex;
    flex-direction: column;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-large);
    box-shadow: var(--shadow);
    animation: pop 0.12s ease-out;
  }

  @keyframes pop {
    from {
      transform: scale(0.98);
      opacity: 0;
    }
  }

  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 14px 10px;
    border-bottom: 1px solid var(--border);
  }

  h3 {
    margin: 0;
    font-size: 15px;
  }

  h4 {
    margin: 14px 12px 6px;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  .branch {
    font-size: 12px;
    padding: 2px 8px;
    border-radius: 99px;
    background: var(--surface);
    border: 1px solid var(--border);
  }

  .sub {
    color: var(--muted);
    font-size: 12.5px;
  }

  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 300px minmax(0, 1fr);
  }

  .left {
    border-right: 1px solid var(--border);
    overflow: auto;
    padding: 8px 0;
  }

  .all {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 12px 8px;
    font-size: 12.5px;
    color: var(--muted);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .files li {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px 0 12px;
  }

  .files li.sel {
    background: var(--accent-soft);
  }

  .file {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 4px;
    background: none;
    border: 0;
    color: inherit;
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .st {
    font: 700 11px var(--mono);
  }

  .st.modified,
  .st.renamed {
    color: var(--warn);
  }

  .st.added,
  .st.untracked {
    color: var(--ok);
  }

  .st.deleted {
    color: var(--danger);
  }

  .log li {
    padding: 3px 12px;
    font-size: 12.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .hash {
    color: var(--accent);
    font-size: 11.5px;
  }

  .right {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .dhead {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 14px;
    font-size: 12.5px;
    border-bottom: 1px solid var(--border);
    font-variant-numeric: tabular-nums;
  }

  .add,
  .ok {
    color: var(--ok);
  }

  .del {
    color: var(--danger);
  }

  .lines {
    flex: 1;
    overflow: auto;
    font-size: 12.5px;
    line-height: 1.55;
    padding: 6px 0 12px;
  }

  .ln {
    display: grid;
    grid-template-columns: 40px 40px 18px minmax(0, 1fr);
    padding-right: 14px;
  }

  .ln .n {
    color: var(--muted);
    text-align: right;
    padding-right: 8px;
    user-select: none;
    opacity: 0.7;
  }

  .ln .sign {
    text-align: center;
    font-weight: 700;
  }

  .ln .t {
    white-space: pre-wrap;
    word-break: break-word;
  }

  .ln.add {
    background: color-mix(in srgb, var(--ok) 13%, transparent);
  }

  .ln.add .sign {
    color: var(--ok);
  }

  .ln.del {
    background: color-mix(in srgb, var(--danger) 13%, transparent);
  }

  .ln.del .sign {
    color: var(--danger);
  }

  footer {
    border-top: 1px solid var(--border);
    padding: 10px 14px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  textarea {
    resize: none;
    width: 100%;
    box-sizing: border-box;
    padding: 8px 10px;
    font: inherit;
    font-size: 13px;
    color: inherit;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  textarea:focus {
    outline: none;
    border-color: var(--accent);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .err {
    color: var(--danger);
    font-size: 12.5px;
  }

  .ok {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12.5px;
  }

  .small {
    font-size: 12.5px;
  }

  .pad {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 12px;
    margin: 0;
  }
</style>
