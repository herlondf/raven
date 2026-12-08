<script lang="ts">
  import { onMount } from "svelte";
  import { Compartment, EditorState } from "@codemirror/state";
  import type { GraphQLSchema } from "graphql";
  import { EditorView, keymap, lineNumbers, highlightActiveLine, placeholder as cmPlaceholder } from "@codemirror/view";
  import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
  import { bracketMatching, indentOnInput, syntaxHighlighting, HighlightStyle } from "@codemirror/language";
  import { tags } from "@lezer/highlight";
  import { json } from "@codemirror/lang-json";
  import { search, searchKeymap, highlightSelectionMatches, openSearchPanel } from "@codemirror/search";
  import { javascript } from "@codemirror/lang-javascript";
  import { autocompletion } from "@codemirror/autocomplete";
  import { i18n } from "$lib/i18n.svelte";

  let {
    value = $bindable(""),
    language = "text",
    testid,
    placeholder = "",
    readonly = false,
    minHeight = "160px",
    schema = null,
  }: {
    value?: string;
    language?: "json" | "javascript" | "graphql" | "text";
    /** Só GraphQL: schema para autocompletar e validar. */
    schema?: GraphQLSchema | null;
    testid: string;
    placeholder?: string;
    readonly?: boolean;
    minHeight?: string;
  } = $props();

  let host: HTMLDivElement;
  let view: EditorView | undefined;
  const langSlot = new Compartment();
  // cm6-graphql é carregado só quando precisa.
  let gql = $state<typeof import("cm6-graphql") | null>(null);

  /** Abre a busca (Ctrl+F dentro do editor faz o mesmo). */
  export function openSearch() {
    if (view) openSearchPanel(view);
  }

  const highlight = HighlightStyle.define([
    { tag: tags.keyword, color: "var(--syn-keyword)" },
    { tag: [tags.string, tags.special(tags.string)], color: "var(--syn-string)" },
    { tag: [tags.number, tags.bool, tags.null], color: "var(--syn-number)" },
    { tag: tags.propertyName, color: "var(--syn-property)" },
    { tag: [tags.variableName, tags.definition(tags.variableName)], color: "var(--syn-function)" },
    { tag: [tags.typeName, tags.className], color: "var(--syn-number)" },
    { tag: tags.attributeName, color: "var(--syn-property)" },
    { tag: [tags.comment, tags.lineComment, tags.blockComment], color: "var(--muted)", fontStyle: "italic" },
    { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: "var(--syn-function)" },
  ]);

  const theme = EditorView.theme({
    "&": { height: "100%", backgroundColor: "var(--surface)", color: "var(--text)" },
    "&.cm-focused": { outline: "none" },
    ".cm-content": { fontFamily: "var(--mono)", fontSize: "13px", caretColor: "var(--text)" },
    ".cm-gutters": { backgroundColor: "var(--surface)", color: "var(--muted)", border: "none" },
    ".cm-activeLine": { backgroundColor: "var(--surface-2)" },
    ".cm-activeLineGutter": { backgroundColor: "var(--surface-2)" },
    ".cm-cursor": { borderLeftColor: "var(--text)" },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": {
      backgroundColor: "var(--selection) !important",
    },
    ".cm-placeholder": { color: "var(--muted)" },
    ".cm-panels": { backgroundColor: "var(--surface-2)", color: "var(--text)", borderColor: "var(--border)" },
    ".cm-panels-top": { borderBottom: "1px solid var(--border)" },
    ".cm-search": { fontFamily: "var(--font)", fontSize: "12.5px", padding: "6px 8px" },
    ".cm-search input, .cm-search button, .cm-search label": { fontSize: "12.5px" },
    ".cm-textfield": {
      backgroundColor: "var(--surface)",
      border: "1px solid var(--border-strong)",
      borderRadius: "4px",
      color: "var(--text)",
      padding: "2px 6px",
    },
    ".cm-button": {
      backgroundImage: "none",
      backgroundColor: "var(--surface-3)",
      border: "1px solid var(--border-strong)",
      borderRadius: "4px",
      color: "var(--text)",
    },
    ".cm-searchMatch": { backgroundColor: "color-mix(in srgb, var(--warn) 30%, transparent)" },
    ".cm-searchMatch-selected": { backgroundColor: "color-mix(in srgb, var(--warn) 60%, transparent)" },
    ".cm-selectionMatch": { backgroundColor: "var(--accent-soft)" },
    ".cm-panel.cm-search [name=close]": { color: "var(--muted)" },
    ".cm-tooltip": {
      backgroundColor: "var(--surface-2)",
      border: "1px solid var(--border-strong)",
      borderRadius: "6px",
      color: "var(--text)",
      boxShadow: "var(--shadow)",
    },
    ".cm-tooltip-autocomplete > ul": { fontFamily: "var(--mono)", fontSize: "12.5px", maxHeight: "16em" },
    ".cm-tooltip-autocomplete > ul > li[aria-selected]": { backgroundColor: "var(--accent-soft)", color: "var(--text)" },
    ".cm-completionDetail": { color: "var(--muted)", fontStyle: "normal", marginLeft: "1em" },
    ".cm-completionInfo": { padding: "6px 8px", fontFamily: "var(--font)", fontSize: "12.5px", maxWidth: "320px" },
    ".cm-diagnostic": { fontFamily: "var(--font)", fontSize: "12.5px", padding: "4px 8px" },
    ".cm-diagnostic-error": { borderLeft: "3px solid var(--danger)" },
    ".cm-diagnostic-warning": { borderLeft: "3px solid var(--warn)" },
    ".cm-lintRange-error": { backgroundImage: "none", textDecoration: "underline wavy var(--danger)", textUnderlineOffset: "3px" },
    ".cm-lintRange-warning": { backgroundImage: "none", textDecoration: "underline wavy var(--warn)", textUnderlineOffset: "3px" },
  });

  onMount(() => {
    const lang = language === "json" ? [json()] : language === "javascript" ? [javascript()] : [];
    view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: value,
        extensions: [
          lineNumbers(),
          history(),
          highlightActiveLine(),
          bracketMatching(),
          indentOnInput(),
          syntaxHighlighting(highlight),
          search({ top: true }),
          // Em inglês valem os textos originais do CodeMirror.
          i18n.lang === "pt" ? EditorState.phrases.of({
            Find: "Buscar",
            Replace: "Trocar",
            next: "próximo",
            previous: "anterior",
            all: "todos",
            "match case": "maiúsc./minúsc.",
            regexp: "regex",
            "by word": "palavra inteira",
            replace: "trocar",
            "replace all": "trocar todos",
            close: "fechar",
            "current match": "achado atual",
            "on line": "na linha",
            "Go to line": "Ir para a linha",
            go: "ir",
          }) : [],
          highlightSelectionMatches(),
          keymap.of([...searchKeymap, ...defaultKeymap, ...historyKeymap, indentWithTab]),
          EditorState.tabSize.of(2),
          EditorState.readOnly.of(readonly),
          EditorView.lineWrapping,
          cmPlaceholder(placeholder),
          theme,
          langSlot.of(lang),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) value = u.state.doc.toString();
          }),
        ],
      }),
    });
    if (language === "graphql")
      import("cm6-graphql").then((m) => {
        gql = m;
        view?.dispatch({
          effects: langSlot.reconfigure([m.graphql(schema ?? undefined), autocompletion({ icons: false })]),
        });
      });
    return () => view?.destroy();
  });

  // Schema novo (buscado depois): autocompletar e validação passam a usar.
  $effect(() => {
    const s = schema;
    if (gql && view) gql.updateSchema(view, s ?? undefined);
  });

  // Valor trocado por fora (outra aba, Formatar, IA editou o arquivo).
  $effect(() => {
    const v = value;
    if (view && v !== view.state.doc.toString()) {
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: v } });
    }
  });
</script>

<div class="cm" style:min-height={minHeight} bind:this={host} data-testid={testid}></div>

<style>
  .cm {
    flex: 1;
    min-height: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: auto;
    background: var(--surface);
  }
</style>
