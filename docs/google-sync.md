# Login com Google e sincronização dos ajustes

O Raven guarda os ajustes sincronizados na **pasta de dados do app** do Google
Drive do próprio usuário (`drive.appdata`): uma pasta oculta que só o Raven lê e
que não aparece no Drive. Não existe servidor do Raven. Tudo é opcional.

## O que sincroniza

| Seção | O quê | Ao chegar em outro computador |
|---|---|---|
| Aparência e idioma | tema, densidade, zoom, layout, idioma | aplica na hora |
| Ajustes da IA | provedor, modelos, URL local, comando da CLI; chaves como segredo | substitui |
| Lista de workspaces | caminhos dos recentes e o remote do git | entra só o que existe neste computador |
| Segredos dos ambientes | valores das variáveis secretas (`*.secret.yaml`), por workspace | preenche só o que falta aqui |

O workspace é reconhecido entre computadores pelo `remote origin` do git (ou
pelo nome, sem git). As **collections não vão para o Drive**: continuam nas
pastas e no git. Cada seção pode ser desligada em *Ajustes > Conta e
sincronização*. Vale a mudança mais nova de cada seção.

## Segredos

Chaves de API e variáveis secretas só saem **cifradas no computador** com a
senha de sincronização (Argon2id + XChaCha20-Poly1305). Sem a senha, nem o
Google nem o autor do Raven leem. Em outro computador, o Raven pede a senha uma
vez para destrancar; a chave derivada fica guardada cifrada com a chave local
(`sync.key`, só o dono lê). Esqueceu a senha: defina outra; os segredos
sincronizados antes se perdem, o resto não. Dá para desligar a sincronização
dos segredos.

## Quando sincroniza

Na abertura, 5 s depois de uma mudança, a cada 15 min e no botão
*Sincronizar agora*. Depois de um erro, tenta de novo em 60 s.

## Arquivos locais

Na pasta de configuração do Raven: `cloud.json` (conta, refresh token cifrado,
estado da sincronização) e `sync.key` (chave local), ambos com permissão 0600.

## Cliente OAuth (para quem compila)

O login precisa de um cliente OAuth do Google do tipo *Desktop app*, com a
**Google Drive API** ativada e os escopos `openid`, `email`, `profile` e
`https://www.googleapis.com/auth/drive.appdata` (escopo não sensível: não exige
verificação do Google para publicar). Não é preciso registrar URI de
redirecionamento: o Raven abre `http://127.0.0.1:<porta>` só durante o login,
com PKCE.

O build oficial recebe o cliente na compilação:

```sh
RAVEN_GOOGLE_CLIENT_ID=1234-abc.apps.googleusercontent.com \
RAVEN_GOOGLE_CLIENT_SECRET=GOCSPX-... \
npx tauri build
```

No CI, os dois ficam nos segredos do repositório (`.github/workflows/ci.yml`).
As mesmas variáveis também valem na execução, para testar outro cliente. Sem
cliente, *Ajustes > Conta e sincronização* avisa que o login não está
configurado neste build.

A política de privacidade fica em <https://herlondf.github.io/raven/privacy.html>.
