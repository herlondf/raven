# Provedor falso compatível com OpenAI (sem streaming) para o roteiro visual.
import json, sys
from http.server import BaseHTTPRequestHandler, HTTPServer

def call(i, name, args, text=None):
    return {"choices": [{"finish_reason": "tool_calls", "message": {"role": "assistant", "content": text,
            "tool_calls": [{"id": i, "type": "function", "function": {"name": name, "arguments": json.dumps(args)}}]}}]}

def say(t):
    return {"choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": t}}]}

ANSWERS = [
    call("c1", "list_collections", {}),
    call("c2", "create_request", {"folder": "loja-api/produtos", "request": {"name": "Remover produto", "method": "DELETE",
         "url": "{{base_url}}/produtos/:id", "path_params": {"id": "42"},
         "scripts": {"post": "test(\"status 204\", () => expect(res.status).toBe(204));"}}},
         "Vou criar **Remover produto** em *Produtos*, no mesmo padrão de *Buscar produto*, com um teste de status 204."),
    say("Pronto! Criei **Remover produto** (`DELETE {{base_url}}/produtos/:id`) com o teste:\n\n```js\ntest(\"status 204\", () => expect(res.status).toBe(204));\n```\n\nQuer que eu crie também *Atualizar produto*?"),
]
n = 0
class H(BaseHTTPRequestHandler):
    def do_GET(self):
        body = json.dumps({"data": [{"id": "modelo-falso"}]}).encode()
        self.send_response(200); self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_POST(self):
        global n
        self.rfile.read(int(self.headers.get("content-length", 0)))
        a = ANSWERS[min(n, len(ANSWERS) - 1)]; n += 1
        body = json.dumps(a).encode()
        self.send_response(200); self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def log_message(self, *a): pass
HTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()
