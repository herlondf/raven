// Workspace de exemplo: uma API pública (JSONPlaceholder) com ambiente,
// pasta, testes, variável capturada no pós-script e variável dinâmica.
// Os nomes saem no idioma da tela na hora de criar (por isso ficam numa função).
import { api } from "./api";
import { t } from "./i18n.svelte";
import type { Request } from "./types";

/** Nome de teste dentro do script, como literal de string JS. */
const q = (s: string) => JSON.stringify(t(s));

function posts(): Request[] {
  return [
    {
      name: t("Listar posts"),
      method: "GET",
      url: "{{base_url}}/posts?_limit=5",
      headers: { Accept: "application/json" },
      scripts: {
        post: [
          'test("status 200", () => expect(res.status).toBe(200));',
          `test(${q("veio uma lista")}, () => expect(res.json().length).toBeGreaterThan(0));`,
          `// ${t("Guarda o id do primeiro post para as próximas requisições.")}`,
          'vars.set("post_id", res.json()[0].id);',
        ].join("\n"),
      },
    },
    {
      name: t("Buscar post"),
      method: "GET",
      url: "{{base_url}}/posts/{{post_id}}",
      headers: { Accept: "application/json" },
      scripts: { post: `test(${q("tem título")}, () => expect(typeof res.json().title).toBe("string"));` },
    },
    {
      name: t("Criar post"),
      method: "POST",
      url: "{{base_url}}/posts",
      headers: { "Content-Type": "application/json", "X-Request-Id": "{{$uuid}}" },
      body: { json: JSON.stringify({ title: t("Olá do Raven"), body: t("Criado em {{$isoTimestamp}}"), userId: 1 }, null, 2) },
      scripts: { post: `test(${q("criado")}, () => expect(res.status).toBe(201));` },
    },
  ];
}

function users(): Request[] {
  return [
    {
      name: t("Listar usuários"),
      method: "GET",
      url: "{{base_url}}/users",
      headers: {},
      scripts: { post: `test(${q("10 usuários")}, () => expect(res.json().length).toBe(10));` },
    },
  ];
}

/** Cria o exemplo e devolve o nome do ambiente criado (para ativá-lo). */
export async function createSample(): Promise<string> {
  const env = t("exemplo");
  await api.saveEnvironment({
    name: env,
    variables: [
      { key: "base_url", value: "https://jsonplaceholder.typicode.com", secret: false },
      { key: "post_id", value: "1", secret: false },
    ],
  });
  const p = await api.createFolder("", "Posts");
  for (const r of posts()) await api.createRequest(p, r);
  const u = await api.createFolder("", t("Usuários"));
  for (const r of users()) await api.createRequest(u, r);
  return env;
}
