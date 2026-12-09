// Ações de workspace usadas na tela inicial e no assistente de primeira execução.
import { pickFolder, pickImport } from "./api";
import { baseName } from "./format";
import { t } from "./i18n.svelte";
import { createSample } from "./sample";
import { store } from "./store.svelte";

export async function open() {
  const dir = await pickFolder(t("Abrir workspace (pasta com raven.yaml)"));
  if (dir) await store.openWorkspace(dir);
}

/** Pede a pasta e o nome e cria o workspace. Devolve se deu certo. */
export async function newWorkspace(title: string, suggested?: string): Promise<boolean> {
  const dir = await pickFolder(title);
  if (!dir) return false;
  const name = await store.ask(t("Nome do workspace"), suggested ?? baseName(dir), t("Criar"));
  if (!name) return false;
  await store.createWorkspace(dir, name);
  return !!store.workspace;
}

export async function create() {
  await newWorkspace(t("Pasta do novo workspace"));
}

export async function importAny() {
  const file = await pickImport(t("Importar: Postman, OpenAPI, Insomnia ou HAR"));
  if (!file) return;
  const name = baseName(file).replace(/\.(postman_collection|postman_environment|openapi|swagger)?\.(json|ya?ml|har|zip)$/i, "");
  if (!(await newWorkspace(t("Pasta do workspace que vai receber a importação"), name))) return;
  await store.importInto(file);
}

export async function sample() {
  if (!(await newWorkspace(t("Pasta para o workspace de exemplo"), t("Exemplo")))) return;
  await store.attempt(async () => {
    const env = await createSample();
    await store.setEnvironment(env);
  }, t("Workspace de exemplo pronto. Abra “Listar posts” e envie."));
}

