// Barra de menus nativa (como a do Spider). A tela monta os menus no idioma atual e o
// Rust desenha; clicar num item volta como evento "menu" com o id. Ids da tabela de
// atalhos ($lib/keymap) executam a mesma ação da tecla; os demais estão em `+page.svelte`.

import { t } from "./i18n.svelte";

export type MenuSpec = { label: string; items: { id?: string; label?: string; enabled?: boolean }[] }[];

const SEP = {};

export function buildMenu(hasWorkspace: boolean, hasTab: boolean, menuBar: boolean): MenuSpec {
  const ws = hasWorkspace;
  const item = (id: string, label: string, enabled = true) => ({ id, label: t(label), enabled });
  return [
    {
      label: t("Arquivo"),
      items: [
        item("new-tab", "Nova requisição avulsa"),
        item("quick-open", "Abrir requisição…", ws),
        SEP,
        item("open-workspace", "Abrir workspace…"),
        item("create-workspace", "Criar workspace…"),
        item("import", "Importar…"),
        item("close-workspace", "Trocar de workspace", ws),
        SEP,
        item("save", "Salvar", hasTab),
        item("close-tab", "Fechar aba", hasTab),
        item("reopen-tab", "Reabrir aba fechada"),
        SEP,
        item("settings", "Ajustes…"),
        SEP,
        item("quit", "Sair do Raven"),
      ],
    },
    {
      label: t("Exibir"),
      items: [
        item("palette", "Paleta de comandos…"),
        item("assistant", "Assistente de IA"),
        SEP,
        item("view-requests", "Requisições", ws),
        item("view-environments", "Ambientes", ws),
        item("view-runner", "Runner", ws),
        item("view-mock", "Mock server", ws),
        item("view-webhook", "Webhooks", ws),
        item("view-monitors", "Monitors", ws),
        item("view-history", "Histórico", ws),
        SEP,
        item("zoom-in", "Aumentar o zoom"),
        item("zoom-out", "Diminuir o zoom"),
        item("zoom-reset", "Restaurar zoom"),
        SEP,
        item("toggle-menu", menuBar ? "Ocultar a barra de menus" : "Mostrar a barra de menus"),
      ],
    },
    {
      label: t("Requisição"),
      items: [
        item("send", "Enviar", hasTab),
        item("focus-url", "Ir para a URL", hasTab),
        item("code", "Gerar código…", hasTab),
        SEP,
        item("filter-tree", "Filtrar a árvore", ws),
      ],
    },
    {
      label: t("Janela"),
      items: [item("next-tab", "Próxima aba", hasTab), item("prev-tab", "Aba anterior", hasTab)],
    },
    {
      label: t("Ajuda"),
      items: [
        item("setup", "Configurar o Raven…"),
        item("shortcuts", "Atalhos de teclado"),
        item("site", "Site do Raven"),
        item("check-update", "Procurar atualizações…"),
        SEP,
        item("about", "Sobre o Raven"),
      ],
    },
  ];
}
