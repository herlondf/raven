// Atualização pelo app, como no Spider: procura na partida e pelo menu/paleta
// ("Procurar atualizações"); o aviso (UpdatePrompt) pergunta antes de instalar.
// A lógica (GitHub, checksum, instalador) fica em src-tauri/src/update.rs.

import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { t } from "./i18n.svelte";
import { isDirty, store } from "./store.svelte";
import type { UpdateCheck } from "./types";

/** Versão que o usuário mandou para "Depois": a procura da partida não insiste nela. */
const LATER_KEY = "raven.update.later";

type Phase = "idle" | "downloading" | "ready" | "failed";

class Updater {
  /** A versão nova encontrada; com valor, o aviso aparece. */
  info = $state<UpdateCheck | null>(null);
  phase = $state<Phase>("idle");
  error = $state("");
  done = $state(0);
  total = $state(0);
  checking = $state(false);
  private listening = false;

  /** Fração baixada (0..1) ou null sem tamanho conhecido. */
  get fraction(): number | null {
    return this.total > 0 ? Math.min(1, this.done / this.total) : null;
  }

  /** `manual`: pedido pelo usuário, sempre mostra o resultado (inclusive "já está na última"). */
  async check(manual: boolean) {
    if (this.checking || this.phase === "downloading") return;
    this.checking = true;
    try {
      const r = await api.checkUpdate(!manual);
      if (!r) return;
      if (!r.available) {
        if (manual) store.toast("ok", t("Você está na versão mais recente ({v}).", { v: r.current }));
        return;
      }
      if (!manual && laterVersion() === r.latest) return;
      this.info = r;
      this.phase = "idle";
      this.error = "";
    } catch (e) {
      if (manual) store.toast("error", `${t("Não foi possível procurar atualizações.")}\n${e}`);
    } finally {
      this.checking = false;
    }
  }

  later() {
    if (this.info) localStorage.setItem(LATER_KEY, this.info.latest);
    this.close();
  }

  close() {
    if (this.phase === "downloading") return;
    this.info = null;
    this.phase = "idle";
  }

  notes() {
    if (this.info) void api.openReleasePage(this.info.url);
  }

  async install() {
    const info = this.info;
    if (!info) return;
    // .deb, .rpm e cópias avulsas: o novo pacote sai da página da release.
    if (info.install === "manual") {
      void api.openReleasePage(info.url);
      this.close();
      return;
    }
    if (
      store.tabs.some(isDirty) &&
      !(await store.confirm(t("Há abas com alterações não salvas"), t("Atualizar mesmo assim"), true, t("O Raven fecha para instalar a versão nova.")))
    )
      return;
    if (!this.listening) {
      this.listening = true;
      void listen<{ done: number; total: number }>("update-progress", (e) => {
        this.done = e.payload.done;
        this.total = e.payload.total;
      });
    }
    this.done = 0;
    this.total = 0;
    this.error = "";
    this.phase = "downloading";
    try {
      // Windows: o instalador assume e o Raven fecha antes de chegar aqui.
      await api.installUpdate();
      this.phase = "ready";
    } catch (e) {
      this.error = String(e);
      this.phase = "failed";
    }
  }

  cancel() {
    void api.cancelUpdate();
  }

  async restart() {
    try {
      await api.restartAfterUpdate();
    } catch (e) {
      this.error = String(e);
      this.phase = "failed";
    }
  }
}

function laterVersion(): string | null {
  try {
    return localStorage.getItem(LATER_KEY);
  } catch {
    return null;
  }
}

export const updater = new Updater();
