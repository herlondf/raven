// Servidor de teste: /sse manda um evento por segundo; /chat é um WebSocket
// que responde cada mensagem. Sem dependências (handshake e quadros à mão,
// só texto curto, o que basta para os testes).
import http from "node:http";
import crypto from "node:crypto";

const port = Number(process.argv[2] || 7722);

function frame(text) {
  const data = Buffer.from(text);
  const head = data.length < 126 ? Buffer.from([0x81, data.length]) : Buffer.from([0x81, 126, data.length >> 8, data.length & 255]);
  return Buffer.concat([head, data]);
}

function readFrames(buf, onText) {
  let i = 0;
  while (buf.length - i >= 6) {
    const op = buf[i] & 0x0f;
    let len = buf[i + 1] & 0x7f;
    let off = i + 2;
    if (len === 126) {
      len = buf.readUInt16BE(off);
      off += 2;
    }
    if (buf.length < off + 4 + len) break;
    const mask = buf.subarray(off, off + 4);
    const data = Buffer.from(buf.subarray(off + 4, off + 4 + len).map((b, j) => b ^ mask[j % 4]));
    if (op === 1) onText(data.toString());
    if (op === 8) return { rest: Buffer.alloc(0), closed: true };
    i = off + 4 + len;
  }
  return { rest: buf.subarray(i), closed: false };
}

const server = http.createServer((req, res) => {
  if (req.url.startsWith("/sse")) {
    res.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-cache" });
    let n = 0;
    const precos = { PETR4: 38.2, VALE3: 61.5, ITUB4: 33.9 };
    res.write(": conectado\n\n");
    const t = setInterval(() => {
      n++;
      const sym = Object.keys(precos)[n % 3];
      precos[sym] = +(precos[sym] * (1 + (Math.sin(n) * 0.01))).toFixed(2);
      res.write(`event: preco\nid: ${n}\ndata: ${JSON.stringify({ ativo: sym, preco: precos[sym], n })}\n\n`);
      if (n % 4 === 0) res.write(`data: pulso ${n}\n\n`);
    }, 400);
    req.on("close", () => clearInterval(t));
    return;
  }
  res.writeHead(404).end();
});

server.on("upgrade", (req, sock) => {
  const accept = crypto
    .createHash("sha1")
    .update(req.headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11")
    .digest("base64");
  sock.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
  sock.write(frame(JSON.stringify({ tipo: "boas-vindas", sala: "geral", usuarios: 3 })));
  let buf = Buffer.alloc(0);
  sock.on("data", (d) => {
    const r = readFrames(Buffer.concat([buf, d]), (text) => {
      let reply;
      try {
        const v = JSON.parse(text);
        reply = { tipo: "eco", recebido: v, em: new Date(0).toISOString() };
      } catch {
        reply = { tipo: "eco", texto: text.toUpperCase() };
      }
      sock.write(frame(JSON.stringify(reply)));
    });
    buf = r.rest;
    if (r.closed) sock.end(Buffer.from([0x88, 0]));
  });
  sock.on("error", () => {});
});

server.listen(port, "127.0.0.1");
