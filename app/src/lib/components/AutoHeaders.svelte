<script lang="ts">
  // Headers que o Raven põe sozinho (como o "auto-generated headers" do Postman):
  // aparecem abaixo dos da requisição, os desligáveis com caixa de seleção.
  // Header da requisição com o mesmo nome substitui o automático.
  import Icon from "./Icon.svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import type { Tab } from "$lib/store.svelte";
  import { mimeFor } from "$lib/types";
  import { t } from "$lib/i18n.svelte";

  let { tab = $bindable() }: { tab: Tab } = $props();

  const KEY = "raven.autoHeaders";
  let show = $state(localStorage.getItem(KEY) !== "hidden");
  let version = $state("");
  getVersion().then((v) => (version = v)).catch(() => {});

  const CALC = $derived(t("<calculado ao enviar>"));

  type Auto = { name: string; value: string; off?: string; why: string };

  const autos = $derived.by((): Auto[] => {
    const list: Auto[] = [];
    const a = tab.auth;
    if (a?.type === "bearer" || a?.type === "basic" || a?.type === "oauth2" || a?.type === "awsv4" || a?.type === "oauth1")
      list.push({ name: "Authorization", value: CALC, why: t("Vem da aba Auth.") });
    else if (a?.type === "digest")
      list.push({ name: "Authorization", value: CALC, why: t("Vem da aba Auth, depois que o servidor responde 401 com o desafio Digest.") });
    if (a?.type === "awsv4") {
      list.push({ name: "X-Amz-Date", value: CALC, why: t("Faz parte da assinatura AWS.") });
      if (a.session_token) list.push({ name: "X-Amz-Security-Token", value: CALC, why: t("Session token da aba Auth.") });
      if (a.service === "s3") list.push({ name: "X-Amz-Content-Sha256", value: CALC, why: t("Hash do corpo, exigido pelo S3.") });
    }
    else if (a?.type === "api_key" && a.in !== "query" && a.key)
      list.push({ name: a.key, value: CALC, why: t("Vem da aba Auth.") });
    const ctype: Record<string, string> = {
      json: "application/json",
      graphql: "application/json",
      text: "text/plain; charset=utf-8",
      form: "application/x-www-form-urlencoded",
      multipart: "multipart/form-data; boundary=" + CALC,
      binary: mimeFor(tab.binaryFile),
    };
    if (ctype[tab.bodyMode]) {
      list.push({ name: "Content-Type", value: ctype[tab.bodyMode], why: t("Pelo tipo do corpo.") });
      list.push({ name: "Content-Length", value: CALC, why: t("Pelo tamanho do corpo.") });
    }
    list.push(
      { name: "Host", value: CALC, why: t("Pelo endereço da URL.") },
      { name: "User-Agent", value: `Raven/${version}`, off: "user-agent", why: t("Identifica o Raven para o servidor.") },
      { name: "Accept", value: "*/*", why: t("Aceita qualquer tipo de resposta.") },
      { name: "Accept-Encoding", value: "gzip, deflate, br", off: "accept-encoding", why: t("O Raven descomprime a resposta sozinho. Desligado, pede sem compressão.") },
      { name: "Connection", value: "keep-alive", off: "connection", why: t("Reaproveita a conexão nas próximas requisições.") },
    );
    return list;
  });

  const mine = $derived(new Set(tab.headers.filter((h) => h.key.trim()).map((h) => h.key.trim().toLowerCase())));

  function isOn(a: Auto) {
    return !a.off || !(tab.options.off_headers ?? []).includes(a.off);
  }

  function toggle(a: Auto) {
    if (!a.off) return;
    const cur = tab.options.off_headers ?? [];
    tab.options.off_headers = cur.includes(a.off) ? cur.filter((x) => x !== a.off) : [...cur, a.off];
  }

  function setShow(v: boolean) {
    show = v;
    localStorage.setItem(KEY, v ? "shown" : "hidden");
  }

  /** Quantos vão de fato (para o selo da aba). */
  export function activeCount() {
    return autos.filter((a) => isOn(a) && !mine.has(a.name.toLowerCase())).length;
  }
</script>

<div class="auto" data-testid="auto-headers">
  <button class="btn ghost toggle" onclick={() => setShow(!show)} data-testid="auto-headers-toggle">
    <Icon name={show ? "eye-off" : "eye"} size={14} />
    {show ? t("Ocultar headers automáticos") : t("{n} headers automáticos ocultos", { n: autos.length })}
  </button>
  {#if show}
    <table>
      <tbody>
        {#each autos as a (a.name)}
          {@const replaced = mine.has(a.name.toLowerCase())}
          <tr class:off={!isOn(a) || replaced}>
            <td class="chk">
              <input
                type="checkbox"
                checked={isOn(a) && !replaced}
                disabled={!a.off || replaced}
                onchange={() => toggle(a)}
                aria-label={a.name}
                data-testid="auto-{a.name.toLowerCase()}"
              />
            </td>
            <td class="name mono">{a.name}</td>
            <td class="info" title={replaced ? t("Substituído pelo header da requisição com o mesmo nome.") : a.why}><Icon name="info" size={13} /></td>
            <td class="value mono" data-sensitive>{replaced ? t("substituído") : a.value}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</div>

<style>
  .auto {
    margin-top: 8px;
  }

  .toggle {
    font-size: 12px;
    margin-bottom: 4px;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }

  td {
    height: var(--row-h);
    padding: 0 6px;
    color: var(--muted);
    border-bottom: 1px solid var(--border);
    white-space: nowrap;
  }

  .chk {
    width: 24px;
  }

  .name {
    width: 32%;
  }

  .info {
    width: 20px;
    cursor: help;
  }

  .value {
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 0;
  }

  tr.off .name,
  tr.off .value {
    text-decoration: line-through;
    opacity: 0.6;
  }
</style>
