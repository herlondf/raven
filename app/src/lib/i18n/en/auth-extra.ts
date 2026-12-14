// Auth AWS Signature V4, Digest e OAuth 1.0a; corpo binário (arquivo).
export default {
  // AuthEditor
  "Região": "Region",
  "Serviço": "Service",
  "Assina no envio, sobre a URL, os headers e o corpo finais.": "Signed when sending, over the final URL, headers and body.",
  "Manda a requisição, recebe o 401 com o desafio e repete com a resposta (MD5 ou SHA-256).":
    "Sends the request, gets the 401 with the challenge and retries with the answer (MD5 or SHA-256).",
  "Assina com HMAC-SHA1 no header Authorization.": "Signs with HMAC-SHA1 in the Authorization header.",
  // AutoHeaders
  "Vem da aba Auth, depois que o servidor responde 401 com o desafio Digest.":
    "From the Auth tab, after the server answers 401 with the Digest challenge.",
  "Faz parte da assinatura AWS.": "Part of the AWS signature.",
  "Session token da aba Auth.": "Session token from the Auth tab.",
  "Hash do corpo, exigido pelo S3.": "Body hash, required by S3.",
  // Corpo binário
  "Arquivo (binário)": "File (binary)",
  "Vai como bytes crus. Content-Type pela extensão ({type}), a não ser que a requisição tenha um.":
    "Sent as raw bytes. Content-Type from the extension ({type}), unless the request sets one.",
};
