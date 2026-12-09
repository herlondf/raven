# Roadmap

Levantamento de dezembro de 2026, depois da v0.1.1. A base funciona, mas a tela ainda é simples demais.
A referência visual é o Ferrum (`~/Projetos/ferrum`): tema escuro de verdade, uma cor de destaque
tirada do ícone, fontes e ícones próprios, paleta de comandos, tela inicial com cartões e densidade
ajustável.

## Onda 1: identidade visual (a cara do Raven)

- **Temas escuro (padrão), claro e alto contraste**, ou seguir o sistema. Hoje só existe o claro.
- **Destaque carmim, do olho e da asa do ícone** (`#C8283A` no escuro, `#A61E2E` no claro), no lugar do
  azul genérico. Fundo escuro em grafite levemente frio, como o Ferrum.
- **Tokens de design**: espaçamento (2/4/8/12/20), raio 6 (campos e botões) e 10 (cartões e diálogos),
  altura de linha conforme a densidade.
- **Fontes embutidas**: Inter (tela) e JetBrains Mono (URL, corpo e código), iguais em todo sistema e
  sem depender de rede.
- **Ícones Phosphor** (MIT) no lugar dos SVGs feitos à mão.
- **Densidade compacta e confortável**, e zoom (`Ctrl +` e `Ctrl -`).
- **Botões**: o primário em carmim, "perigo" em vermelho para apagar e o resto discreto (padrão do Ferrum).

## Onda 2: fluxo do dia a dia (UX)

- **Paleta de comandos (`Ctrl+K`)**: ações, requisições, ambientes e telas numa busca só, com o trecho
  encontrado destacado, grupos, atalho de cada ação e uso recente primeiro.
- **Abrir rápido (`Ctrl+P`)**: busca requisições do workspace pelo nome, método ou URL.
- **Tela inicial no estilo do Ferrum**:
  - cartões grandes para Abrir, Criar, Importar do Postman e Requisição avulsa;
  - campo de busca já focado;
  - cartões de workspace com nº de requisições, ambientes, data do último acesso e status do git;
  - um workspace de exemplo para quem está começando.
- **Barra da requisição**:
  - método como pílula colorida;
  - URL com `{{variável}}` destacada: verde se resolve, vermelho se falta;
  - ao passar o mouse, o valor e a origem da variável (pasta, ambiente, script);
  - autocompletar ao digitar `{{`.
- **Enviar com cancelar**: o botão vira "Cancelar" enquanto a requisição roda. Tempo correndo e
  tamanho chegando, para downloads grandes.
- **Painéis redimensionáveis**: divisória arrastável e troca entre resposta à direita ou embaixo.
- **Resposta**:
  - status em badge colorido por faixa (2xx, 3xx, 4xx, 5xx);
  - busca no corpo e filtro JSONPath/jq;
  - pré-visualização de HTML e imagem;
  - salvar em arquivo;
  - clicar num valor do JSON para "guardar como variável".
- **Abas**:
  - arrastar para reordenar;
  - botão do meio fecha;
  - `Ctrl+Shift+T` reabre a última fechada;
  - menu "fechar as outras" e "fechar as salvas";
  - aba temporária: abrir com um clique não fixa a aba, editar fixa.
- **Árvore**:
  - menu do botão direito;
  - arrastar para mover;
  - `F2` renomeia;
  - duplicar;
  - filtro com o texto destacado;
  - contadores por pasta;
  - navegação pelo teclado.
- **Desfazer**: apagar vai para uma lixeira e o toast oferece "Desfazer".
- **Barra de status**: ambiente (troca ali mesmo) e indicadores de mock, webhook, monitor e MCP, todos
  clicáveis.
- **Estados vazios** com explicação e ação, em toda tela.
- **Idiomas**: português e inglês (o Ferrum tem os dois). Feito: `t("texto")` com o português como
  chave, dicionários em `app/src/lib/i18n/en/` e `node scripts/i18n-check.mjs` no `npm run check`.

## Onda 3: recursos que faltam frente a Postman, Insomnia e Bruno

- **Aba Auth** herdada pela pasta:
  - Bearer, Basic e API Key;
  - OAuth 2 com client credentials e authorization code + PKCE, com renovação automática do token.

  Resolve o aviso que a importação do Postman dá hoje.
- **Parâmetros**: query params em tabela, sincronizados com a URL, e campos para os `:id` do caminho.
- **Cookies**: um pote de cookies por workspace, com tela para ver e limpar.
- **Colar um `curl`** na URL vira requisição. **Gerar código**: curl, fetch, Python requests, Go e
  Rust reqwest.
- **Variáveis dinâmicas**: `{{$uuid}}`, `{{$timestamp}}`, `{{$isoDate}}`, `{{$randomInt}}`, `{{$randomEmail}}`.
- **GraphQL**: editor de query e variáveis, com autocompletar pelo schema (introspecção).
- **WebSocket e Server-Sent Events**: conectar, enviar e ver as mensagens numa linha do tempo.
- **Importar mais formatos**: OpenAPI/Swagger, Insomnia, Bruno e HAR. Exportar para OpenAPI.
- **Runner**:
  - iterações com dados de um CSV ou JSON;
  - atraso entre requisições;
  - relatório em HTML e JUnit (a `raven-cli` também, para o CI mostrar os testes).
- **Comparar respostas**: diff entre duas execuções do histórico ou entre dois ambientes.
- **Git na árvore**:
  - ponto nas requisições alteradas, com o diff do YAML;
  - commit simples.

  Faz sentido porque as collections são arquivos, e conversa com o Ferrum.
- **Documentação**: descrição em markdown na requisição e na pasta, e uma página de docs gerada da
  collection.
- **Rede**: proxy, certificado de cliente, ignorar TLS (por workspace), timeout e "seguir redirecionamentos"
  por requisição.
- **Mock mais esperto**:
  - resposta com template (`{{request.params.id}}`);
  - atraso simulado;
  - escolher o exemplo pela regra (header, query ou corpo).
- **Monitors**: gráfico de tempo de resposta e disponibilidade ao longo do tempo.
- **MCP**: cada recurso novo ganha a ferramenta correspondente (auth, cookies, gerar código, GraphQL).

## Fora por enquanto

- gRPC
- Sincronizar collections pela nuvem (o git já faz isso; só os ajustes vão para o Drive, opcional)
- macOS (precisa de um Mac para empacotar)
