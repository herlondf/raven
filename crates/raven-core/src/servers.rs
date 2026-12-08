//! Mock, webhook e monitors: rodam dentro do app e param quando ele fecha.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::Error;
use crate::mock::{MockConfig, MockStatus};
use crate::monitor::{MIN_INTERVAL_SECS, MonitorConfig, MonitorResult, MonitorState};
use crate::session::{Event, Session};
use crate::webhook::{WebhookConfig, WebhookEvent, WebhookStatus};

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

struct Running {
    port: u16,
    shutdown: Option<oneshot::Sender<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

#[derive(Default)]
pub struct Servers {
    mock: Option<Running>,
    webhook: Option<Running>,
    pub(crate) webhook_seq: u64,
    pub(crate) webhook_events: VecDeque<WebhookEvent>,
    monitors: HashMap<String, JoinHandle<()>>,
    monitor_results: HashMap<String, VecDeque<MonitorResult>>,
}

impl Servers {
    /// Para tudo (workspace fechado ou trocado).
    pub(crate) fn stop_all(&mut self) {
        self.mock = None;
        self.webhook = None;
        for (_, h) in self.monitors.drain() {
            h.abort();
        }
        self.monitor_results.clear();
        self.webhook_events.clear();
    }
}

async fn serve(
    session: &Arc<Session>,
    port: u16,
    handler: axum::Router<Arc<Session>>,
) -> Result<Running, Error> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| Error::Other(format!("não foi possível usar a porta {port}: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| Error::Other(e.to_string()))?
        .port();
    let (tx, rx) = oneshot::channel::<()>();
    let app = handler.with_state(session.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = rx.await;
            })
            .await;
    });
    Ok(Running {
        port,
        shutdown: Some(tx),
    })
}

impl Session {
    // ---------- mock ----------

    /// Sobe o mock. Sem `port`, usa a do `raven.yaml` (ou uma livre).
    /// Com `port`, grava no `raven.yaml`.
    pub async fn start_mock(self: &Arc<Self>, port: Option<u16>) -> Result<MockStatus, Error> {
        let ws = self.workspace()?;
        let wanted = port
            .or(ws.config.mock.as_ref().map(|m| m.port))
            .unwrap_or(0);
        self.servers.lock().unwrap().mock = None;
        let running = serve(
            self,
            wanted,
            axum::Router::new().fallback(crate::mock::handle),
        )
        .await?;
        if let Some(p) = port {
            self.update_config(|c| c.mock = Some(MockConfig { port: p }))?;
        }
        self.servers.lock().unwrap().mock = Some(running);
        let status = self.mock_status()?;
        self.emit(Event::Mock {
            status: status.clone(),
        });
        Ok(status)
    }

    pub fn stop_mock(&self) -> Result<MockStatus, Error> {
        self.servers.lock().unwrap().mock = None;
        let status = self.mock_status()?;
        self.emit(Event::Mock {
            status: status.clone(),
        });
        Ok(status)
    }

    pub fn mock_status(&self) -> Result<MockStatus, Error> {
        let ws = self.workspace()?;
        let port = self.servers.lock().unwrap().mock.as_ref().map(|m| m.port);
        Ok(MockStatus {
            running: port.is_some(),
            port,
            url: port.map(|p| format!("http://127.0.0.1:{p}")),
            routes: crate::mock::routes(&ws)?,
        })
    }

    // ---------- webhook ----------

    pub async fn start_webhook(
        self: &Arc<Self>,
        port: Option<u16>,
    ) -> Result<WebhookStatus, Error> {
        let ws = self.workspace()?;
        let wanted = port
            .or(ws.config.webhook.as_ref().map(|w| w.port))
            .unwrap_or(0);
        self.servers.lock().unwrap().webhook = None;
        let running = serve(
            self,
            wanted,
            axum::Router::new().fallback(crate::webhook::handle),
        )
        .await?;
        if let Some(p) = port {
            self.update_config(|c| c.webhook = Some(WebhookConfig { port: p }))?;
        }
        self.servers.lock().unwrap().webhook = Some(running);
        let status = self.webhook_status();
        self.emit(Event::Webhook {
            status: status.clone(),
        });
        Ok(status)
    }

    pub fn stop_webhook(&self) -> WebhookStatus {
        self.servers.lock().unwrap().webhook = None;
        let status = self.webhook_status();
        self.emit(Event::Webhook {
            status: status.clone(),
        });
        status
    }

    pub fn webhook_status(&self) -> WebhookStatus {
        let port = self
            .servers
            .lock()
            .unwrap()
            .webhook
            .as_ref()
            .map(|w| w.port);
        WebhookStatus {
            running: port.is_some(),
            port,
            url: port.map(|p| format!("http://127.0.0.1:{p}")),
        }
    }

    /// Mais recentes primeiro.
    pub fn webhook_events(&self) -> Vec<WebhookEvent> {
        self.servers
            .lock()
            .unwrap()
            .webhook_events
            .iter()
            .cloned()
            .collect()
    }

    pub fn clear_webhook_events(&self) {
        self.servers.lock().unwrap().webhook_events.clear();
    }

    // ---------- monitors ----------

    pub fn monitors(&self) -> Result<Vec<MonitorState>, Error> {
        let ws = self.workspace()?;
        let servers = self.servers.lock().unwrap();
        Ok(ws
            .config
            .monitors
            .iter()
            .map(|c| {
                // Com histórico, as rodadas vêm do banco (sobrevivem ao app fechar).
                let stored = self.history.lock().unwrap().as_ref().and_then(|h| {
                    h.monitor_runs(Some(&ws.root), &c.name, crate::monitor::SHOWN)
                        .ok()
                });
                let results = stored.unwrap_or_else(|| {
                    servers
                        .monitor_results
                        .get(&c.name)
                        .map(|r| r.iter().cloned().collect())
                        .unwrap_or_default()
                });
                MonitorState {
                    config: c.clone(),
                    running: servers.monitors.contains_key(&c.name),
                    stats: crate::monitor::stats(&results),
                    results,
                }
            })
            .collect())
    }

    /// Cria ou troca (pelo nome) e reinicia os agendamentos.
    pub fn save_monitor(self: &Arc<Self>, cfg: MonitorConfig) -> Result<(), Error> {
        if cfg.name.trim().is_empty() {
            return Err(Error::Other("monitor sem nome".into()));
        }
        if cfg.interval_secs < MIN_INTERVAL_SECS {
            return Err(Error::Other(format!(
                "intervalo mínimo é {MIN_INTERVAL_SECS} s"
            )));
        }
        self.workspace()?.requests_in(&cfg.target)?;
        self.update_config(
            |c| match c.monitors.iter_mut().find(|m| m.name == cfg.name) {
                Some(m) => *m = cfg.clone(),
                None => c.monitors.push(cfg.clone()),
            },
        )?;
        self.restart_monitors();
        Ok(())
    }

    pub fn delete_monitor(self: &Arc<Self>, name: &str) -> Result<(), Error> {
        let mut found = false;
        self.update_config(|c| {
            let before = c.monitors.len();
            c.monitors.retain(|m| m.name != name);
            found = c.monitors.len() != before;
        })?;
        if !found {
            return Err(Error::NotFound(format!("monitor {name}")));
        }
        self.servers.lock().unwrap().monitor_results.remove(name);
        let root = self.info().map(|i| i.root);
        if let (Some(h), Some(root)) = (self.history.lock().unwrap().as_ref(), root) {
            let _ = h.delete_monitor_runs(Some(&root), name);
        }
        self.restart_monitors();
        Ok(())
    }

    /// Roda o monitor agora, fora do agendamento.
    pub async fn run_monitor(&self, name: &str) -> Result<MonitorResult, Error> {
        let cfg = self
            .workspace()?
            .config
            .monitors
            .iter()
            .find(|m| m.name == name)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("monitor {name}")))?;
        let result = match self.run_quiet(&cfg.target, cfg.environment.clone()).await {
            Ok(r) => {
                let summary = r.items.iter().find(|i| !i.passed).map(|i| {
                    let why = i.error.clone().or_else(|| {
                        i.tests
                            .iter()
                            .find(|t| !t.passed)
                            .map(|t| format!("{}: {}", t.name, t.error.clone().unwrap_or_default()))
                    });
                    format!("{} — {}", i.name, why.unwrap_or_default())
                });
                MonitorResult {
                    monitor: cfg.name.clone(),
                    ts: now_ms(),
                    passed: r.passed,
                    requests: r.requests,
                    failed_requests: r.failed_requests,
                    failed_tests: r.failed_tests,
                    duration_ms: r.duration_ms,
                    summary,
                    error: None,
                    timings: r
                        .items
                        .iter()
                        .map(|i| crate::monitor::RequestTiming {
                            path: i.path.clone(),
                            name: i.name.clone(),
                            elapsed_ms: i.elapsed_ms,
                            passed: i.passed,
                        })
                        .collect(),
                }
            }
            Err(e) => MonitorResult {
                monitor: cfg.name.clone(),
                ts: now_ms(),
                passed: false,
                requests: 0,
                failed_requests: 0,
                failed_tests: 0,
                duration_ms: 0,
                summary: Some(e.to_string()),
                error: Some(e.to_string()),
                timings: Vec::new(),
            },
        };
        let root = self.info().map(|i| i.root);
        if let (Some(h), Some(root)) = (self.history.lock().unwrap().as_ref(), root) {
            // Histórico é auxiliar: erro ao gravar não para o monitor.
            let _ = h.record_monitor(Some(&root), &result);
        }
        {
            let mut s = self.servers.lock().unwrap();
            let list = s.monitor_results.entry(cfg.name.clone()).or_default();
            list.push_front(result.clone());
            list.truncate(crate::monitor::KEEP);
        }
        self.emit(Event::MonitorResult {
            result: result.clone(),
        });
        Ok(result)
    }

    /// Reagenda os monitors ligados do workspace aberto.
    pub fn restart_monitors(self: &Arc<Self>) {
        let mut servers = self.servers.lock().unwrap();
        for (_, h) in servers.monitors.drain() {
            h.abort();
        }
        let Ok(ws) = self.workspace() else { return };
        let Ok(rt) = tokio::runtime::Handle::try_current() else {
            return;
        };
        for cfg in ws.config.monitors.iter().filter(|m| m.enabled) {
            let session = Arc::downgrade(self);
            let name = cfg.name.clone();
            let every = Duration::from_secs(cfg.interval_secs.max(MIN_INTERVAL_SECS));
            let handle = rt.spawn(async move {
                let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + every, every);
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    tick.tick().await;
                    let Some(s) = session.upgrade() else { return };
                    let _ = s.run_monitor(&name).await;
                }
            });
            servers.monitors.insert(cfg.name.clone(), handle);
        }
    }

    pub(crate) fn stop_servers(&self) {
        self.servers.lock().unwrap().stop_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{echo_server, tempdir};
    use crate::{Example, Request, Scripts};

    fn session() -> Arc<Session> {
        let s = Session::new();
        s.create_workspace(&tempdir("servers"), "T").unwrap();
        s
    }

    fn with_example(name: &str, method: &str, url: &str, ex: &[(&str, u16, &str)]) -> Request {
        Request {
            name: name.into(),
            method: method.into(),
            url: url.into(),
            examples: ex
                .iter()
                .map(|(n, st, b)| Example {
                    name: n.to_string(),
                    status: *st,
                    headers: Default::default(),
                    body: b.to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn mock_responde_com_exemplos() {
        let s = session();
        s.create_request(
            "",
            &with_example(
                "Lista",
                "GET",
                "{{base_url}}/users",
                &[("ok", 200, "[1,2]")],
            ),
        )
        .unwrap();
        s.create_request(
            "",
            &with_example(
                "Um",
                "GET",
                "{{base_url}}/users/:id",
                &[("achou", 200, r#"{"id":7}"#), ("sumiu", 404, "não existe")],
            ),
        )
        .unwrap();
        s.create_request(
            "",
            &with_example("Fixo", "GET", "{{base_url}}/users/me", &[("eu", 200, "eu")]),
        )
        .unwrap();

        let st = s.start_mock(None).await.unwrap();
        assert_eq!(st.routes.len(), 3);
        let url = st.url.unwrap();
        let c = reqwest::Client::new();

        let r = c.get(format!("{url}/users")).send().await.unwrap();
        assert_eq!(r.headers()["content-type"], "application/json");
        assert_eq!(r.text().await.unwrap(), "[1,2]");

        let r = c.get(format!("{url}/users/42")).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.text().await.unwrap(), r#"{"id":7}"#);

        let r = c
            .get(format!("{url}/users/42"))
            .header("X-Raven-Example", "sumiu")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404);

        // Rota fixa ganha da rota com parâmetro.
        let r = c.get(format!("{url}/users/me")).send().await.unwrap();
        assert_eq!(r.text().await.unwrap(), "eu");

        let r = c.post(format!("{url}/users")).send().await.unwrap();
        assert_eq!(r.status(), 404);
        assert!(
            r.text()
                .await
                .unwrap()
                .contains("nenhum exemplo para POST /users")
        );

        s.stop_mock().unwrap();
        assert!(c.get(format!("{url}/users")).send().await.is_err());
    }

    #[tokio::test]
    async fn webhook_guarda_o_que_chega() {
        let s = session();
        let st = s.start_webhook(None).await.unwrap();
        let url = st.url.unwrap();
        let c = reqwest::Client::new();
        let r = c
            .post(format!("{url}/github/push?x=1"))
            .header("X-Event", "push")
            .body("{\"ref\":\"main\"}")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        c.get(format!("{url}/ping")).send().await.unwrap();
        let ev = s.webhook_events();
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0].path, "/ping");
        assert_eq!(ev[1].method, "POST");
        assert_eq!(ev[1].query.as_deref(), Some("x=1"));
        assert_eq!(ev[1].body, "{\"ref\":\"main\"}");
        assert!(
            ev[1]
                .headers
                .iter()
                .any(|h| h.name == "x-event" && h.value == "push")
        );
        s.stop_webhook();
        assert!(!s.webhook_status().running);
    }

    #[tokio::test]
    async fn rodadas_do_monitor_ficam_no_banco() {
        let s = session();
        let db = crate::testutil::tempdir("mon").join("h.db");
        s.enable_history(&db).unwrap();
        let base = echo_server().await;
        s.create_request(
            "",
            &Request {
                name: "Saúde".into(),
                url: format!("{base}/status/200"),
                ..Default::default()
            },
        )
        .unwrap();
        s.save_monitor(MonitorConfig {
            name: "saude".into(),
            target: "".into(),
            environment: None,
            interval_secs: 3600,
            enabled: false,
        })
        .unwrap();
        for _ in 0..3 {
            s.run_monitor("saude").await.unwrap();
        }
        let m = &s.monitors().unwrap()[0];
        assert_eq!(m.results.len(), 3);
        assert_eq!(m.results[0].timings[0].name, "Saúde");
        assert_eq!((m.stats.runs, m.stats.uptime), (3, 100.0));
        assert_eq!(m.stats.requests[0].runs, 3);
        // Sem a memória (app reaberto), continuam lá.
        s.servers.lock().unwrap().monitor_results.clear();
        assert_eq!(s.monitors().unwrap()[0].results.len(), 3);
        s.delete_monitor("saude").unwrap();
        s.save_monitor(MonitorConfig {
            name: "saude".into(),
            target: "".into(),
            environment: None,
            interval_secs: 3600,
            enabled: false,
        })
        .unwrap();
        assert!(
            s.monitors().unwrap()[0].results.is_empty(),
            "apagar limpa as rodadas"
        );
    }

    #[tokio::test]
    async fn monitor_roda_no_intervalo_e_avisa_falha() {
        let s = session();
        let base = echo_server().await;
        let req = Request {
            name: "Saúde".into(),
            url: format!("{base}/status/503"),
            scripts: Some(Scripts {
                pre: None,
                post: Some("expect(res.status).toBe(200)".into()),
            }),
            ..Default::default()
        };
        s.create_request("", &req).unwrap();
        let results = Arc::new(std::sync::Mutex::new(Vec::new()));
        let r2 = results.clone();
        s.subscribe(Arc::new(move |e| {
            if let Event::MonitorResult { result } = e {
                r2.lock().unwrap().push(result.clone());
            }
        }));
        assert!(
            s.save_monitor(MonitorConfig {
                name: "rápido".into(),
                target: "".into(),
                environment: None,
                interval_secs: 1,
                enabled: true,
            })
            .is_err(),
            "intervalo abaixo do mínimo"
        );
        s.save_monitor(MonitorConfig {
            name: "saude".into(),
            target: "".into(),
            environment: None,
            interval_secs: MIN_INTERVAL_SECS,
            enabled: true,
        })
        .unwrap();
        assert!(s.monitors().unwrap()[0].running);

        // Roda na hora, fora do agendamento.
        let r = s.run_monitor("saude").await.unwrap();
        assert!(!r.passed);
        assert!(r.summary.unwrap().contains("Saúde"));

        // E depois sozinho, no intervalo.
        tokio::time::sleep(Duration::from_secs(MIN_INTERVAL_SECS) + Duration::from_millis(1500))
            .await;
        assert!(results.lock().unwrap().len() >= 2);
        assert!(s.monitors().unwrap()[0].results.len() >= 2);

        s.delete_monitor("saude").unwrap();
        assert!(s.monitors().unwrap().is_empty());
    }
}
