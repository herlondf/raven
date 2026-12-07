// Chamadas aos commands do Tauri (app/src-tauri/src/lib.rs).

import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { Request, Response } from "./types";

const FILTERS = [{ name: "Requisição Raven", extensions: ["yaml", "yml"] }];

export function sendRequest(request: Request, vars: Record<string, string> = {}) {
  return invoke<Response>("send_request", { request, vars });
}

export function loadRequest(path: string) {
  return invoke<Request>("load_request", { path });
}

export function saveRequest(path: string, request: Request) {
  return invoke<void>("save_request", { path, request });
}

export async function pickFileToOpen(): Promise<string | null> {
  const picked = await open({ multiple: false, directory: false, filters: FILTERS });
  return typeof picked === "string" ? picked : null;
}

export function pickFileToSave(suggestedName: string): Promise<string | null> {
  return save({ defaultPath: suggestedName, filters: FILTERS });
}
