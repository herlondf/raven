// Servidor GraphQL mínimo para os testes visuais (usa o graphql do app).
import http from "node:http";
import { graphql, buildSchema } from "../../app/node_modules/graphql/index.mjs";

const schema = buildSchema(`
  "Uma pessoa cadastrada"
  type Usuario { id: ID! nome: String! email: String papel: Papel! pedidos: [Pedido!]! }
  type Pedido { id: ID! total: Float! status: String! }
  enum Papel { ADMIN CLIENTE }
  input NovoUsuario { nome: String! email: String }
  type Query { usuario(id: ID!): Usuario usuarios(limite: Int = 10): [Usuario!]! }
  type Mutation { criarUsuario(dados: NovoUsuario!): Usuario! }
`);
const db = [
  { id: "1", nome: "Ana", email: "ana@loja.com", papel: "ADMIN", pedidos: [{ id: "p1", total: 99.9, status: "pago" }] },
  { id: "2", nome: "Bia", email: null, papel: "CLIENTE", pedidos: [] },
];
const root = {
  usuario: ({ id }) => db.find((u) => u.id === id),
  usuarios: ({ limite }) => db.slice(0, limite),
  criarUsuario: ({ dados }) => ({ id: String(db.length + 1), papel: "CLIENTE", pedidos: [], ...dados }),
};
http
  .createServer((req, res) => {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", async () => {
      const { query, variables, operationName } = JSON.parse(body || "{}");
      const out = await graphql({ schema, source: query, rootValue: root, variableValues: variables, operationName });
      res.writeHead(200, { "Content-Type": "application/json" });
      res.end(JSON.stringify(out));
    });
  })
  .listen(Number(process.argv[2] || 7721), "127.0.0.1");
