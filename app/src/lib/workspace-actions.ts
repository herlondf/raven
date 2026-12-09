// Ações de workspace usadas na tela inicial e no assistente de primeira execução.
import { api, pickFolder, pickImport } from "./api";
import { baseName } from "./format";
import { t } from "./i18n.svelte";
import { createSample } from "./sample";
import { store } from "./store.svelte";

/** Abre um workspace que está fora da pasta do Raven (uma pasta com raven.yaml). */
export async function open() {
  const dir = await pickFolder(t("Abrir workspace (pasta com raven.yaml)"));
  if (dir) await store.openWorkspace(dir);
}

/** Pede só o nome e cria o workspace dentro da pasta do Raven. Devolve se deu certo. */
export async function newWorkspace(suggested = ""): Promise<boolean> {
  const name = await store.ask(t("Nome do workspace"), suggested, t("Criar"), t("Fica na pasta do Raven. Dá para trocar a pasta nos Ajustes."));
  if (!name?.trim()) return false;
  await store.newWorkspace(name.trim());
  return !!store.workspace;
}

export async function create() {
  await newWorkspace();
}

/** Importa: a exportação completa do Postman vira workspaces sozinha; um arquivo solto
 *  vai para o workspace aberto ou, sem nenhum, para um novo com o nome do arquivo. */
export async function importAny() {
  const file = await pickImport(t("Importar: Postman, OpenAPI, Insomnia ou HAR"));
  if (!file) return;
  if (await api.isPostmanExport(file).catch(() => false)) {
    await store.importPostmanExport(file);
    return;
  }
  if (!store.workspace) {
    const name = baseName(file).replace(/\.(postman_collection|postman_environment|openapi|swagger)?\.(json|ya?ml|har)$/i, "");
    if (!(await newWorkspace(name))) return;
  }
  await store.importInto(file);
}

export async function sample() {
  if (!(await newWorkspace(t("Exemplo")))) return;
  await store.attempt(async () => {
    const env = await createSample();
    await store.setEnvironment(env);
  }, t("Workspace de exemplo pronto. Abra “Listar posts” e envie."));
}

