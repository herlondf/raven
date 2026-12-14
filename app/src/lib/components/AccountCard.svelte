<script lang="ts">
  // Conta Google e sincronização (Ajustes e assistente de primeira execução).
  import { api } from "$lib/api";
  import { cloud } from "$lib/cloud.svelte";
  import { store } from "$lib/store.svelte";
  import { i18n, t } from "$lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import Spinner from "./Spinner.svelte";
  import type { CloudSection } from "$lib/types";

  const s = $derived(cloud.state);
  let pass1 = $state("");
  let pass2 = $state("");
  let unlock = $state("");
  let changing = $state(false);

  const SECTIONS: [CloudSection, string][] = [
    ["appearance", "Aparência e idioma"],
    ["ai", "Ajustes da IA"],
    ["files", "Workspaces da pasta do Raven (collections e ambientes)"],
    ["workspaces", "Lista de workspaces recentes"],
    ["secrets", "Segredos das variáveis de ambiente"],
  ];

  function ago(ms: number) {
    const sec = Math.round((Date.now() - ms) / 1000);
    if (sec < 60) return t("agora há pouco");
    const rtf = new Intl.RelativeTimeFormat(i18n.locale, { numeric: "auto" });
    if (sec < 3600) return rtf.format(-Math.round(sec / 60), "minute");
    if (sec < 86400) return rtf.format(-Math.round(sec / 3600), "hour");
    return new Date(ms).toLocaleString(i18n.locale);
  }

  async function setPassword() {
    if (pass1.length < 8) return store.toast("error", t("A senha precisa de pelo menos 8 caracteres."));
    if (pass1 !== pass2) return store.toast("error", t("As senhas não batem."));
    await store.attempt(() => api.cloudSetPassword(pass1), t("Senha definida. Os segredos vão cifrados."));
    pass1 = pass2 = "";
    changing = false;
  }

  async function doUnlock() {
    await store.attempt(() => api.cloudUnlock(unlock), t("Segredos desbloqueados neste computador."));
    unlock = "";
  }

  async function signOut(erase: boolean) {
    const title = erase
      ? t("Apagar a cópia dos ajustes no seu Drive e sair da conta? Os ajustes continuam neste computador.")
      : t("Sair da conta Google? Os ajustes continuam neste computador e no Drive.");
    if (!(await store.confirm(title, erase ? t("Apagar e sair") : t("Sair"), erase))) return;
    await store.attempt(() => api.cloudSignOut(erase));
  }

  function toggleSection(id: CloudSection, on: boolean) {
    if (!s) return;
    const off = on ? s.off.filter((x) => x !== id) : [...s.off, id];
    cloud.options(s.secrets, off);
  }
</script>

{#if !s}
  <p class="hint">{t("Carregando…")}</p>
{:else if !s.available}
  <p class="hint" data-testid="cloud-unavailable">{t("Este build não tem o login com Google configurado.")}</p>
{:else if !s.signed_in}
  <div class="signed-out" data-testid="cloud-signed-out">
    <p class="hint">
      {t("Entre com sua conta Google para guardar os ajustes (aparência, idioma, IA, lista de workspaces) e os segredos dos ambientes numa pasta oculta do seu próprio Google Drive, e ter tudo de volta em outro computador. Não existe servidor do Raven. As collections continuam no git.")}
    </p>
    {#if s.signing_in}
      <div class="row">
        <Spinner size={12} />
        <span>{t("Abrimos o login no navegador. Volte aqui quando terminar.")}</span>
        <button class="btn ghost" onclick={() => api.cloudCancelSignIn()}>{t("Cancelar")}</button>
      </div>
    {:else}
      <button class="btn google" onclick={() => store.attempt(() => api.cloudSignIn())} data-testid="cloud-sign-in">
        <Icon name="google" size={16} />{t("Entrar com Google")}
      </button>
    {/if}
    {#if s.error}<p class="error" role="alert"><Icon name="warning" size={13} />{s.error}</p>{/if}
  </div>
{:else}
  <div class="account" data-testid="cloud-signed-in">
    <div class="card group">
      <div class="line">
        <span class="avatar" aria-hidden="true">{(s.name || s.email || "?").slice(0, 1).toUpperCase()}</span>
        <div class="id">
          <strong>{s.name ?? s.email}</strong>
          {#if s.name}<span class="muted">{s.email}</span>{/if}
        </div>
        <span class="spacer"></span>
        <button class="btn" onclick={() => signOut(false)} data-testid="cloud-sign-out"><Icon name="sign-out" size={14} />{t("Sair")}</button>
      </div>
      <div class="line status-line">
        <span class="status muted" data-testid="cloud-status">
          {#if s.syncing}<Spinner size={12} />{t("Sincronizando…")}
          {:else if s.error}<Icon name="warning" size={14} />{t("Erro")}
          {:else if s.last_sync}<Icon name="cloud-check" size={14} />{t("Sincronizado {quando}", { quando: ago(s.last_sync) })}
          {:else}<Icon name="cloud-arrow" size={14} />{t("Ainda não sincronizou")}{/if}
        </span>
        <span class="spacer"></span>
        <button class="btn" onclick={() => store.attempt(() => api.cloudSyncNow())} disabled={s.syncing} data-testid="cloud-sync-now"><Icon name="refresh" size={14} />{t("Sincronizar agora")}</button>
      </div>
      {#if s.error}<p class="error" role="alert"><Icon name="warning" size={13} />{s.error}</p>{/if}
    </div>

    <h4 class="sub">{t("O que sincronizar")}</h4>
    <div class="sections">
      {#each SECTIONS as [id, label] (id)}
        <label class="check"><input type="checkbox" checked={!s.off.includes(id)} onchange={(e) => toggleSection(id, (e.currentTarget as HTMLInputElement).checked)} />{t(label)}</label>
      {/each}
    </div>
    <p class="never">{t("Nunca sincroniza: as collections (ficam no git), o histórico, as abas abertas e o tamanho da janela.")}</p>

    <h4 class="sub">{t("Segredos")}</h4>
    <label class="check">
      <input type="checkbox" checked={s.secrets} onchange={(e) => cloud.options((e.currentTarget as HTMLInputElement).checked, s!.off)} data-testid="cloud-secrets" />
      {t("Sincronizar chaves de API e variáveis secretas, cifradas com uma senha que só você sabe")}
    </label>
    {#if s.secrets}
      {#if s.needs_password}
        <div class="lock card" data-testid="cloud-locked">
          <p><Icon name="lock" size={14} />{t("Os segredos sincronizados estão trancados neste computador. Digite a senha de sincronização.")}</p>
          <div class="row">
            <input class="field" type="password" bind:value={unlock} placeholder={t("Senha de sincronização")} onkeydown={(e) => e.key === "Enter" && doUnlock()} data-testid="cloud-unlock" />
            <button class="btn primary" onclick={doUnlock} disabled={!unlock}>{t("Desbloquear")}</button>
          </div>
          <button class="link" onclick={() => (changing = true)}>{t("Esqueci a senha (definir outra)")}</button>
        </div>
      {/if}
      {#if (!s.has_password && !s.needs_password) || changing}
        <div class="lock card">
          <p>{t("Defina a senha de sincronização. Ela cifra os segredos antes de sair deste computador e não tem como ser recuperada: sem ela, os segredos sincronizados se perdem (o resto não).")}</p>
          <div class="row">
            <input class="field" type="password" bind:value={pass1} placeholder={t("Senha (mín. 8)")} autocomplete="new-password" data-testid="cloud-pass1" />
            <input class="field" type="password" bind:value={pass2} placeholder={t("Repita a senha")} autocomplete="new-password" onkeydown={(e) => e.key === "Enter" && setPassword()} data-testid="cloud-pass2" />
            <button class="btn primary" onclick={setPassword} disabled={!pass1 || !pass2} data-testid="cloud-set-password">{t("Definir senha")}</button>
          </div>
        </div>
      {:else if s.has_password && !s.needs_password}
        <p class="hint inline"><Icon name="lock" size={13} />{t("Segredos cifrados com a sua senha.")} <button class="link" onclick={() => (changing = true)}>{t("Trocar a senha")}</button></p>
      {/if}
    {/if}

    <details class="advanced">
      <summary>{t("Avançado")}</summary>
      <p class="hint">{t("Apaga a cópia dos ajustes e dos segredos no seu Drive e sai da conta. Neste computador nada muda.")}</p>
      <button class="btn" onclick={() => signOut(true)} data-testid="cloud-erase"><Icon name="trash" size={14} />{t("Apagar os dados sincronizados…")}</button>
    </details>
  </div>
{/if}

<style>
  .hint {
    color: var(--muted);
    line-height: 1.5;
    margin: 0 0 12px;
  }

  .hint.inline {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 8px 0 0;
  }

  .row {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
  }

  .row .field {
    flex: 1;
    min-width: 160px;
  }

  .btn.google {
    gap: 8px;
    min-width: 220px;
    height: 32px;
    padding: 0 14px;
    font-size: 14px;
    font-weight: 600;
  }

  .account {
    max-width: 520px;
  }

  /* Quadro da conta: quem está logado e o estado da sincronização. */
  .group {
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .line {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .avatar {
    width: 40px;
    height: 40px;
    flex: none;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--accent);
    color: var(--accent-text);
    font-size: 16px;
    font-weight: 600;
  }

  .id {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .id strong,
  .id .muted {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .spacer {
    flex: 1;
  }

  .muted {
    color: var(--muted);
    font-size: 12px;
  }

  .status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
  }

  .sub {
    margin: 18px 0 8px;
    font-size: 13px;
    font-weight: 600;
  }

  .sections {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 6px 16px;
  }

  .never {
    margin: 8px 0 0;
    font-size: 12px;
    color: var(--muted);
    line-height: 1.45;
  }

  .check {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    line-height: 1.45;
  }

  .lock {
    margin-top: 10px;
    padding: 12px;
  }

  .lock p {
    display: flex;
    gap: 6px;
    margin: 0 0 10px;
    line-height: 1.5;
  }

  .error {
    display: flex;
    gap: 6px;
    color: var(--danger);
    margin: 0;
  }

  .signed-out .error {
    margin-top: 10px;
  }

  .link {
    border: 0;
    background: none;
    color: var(--accent-fg);
    padding: 0;
    margin-top: 6px;
  }

  .hint .link {
    margin: 0;
  }

  /* Avançado: fechado por padrão, guarda a ação que apaga. */
  .advanced {
    margin-top: 18px;
  }

  .advanced summary {
    cursor: pointer;
    font-weight: 600;
    width: max-content;
  }

  .advanced[open] summary {
    margin-bottom: 8px;
  }

  .advanced .hint {
    margin-bottom: 8px;
  }
</style>
