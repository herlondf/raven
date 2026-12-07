// Espelha os tipos do raven-core (crates/raven-core/src/model.rs e http.rs).

export interface Body {
  json?: string;
  text?: string;
}

export interface Scripts {
  pre?: string;
  post?: string;
}

export interface Request {
  name: string;
  method: string;
  url: string;
  headers: Record<string, string>;
  body?: Body;
  scripts?: Scripts;
}

export interface Header {
  name: string;
  value: string;
}

export interface Response {
  status: number;
  status_text: string;
  headers: Header[];
  body: string;
  size: number;
  elapsed_ms: number;
}

export interface Row {
  key: string;
  value: string;
}

export type BodyMode = "none" | "json" | "text";

export const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
