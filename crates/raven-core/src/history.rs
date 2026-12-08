//! Histórico de requisições em SQLite. Um arquivo para o app inteiro,
//! separado por workspace (`""` = requisições avulsas).

use std::path::Path;

use rusqlite::{Connection, params};
use serde::Serialize;

use crate::Error;
use crate::session::SendOutcome;

/// Por workspace. Os mais antigos saem.
const KEEP: i64 = 1000;

pub struct History {
    conn: Connection,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryEntry {
    pub id: i64,
    /// Milissegundos desde 1970.
    pub ts: i64,
    pub path: Option<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub elapsed_ms: Option<u64>,
    pub error: Option<String>,
    pub passed: bool,
}

fn db_err(e: rusqlite::Error) -> Error {
    Error::Other(format!("histórico: {e}"))
}

fn ws_key(root: Option<&Path>) -> String {
    root.map(|r| r.display().to_string()).unwrap_or_default()
}

impl History {
    pub fn open(path: &Path) -> Result<Self, Error> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let conn = Connection::open(path).map_err(db_err)?;
        Self::init(conn)
    }

    pub fn in_memory() -> Result<Self, Error> {
        Self::init(Connection::open_in_memory().map_err(db_err)?)
    }

    fn init(conn: Connection) -> Result<Self, Error> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS history (
                 id INTEGER PRIMARY KEY,
                 ts INTEGER NOT NULL,
                 workspace TEXT NOT NULL,
                 path TEXT,
                 name TEXT NOT NULL,
                 method TEXT NOT NULL,
                 url TEXT NOT NULL,
                 status INTEGER,
                 elapsed_ms INTEGER,
                 error TEXT,
                 passed INTEGER NOT NULL,
                 outcome TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS history_ws ON history (workspace, id);
             CREATE TABLE IF NOT EXISTS monitor_runs (
                 id INTEGER PRIMARY KEY,
                 workspace TEXT NOT NULL,
                 monitor TEXT NOT NULL,
                 ts INTEGER NOT NULL,
                 result TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS monitor_runs_ws ON monitor_runs (workspace, monitor, id);",
        )
        .map_err(db_err)?;
        Ok(Self { conn })
    }

    pub fn record(&self, root: Option<&Path>, o: &SendOutcome) -> Result<(), Error> {
        let ws = ws_key(root);
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let (method, url) = o
            .sent
            .as_ref()
            .map(|s| (s.method.clone(), s.url.clone()))
            .unwrap_or_default();
        let outcome = serde_json::to_string(o).map_err(|e| Error::Other(e.to_string()))?;
        self.conn
            .execute(
                "INSERT INTO history (ts, workspace, path, name, method, url, status, elapsed_ms, error, passed, outcome)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    ts,
                    ws,
                    o.path,
                    o.name,
                    method,
                    url,
                    o.response.as_ref().map(|r| r.status),
                    o.response.as_ref().map(|r| r.elapsed_ms as i64),
                    o.error,
                    o.passed(),
                    outcome
                ],
            )
            .map_err(db_err)?;
        self.conn
            .execute(
                "DELETE FROM history WHERE workspace = ?1 AND id NOT IN
                 (SELECT id FROM history WHERE workspace = ?1 ORDER BY id DESC LIMIT ?2)",
                params![ws, KEEP],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// Mais recentes primeiro.
    pub fn list(&self, root: Option<&Path>, limit: usize) -> Result<Vec<HistoryEntry>, Error> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, ts, path, name, method, url, status, elapsed_ms, error, passed
                 FROM history WHERE workspace = ?1 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![ws_key(root), limit as i64], |r| {
                Ok(HistoryEntry {
                    id: r.get(0)?,
                    ts: r.get(1)?,
                    path: r.get(2)?,
                    name: r.get(3)?,
                    method: r.get(4)?,
                    url: r.get(5)?,
                    status: r.get(6)?,
                    elapsed_ms: r.get::<_, Option<i64>>(7)?.map(|v| v as u64),
                    error: r.get(8)?,
                    passed: r.get(9)?,
                })
            })
            .map_err(db_err)?;
        rows.collect::<Result<_, _>>().map_err(db_err)
    }

    /// O resultado completo (requisição enviada, resposta, testes) de um item.
    pub fn get(&self, id: i64) -> Result<serde_json::Value, Error> {
        let text: String = self
            .conn
            .query_row("SELECT outcome FROM history WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .map_err(|_| Error::NotFound(format!("histórico {id}")))?;
        serde_json::from_str(&text).map_err(|e| Error::Other(e.to_string()))
    }

    /// Guarda a rodada de um monitor (fica o bastante para os gráficos).
    pub fn record_monitor(
        &self,
        root: Option<&Path>,
        r: &crate::monitor::MonitorResult,
    ) -> Result<(), Error> {
        let ws = ws_key(root);
        let json = serde_json::to_string(r).map_err(|e| Error::Other(e.to_string()))?;
        self.conn
            .execute(
                "INSERT INTO monitor_runs (workspace, monitor, ts, result) VALUES (?1, ?2, ?3, ?4)",
                params![ws, r.monitor, r.ts, json],
            )
            .map_err(db_err)?;
        self.conn
            .execute(
                "DELETE FROM monitor_runs WHERE workspace = ?1 AND monitor = ?2 AND id NOT IN
                 (SELECT id FROM monitor_runs WHERE workspace = ?1 AND monitor = ?2 ORDER BY id DESC LIMIT ?3)",
                params![ws, r.monitor, crate::monitor::KEEP_STORED as i64],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// Mais recentes primeiro.
    pub fn monitor_runs(
        &self,
        root: Option<&Path>,
        monitor: &str,
        limit: usize,
    ) -> Result<Vec<crate::monitor::MonitorResult>, Error> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT result FROM monitor_runs WHERE workspace = ?1 AND monitor = ?2
                 ORDER BY id DESC LIMIT ?3",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![ws_key(root), monitor, limit as i64], |r| {
                r.get::<_, String>(0)
            })
            .map_err(db_err)?;
        Ok(rows
            .filter_map(|t| t.ok())
            .filter_map(|t| serde_json::from_str(&t).ok())
            .collect())
    }

    pub fn delete_monitor_runs(&self, root: Option<&Path>, monitor: &str) -> Result<(), Error> {
        self.conn
            .execute(
                "DELETE FROM monitor_runs WHERE workspace = ?1 AND monitor = ?2",
                params![ws_key(root), monitor],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub fn clear(&self, root: Option<&Path>) -> Result<(), Error> {
        self.conn
            .execute("DELETE FROM history WHERE workspace = ?1", [ws_key(root)])
            .map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(name: &str, status: u16) -> SendOutcome {
        SendOutcome {
            path: Some(format!("{name}.yaml")),
            name: name.into(),
            environment: None,
            sent: Some(crate::session::SentRequest {
                method: "GET".into(),
                url: "http://x".into(),
                headers: Default::default(),
                body: None,
            }),
            response: Some(crate::http::Response {
                status,
                status_text: String::new(),
                headers: vec![],
                body: "{}".into(),
                size: 2,
                elapsed_ms: 5,
                body_base64: None,
            }),
            error: None,
            tests: vec![],
            logs: vec![],
        }
    }

    #[test]
    fn grava_lista_e_separa_por_workspace() {
        let h = History::in_memory().unwrap();
        let a = Path::new("/ws/a");
        h.record(Some(a), &outcome("um", 200)).unwrap();
        h.record(Some(a), &outcome("dois", 404)).unwrap();
        h.record(None, &outcome("avulsa", 200)).unwrap();
        let list = h.list(Some(a), 10).unwrap();
        let names: Vec<_> = list.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["dois", "um"]);
        assert_eq!(list[0].status, Some(404));
        assert_eq!(h.list(None, 10).unwrap().len(), 1);
        assert_eq!(h.get(list[0].id).unwrap()["response"]["status"], 404);
        h.clear(Some(a)).unwrap();
        assert!(h.list(Some(a), 10).unwrap().is_empty());
        assert_eq!(h.list(None, 10).unwrap().len(), 1);
    }
}
