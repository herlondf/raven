<script lang="ts">
  // Edita a autenticação de uma requisição ou pasta. `auth = null` herda.
  import Icon from "./Icon.svelte";
  import VarInput from "./VarInput.svelte";
  import { api } from "$lib/api";
  import { store } from "$lib/store.svelte";
  import type { Auth, AuthType } from "$lib/types";
  import { t } from "$lib/i18n.svelte";

  let {
    auth = $bindable(),
    inherited = null,
    scope = "request",
    onchange,
  }: {
    auth: Auth | null;
    /** O que viria da pasta (para mostrar quando está em "herdar"). */
    inherited?: { auth: Auth; from: string } | null;
    scope?: "request" | "folder";
    onchange?: () => void;
  } = $props();

  const TYPES: [AuthType, string][] = $derived([
    ["inherit", scope === "folder" ? t("Herdar da pasta de cima") : t("Herdar da pasta")],
    ["none", t("Sem autenticação")],
    ["bearer", "Bearer token"],
    ["basic", t("Basic (usuário e senha)")],
    ["api_key", "API Key"],
    ["oauth2", "OAuth 2"],
    ["awsv4", "AWS Signature V4"],
    ["digest", "Digest"],
    ["oauth1", "OAuth 1.0a"],
  ]);

  const type = $derived<AuthType>(auth?.type ?? "inherit");

  function setType(ty: AuthType) {
    const blank: Record<AuthType, Auth | null> = {
      inherit: null,
      none: { type: "none" },
      bearer: { type: "bearer", token: "" },
      basic: { type: "basic", username: "", password: "" },
      api_key: { type: "api_key", key: "X-Api-Key", value: "", in: "header" },
      oauth2: { type: "oauth2", grant: "client_credentials", token_url: "", client_id: "", client_secret: "", scope: "" },
      awsv4: { type: "awsv4", access_key: "", secret_key: "", region: "us-east-1", service: "", session_token: "" },
      digest: { type: "digest", username: "", password: "" },
      oauth1: { type: "oauth1", consumer_key: "", consumer_secret: "", token: "", token_secret: "" },
    };
    auth = blank[ty];
    onchange?.();
  }

  function label(a: Auth): string {
    return TYPES.find(([ty]) => ty === a.type)?.[1] ?? a.type;
  }

  async function newToken() {
    await api.clearOauthTokens();
    store.toast("ok", t("Token esquecido. O próximo envio pede um novo."));
  }
</script>

<div class="auth" data-testid="auth-editor">
  <div class="row">
    <label class="lbl" for="auth-type">{t("Tipo")}</label>
    <select id="auth-type" class="field" value={type} onchange={(e) => setType(e.currentTarget.value as AuthType)} data-testid="auth-type">
      {#each TYPES as [ty, l] (ty)}<option value={ty}>{l}</option>{/each}
    </select>
  </div>

  {#if !auth}
    <div class="note">
      {#if inherited}
        <Icon name="info" size={15} />
        <span>{t("Vai usar")} <strong>{label(inherited.auth)}</strong> {t("da pasta")} <code>{inherited.from}</code>.</span>
      {:else}
        <Icon name="info" size={15} />
        <span>{t("Nenhuma pasta acima define autenticação: vai sem.")}</span>
      {/if}
    </div>
  {:else if auth.type === "none"}
    <div class="note"><Icon name="info" size={15} /><span>{t("Não manda autenticação, mesmo que a pasta tenha.")}</span></div>
  {:else if auth.type === "bearer"}
    <div class="row">
      <label class="lbl" for="auth-token">Token</label>
      <VarInput bind:value={auth.token} placeholder={"{{token}}"} sensitive oninput={onchange} testid="auth-token" />
    </div>
    <p class="hint">{t("Manda")} <code>Authorization: Bearer …</code>. {t("Guarde o token numa variável secreta do ambiente.")}</p>
  {:else if auth.type === "basic"}
    <div class="row">
      <label class="lbl" for="auth-user">{t("Usuário")}</label>
      <VarInput bind:value={auth.username} oninput={onchange} testid="auth-username" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-pass">{t("Senha")}</label>
      <VarInput bind:value={auth.password} placeholder={"{{senha}}"} sensitive oninput={onchange} testid="auth-password" />
    </div>
  {:else if auth.type === "api_key"}
    <div class="row">
      <label class="lbl" for="auth-key">{t("Nome")}</label>
      <VarInput bind:value={auth.key} oninput={onchange} testid="auth-key" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-value">{t("Valor")}</label>
      <VarInput bind:value={auth.value} placeholder={"{{api_key}}"} sensitive oninput={onchange} testid="auth-value" />
    </div>
    <div class="row">
      <span class="lbl">{t("Onde")}</span>
      <div class="segmented" role="radiogroup" aria-label={t("Onde vai a chave")}>
        <button role="radio" aria-checked={(auth.in ?? "header") === "header"} onclick={() => { if (auth?.type === "api_key") auth.in = "header"; onchange?.(); }}>Header</button>
        <button role="radio" aria-checked={auth.in === "query"} onclick={() => { if (auth?.type === "api_key") auth.in = "query"; onchange?.(); }}>Query string</button>
      </div>
    </div>
  {:else if auth.type === "awsv4"}
    <div class="row">
      <label class="lbl" for="auth-ak">Access key</label>
      <VarInput bind:value={auth.access_key} placeholder={"{{aws_access_key}}"} oninput={onchange} testid="auth-aws-access" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-sk">Secret key</label>
      <VarInput bind:value={auth.secret_key} placeholder={"{{aws_secret_key}}"} sensitive oninput={onchange} testid="auth-aws-secret" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-region">{t("Região")}</label>
      <VarInput bind:value={auth.region} placeholder="us-east-1" oninput={onchange} testid="auth-aws-region" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-service">{t("Serviço")}</label>
      <VarInput bind:value={auth.service} placeholder="s3, execute-api, lambda…" oninput={onchange} testid="auth-aws-service" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-st">Session token</label>
      <VarInput bind:value={() => auth?.type === "awsv4" ? (auth.session_token ?? "") : "", (v) => { if (auth?.type === "awsv4") auth.session_token = v; }} placeholder={t("opcional")} sensitive oninput={onchange} testid="auth-aws-session" />
    </div>
    <p class="hint">{t("Assina no envio, sobre a URL, os headers e o corpo finais.")}</p>
  {:else if auth.type === "digest"}
    <div class="row">
      <label class="lbl" for="auth-duser">{t("Usuário")}</label>
      <VarInput bind:value={auth.username} oninput={onchange} testid="auth-digest-username" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-dpass">{t("Senha")}</label>
      <VarInput bind:value={auth.password} placeholder={"{{senha}}"} sensitive oninput={onchange} testid="auth-digest-password" />
    </div>
    <p class="hint">{t("Manda a requisição, recebe o 401 com o desafio e repete com a resposta (MD5 ou SHA-256).")}</p>
  {:else if auth.type === "oauth1"}
    <div class="row">
      <label class="lbl" for="auth-ck">Consumer key</label>
      <VarInput bind:value={auth.consumer_key} oninput={onchange} testid="auth-oauth1-ck" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-cs1">Consumer secret</label>
      <VarInput bind:value={auth.consumer_secret} sensitive oninput={onchange} testid="auth-oauth1-cs" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-tk">Access token</label>
      <VarInput bind:value={() => auth?.type === "oauth1" ? (auth.token ?? "") : "", (v) => { if (auth?.type === "oauth1") auth.token = v; }} placeholder={t("opcional")} sensitive oninput={onchange} testid="auth-oauth1-token" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-ts">Token secret</label>
      <VarInput bind:value={() => auth?.type === "oauth1" ? (auth.token_secret ?? "") : "", (v) => { if (auth?.type === "oauth1") auth.token_secret = v; }} placeholder={t("opcional")} sensitive oninput={onchange} testid="auth-oauth1-ts" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-realm">Realm</label>
      <VarInput bind:value={() => auth?.type === "oauth1" ? (auth.realm ?? "") : "", (v) => { if (auth?.type === "oauth1") auth.realm = v; }} placeholder={t("opcional")} oninput={onchange} testid="auth-oauth1-realm" />
    </div>
    <p class="hint">{t("Assina com HMAC-SHA1 no header Authorization.")}</p>
  {:else if auth.type === "oauth2"}
    <div class="row">
      <span class="lbl">Grant</span>
      <div class="segmented" role="radiogroup" aria-label={t("Tipo de grant")}>
        <button role="radio" aria-checked={(auth.grant ?? "client_credentials") === "client_credentials"} onclick={() => { if (auth?.type === "oauth2") auth.grant = "client_credentials"; onchange?.(); }}>Client credentials</button>
        <button role="radio" aria-checked={auth.grant === "password"} onclick={() => { if (auth?.type === "oauth2") auth.grant = "password"; onchange?.(); }}>Password</button>
        <button role="radio" aria-checked={auth.grant === "authorization_code"} onclick={() => { if (auth?.type === "oauth2") auth.grant = "authorization_code"; onchange?.(); }} data-testid="auth-grant-code">Authorization code</button>
      </div>
    </div>
    {#if auth.grant === "authorization_code"}
      <div class="row">
        <label class="lbl" for="auth-au">{t("URL de login")}</label>
        <VarInput bind:value={() => auth?.type === "oauth2" ? (auth.auth_url ?? "") : "", (v) => { if (auth?.type === "oauth2") auth.auth_url = v; }} placeholder="https://login.exemplo.com/authorize" oninput={onchange} testid="auth-auth-url" />
      </div>
      <div class="row">
        <label class="lbl" for="auth-ru">Redirect URI</label>
        <VarInput bind:value={() => auth?.type === "oauth2" ? (auth.redirect_uri ?? "") : "", (v) => { if (auth?.type === "oauth2") auth.redirect_uri = v; }} placeholder="http://127.0.0.1:7779/callback" oninput={onchange} testid="auth-redirect" />
      </div>
    {/if}
    <div class="row">
      <label class="lbl" for="auth-url">{t("URL do token")}</label>
      <VarInput bind:value={auth.token_url} placeholder={"{{base_url}}/oauth/token"} oninput={onchange} testid="auth-token-url" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-cid">Client ID</label>
      <VarInput bind:value={auth.client_id} oninput={onchange} testid="auth-client-id" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-cs">Client secret</label>
      <VarInput bind:value={() => auth?.type === "oauth2" ? (auth.client_secret ?? "") : "", (v) => { if (auth?.type === "oauth2") auth.client_secret = v; }} placeholder={"{{client_secret}}"} sensitive oninput={onchange} testid="auth-client-secret" />
    </div>
    <div class="row">
      <label class="lbl" for="auth-scope">{t("Escopo")}</label>
      <VarInput bind:value={() => auth?.type === "oauth2" ? (auth.scope ?? "") : "", (v) => { if (auth?.type === "oauth2") auth.scope = v; }} placeholder={t("opcional")} oninput={onchange} testid="auth-scope" />
    </div>
    {#if auth.grant === "password"}
      <div class="row">
        <label class="lbl" for="auth-ou">{t("Usuário")}</label>
        <VarInput bind:value={() => auth?.type === "oauth2" ? (auth.username ?? "") : "", (v) => { if (auth?.type === "oauth2") auth.username = v; }} oninput={onchange} testid="auth-oauth-username" />
      </div>
      <div class="row">
        <label class="lbl" for="auth-op">{t("Senha")}</label>
        <VarInput bind:value={() => auth?.type === "oauth2" ? (auth.password ?? "") : "", (v) => { if (auth?.type === "oauth2") auth.password = v; }} sensitive oninput={onchange} testid="auth-oauth-password" />
      </div>
    {/if}
    <div class="row">
      <span class="lbl"></span>
      <div class="oauth-foot">
        <span class="hint">
          {#if auth.grant === "authorization_code"}
            {t("No envio abre o login no navegador (com PKCE); o Raven recebe o código no redirect, que precisa estar cadastrado no provedor. Renova sozinho com o refresh token.")}
          {:else}
            {t("O token é pedido no envio e reaproveitado até expirar.")}
          {/if}
        </span>
        <button class="btn ghost" onclick={newToken} data-testid="auth-new-token"><Icon name="refresh" size={14} />{t("Pedir outro token")}</button>
      </div>
    </div>
  {/if}
</div>

<style>
  .auth {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    max-width: 680px;
  }

  .row {
    display: grid;
    grid-template-columns: 110px 1fr;
    align-items: center;
    gap: 10px;
  }

  .lbl {
    color: var(--muted);
    font-size: 12.5px;
  }

  select.field {
    justify-self: start;
    min-width: 240px;
  }

  .row :global(.var-input) {
    height: var(--control-h);
  }

  .segmented {
    justify-self: start;
  }

  .note {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 10px 12px;
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--muted);
    font-size: 12.5px;
  }

  .hint {
    margin: 0 0 0 120px;
    color: var(--faint);
    font-size: 12px;
  }

  .oauth-foot {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .oauth-foot .hint {
    margin: 0;
  }

  code {
    font-family: var(--mono);
    font-size: 12px;
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--surface-3);
  }
</style>
