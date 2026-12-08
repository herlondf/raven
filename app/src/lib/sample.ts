// Workspace de exemplo: uma API pública (JSONPlaceholder) com ambiente,
// pasta, testes, variável capturada no pós-script e variável dinâmica.
import { api } from "./api";
import type { Request } from "./types";

const posts: Request[] = [
  {
    name: "Listar posts",
    method: "GET",
    url: "{{base_url}}/posts?_limit=5",
    headers: { Accept: "application/json" },
    scripts: {
      post: [
        'test("status 200", () => expect(res.status).toBe(200));',
        'test("veio uma lista", () => expect(res.json().length).toBeGreaterThan(0));',
        "// Guarda o id do primeiro post para as próximas requisições.",
        'vars.set("post_id", res.json()[0].id);',
      ].join("\n"),
    },
  },
  {
    name: "Buscar post",
    method: "GET",
    url: "{{base_url}}/posts/{{post_id}}",
    headers: { Accept: "application/json" },
    scripts: { post: 'test("tem título", () => expect(typeof res.json().title).toBe("string"));' },
  },
  {
    name: "Criar post",
    method: "POST",
    url: "{{base_url}}/posts",
    headers: { "Content-Type": "application/json", "X-Request-Id": "{{$uuid}}" },
    body: { json: JSON.stringify({ title: "Olá do Raven", body: "Criado em {{$isoTimestamp}}", userId: 1 }, null, 2) },
    scripts: { post: 'test("criado", () => expect(res.status).toBe(201));' },
  },
];

const users: Request[] = [
  {
    name: "Listar usuários",
    method: "GET",
    url: "{{base_url}}/users",
    headers: {},
    scripts: { post: 'test("10 usuários", () => expect(res.json().length).toBe(10));' },
  },
];

export async function createSample() {
  await api.saveEnvironment({
    name: "exemplo",
    variables: [
      { key: "base_url", value: "https://jsonplaceholder.typicode.com", secret: false },
      { key: "post_id", value: "1", secret: false },
    ],
  });
  const p = await api.createFolder("", "Posts");
  for (const r of posts) await api.createRequest(p, r);
  const u = await api.createFolder("", "Usuários");
  for (const r of users) await api.createRequest(u, r);
}
