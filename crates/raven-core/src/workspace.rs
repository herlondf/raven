//! Workspace: uma pasta com `raven.yaml`, `environments/` e `collections/`.
//!
//! Caminhos de requisição e pasta são relativos a `collections/`, com `/`
//! (ex.: `usuarios/criar.yaml`). A raiz das collections é `""`.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::file::{read_yaml, slugify, write_yaml};
use crate::{Error, Request, Scripts};

pub const CONFIG_FILE: &str = "raven.yaml";
pub const FOLDER_FILE: &str = "_folder.yaml";
const COLLECTIONS: &str = "collections";
const ENVIRONMENTS: &str = "environments";

/// Uma camada de variáveis: (origem, pares chave/valor).
pub type VarLayer = (String, Vec<(String, String)>);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceConfig {
    #[serde(default)]
    pub name: String,
    /// Valem para todas as requisições. Ambiente e pasta têm prioridade.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub variables: IndexMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub monitors: Vec<crate::monitor::MonitorConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mock: Option<crate::mock::MockConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook: Option<crate::webhook::WebhookConfig>,
    #[serde(default, skip_serializing_if = "NetworkConfig::is_default")]
    pub network: NetworkConfig,
}

/// Rede do workspace: proxy, TLS e timeout padrão.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetworkConfig {
    /// `http://host:porta` ou `socks5://host:porta`. Vazio = sem proxy
    /// (as variáveis HTTP_PROXY/HTTPS_PROXY do sistema continuam valendo).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub proxy: String,
    /// `false` aceita certificado inválido ou autoassinado (só para desenvolvimento).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub verify_tls: bool,
    /// Certificado de CA extra (PEM), para servidores com CA própria.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ca_cert: String,
    #[serde(
        default = "default_timeout",
        skip_serializing_if = "is_default_timeout"
    )]
    pub timeout_ms: u64,
    /// Guarda os cookies que os servidores mandam e devolve nas próximas.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub cookies: bool,
    /// Certificados de cliente (mTLS), por host.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub certificates: Vec<ClientCert>,
}

/// Certificado de cliente para um host. Caminhos relativos ao workspace.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClientCert {
    /// `api.exemplo.com`, `api.exemplo.com:8443` ou `*.exemplo.com`.
    pub host: String,
    /// Certificado em PEM (pode ter a chave junto).
    pub cert: String,
    /// Chave privada em PEM, se não estiver no arquivo do certificado.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
}

impl ClientCert {
    /// O host da URL (com ou sem porta) bate com o deste certificado.
    pub fn matches(&self, host: &str, port: Option<u16>) -> bool {
        let want = self.host.trim().to_ascii_lowercase();
        let host = host.to_ascii_lowercase();
        let (wh, wp) = match want.rsplit_once(':') {
            Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => {
                (h.to_string(), p.parse::<u16>().ok())
            }
            _ => (want.clone(), None),
        };
        let host_ok = match wh.strip_prefix("*.") {
            Some(base) => host.ends_with(&format!(".{base}")),
            None => wh == host,
        };
        host_ok && (wp.is_none() || wp == port)
    }
}

fn yes() -> bool {
    true
}
fn is_true(b: &bool) -> bool {
    *b
}
fn default_timeout() -> u64 {
    60_000
}
fn is_default_timeout(t: &u64) -> bool {
    *t == default_timeout()
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            proxy: String::new(),
            verify_tls: true,
            ca_cert: String::new(),
            timeout_ms: default_timeout(),
            cookies: true,
            certificates: Vec::new(),
        }
    }
}

impl NetworkConfig {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// `_folder.yaml`: o que a pasta passa para as requisições dentro dela.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FolderConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub variables: IndexMap<String, String>,
    /// Entram na requisição quando ela não define o mesmo header.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub headers: IndexMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scripts: Option<Scripts>,
    /// Vale para as requisições (e subpastas) que não definem a própria.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<crate::Auth>,
    /// Documentação da pasta em Markdown.
    #[serde(
        default,
        alias = "description",
        skip_serializing_if = "Option::is_none"
    )]
    pub docs: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Node {
    Folder {
        name: String,
        path: String,
        children: Vec<Node>,
    },
    Request {
        name: String,
        method: String,
        path: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Environment {
    pub name: String,
    pub variables: Vec<EnvVar>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvVar {
    pub key: String,
    pub value: String,
    /// Fica em `<nome>.secret.yaml`, fora do git.
    #[serde(default)]
    pub secret: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct EnvFile {
    #[serde(default)]
    variables: IndexMap<String, String>,
}

/// O que uma requisição herda das pastas, já na ordem de aplicação.
#[derive(Debug, Clone, Default)]
pub struct Inherited {
    pub variables: HashMap<String, String>,
    pub headers: IndexMap<String, String>,
    /// Da raiz para a pasta mais próxima.
    pub scripts: Vec<Scripts>,
    /// Da pasta mais próxima que define uma, e o nome dela.
    pub auth: Option<(crate::Auth, String)>,
}

#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
    pub config: WorkspaceConfig,
}

impl Workspace {
    /// Cria a estrutura de um workspace novo. Falha se já existir `raven.yaml`.
    pub fn init(root: &Path, name: &str) -> Result<Self, Error> {
        let config_path = root.join(CONFIG_FILE);
        if config_path.exists() {
            return Err(Error::AlreadyExists(config_path.display().to_string()));
        }
        for dir in [root.join(COLLECTIONS), root.join(ENVIRONMENTS)] {
            std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        }
        let gitignore = root.join(".gitignore");
        if !gitignore.exists() {
            std::fs::write(&gitignore, "*.secret.yaml\n").map_err(|e| Error::io(&gitignore, e))?;
        }
        let config = WorkspaceConfig {
            name: name.into(),
            ..Default::default()
        };
        write_yaml(&config_path, &config)?;
        Ok(Self {
            root: root.into(),
            config,
        })
    }

    pub fn open(root: &Path) -> Result<Self, Error> {
        let config_path = root.join(CONFIG_FILE);
        if !config_path.is_file() {
            return Err(Error::NotAWorkspace(root.into()));
        }
        let mut config: WorkspaceConfig = read_yaml(&config_path)?;
        if config.name.is_empty() {
            config.name = root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        Ok(Self {
            root: root.into(),
            config,
        })
    }

    pub fn save_config(&self) -> Result<(), Error> {
        write_yaml(&self.root.join(CONFIG_FILE), &self.config)
    }

    fn collections(&self) -> PathBuf {
        self.root.join(COLLECTIONS)
    }

    fn environments(&self) -> PathBuf {
        self.root.join(ENVIRONMENTS)
    }

    /// Caminho absoluto de um item, recusando `..` e caminho absoluto.
    pub fn resolve(&self, rel: &str) -> Result<PathBuf, Error> {
        let rel_path = Path::new(rel);
        if rel_path
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(Error::InvalidPath(rel.into()));
        }
        Ok(self.collections().join(rel_path))
    }

    fn rel_of(&self, abs: &Path) -> String {
        abs.strip_prefix(self.collections())
            .unwrap_or(abs)
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/")
    }

    // ---------- árvore ----------

    pub fn tree(&self) -> Result<Vec<Node>, Error> {
        let dir = self.collections();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        self.read_dir(&dir)
    }

    fn read_dir(&self, dir: &Path) -> Result<Vec<Node>, Error> {
        let mut folders = Vec::new();
        let mut requests = Vec::new();
        let entries = std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))?;
        for entry in entries {
            let entry = entry.map_err(|e| Error::io(dir, e))?;
            let path = entry.path();
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if file_name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                let cfg = self.folder_config_abs(&path).unwrap_or_default();
                folders.push(Node::Folder {
                    name: cfg.name.unwrap_or_else(|| file_name.clone()),
                    path: self.rel_of(&path),
                    children: self.read_dir(&path)?,
                });
            } else if is_request_file(&file_name) {
                // Arquivo com erro ainda aparece, para dar para abrir e corrigir.
                let (name, method) = match read_yaml::<Request>(&path) {
                    Ok(r) if !r.name.is_empty() => (r.name, r.method.to_uppercase()),
                    Ok(r) => (stem(&file_name), r.method.to_uppercase()),
                    Err(_) => (stem(&file_name), "?".into()),
                };
                requests.push(Node::Request {
                    name,
                    method,
                    path: self.rel_of(&path),
                });
            }
        }
        let key = |n: &Node| match n {
            Node::Folder { name, .. } | Node::Request { name, .. } => name.to_lowercase(),
        };
        folders.sort_by_key(key);
        requests.sort_by_key(key);
        folders.extend(requests);
        Ok(folders)
    }

    /// Todas as requisições de uma pasta, recursivo, na ordem da árvore.
    pub fn requests_in(&self, folder_rel: &str) -> Result<Vec<String>, Error> {
        let abs = self.resolve(folder_rel)?;
        if abs.is_file() {
            return Ok(vec![folder_rel.into()]);
        }
        if !abs.is_dir() {
            return Err(Error::NotFound(folder_rel.into()));
        }
        fn walk(nodes: &[Node], out: &mut Vec<String>) {
            for n in nodes {
                match n {
                    Node::Folder { children, .. } => walk(children, out),
                    Node::Request { path, .. } => out.push(path.clone()),
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.read_dir(&abs)?, &mut out);
        Ok(out)
    }

    // ---------- requisições e pastas ----------

    pub fn read_request(&self, rel: &str) -> Result<Request, Error> {
        let abs = self.resolve(rel)?;
        if !abs.is_file() {
            return Err(Error::NotFound(rel.into()));
        }
        read_yaml(&abs)
    }

    pub fn write_request(&self, rel: &str, req: &Request) -> Result<(), Error> {
        if !is_request_file(rel.rsplit('/').next().unwrap_or(rel)) {
            return Err(Error::InvalidPath(rel.into()));
        }
        write_yaml(&self.resolve(rel)?, req)
    }

    /// Cria `<pasta>/<slug>.yaml` e devolve o caminho.
    pub fn create_request(&self, folder_rel: &str, req: &Request) -> Result<String, Error> {
        let dir = self.resolve(folder_rel)?;
        std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        let abs = unique(&dir, &slugify(&req.name), ".yaml");
        write_yaml(&abs, req)?;
        Ok(self.rel_of(&abs))
    }

    pub fn create_folder(&self, parent_rel: &str, name: &str) -> Result<String, Error> {
        let parent = self.resolve(parent_rel)?;
        let abs = unique(&parent, &slugify(name), "");
        std::fs::create_dir_all(&abs).map_err(|e| Error::io(&abs, e))?;
        if slugify(name) != name {
            write_yaml(
                &abs.join(FOLDER_FILE),
                &FolderConfig {
                    name: Some(name.into()),
                    ..Default::default()
                },
            )?;
        }
        Ok(self.rel_of(&abs))
    }

    /// Renomeia requisição (campo `name` e arquivo) ou pasta. Devolve o novo caminho.
    pub fn rename(&self, rel: &str, new_name: &str) -> Result<String, Error> {
        let abs = self.resolve(rel)?;
        let parent = abs.parent().ok_or_else(|| Error::InvalidPath(rel.into()))?;
        if abs.is_file() {
            let mut req: Request = read_yaml(&abs)?;
            req.name = new_name.into();
            let target = if stem(&abs.file_name().unwrap().to_string_lossy()) == slugify(new_name) {
                abs.clone()
            } else {
                unique(parent, &slugify(new_name), ".yaml")
            };
            write_yaml(&target, &req)?;
            if target != abs {
                std::fs::remove_file(&abs).map_err(|e| Error::io(&abs, e))?;
            }
            Ok(self.rel_of(&target))
        } else if abs.is_dir() {
            let mut cfg = self.folder_config_abs(&abs)?;
            let target = if abs.file_name().unwrap().to_string_lossy() == slugify(new_name) {
                abs.clone()
            } else {
                unique(parent, &slugify(new_name), "")
            };
            if target != abs {
                std::fs::rename(&abs, &target).map_err(|e| Error::io(&abs, e))?;
            }
            cfg.name = (slugify(new_name) != new_name).then(|| new_name.into());
            self.write_folder_config_abs(&target, &cfg)?;
            Ok(self.rel_of(&target))
        } else {
            Err(Error::NotFound(rel.into()))
        }
    }

    /// Apaga movendo para a lixeira (`.raven/trash/`, fora do git). Devolve o id
    /// para `restore`. Itens com mais de 7 dias saem da lixeira de vez.
    pub fn delete(&self, rel: &str) -> Result<String, Error> {
        if rel.trim_matches('/').is_empty() {
            return Err(Error::InvalidPath(
                "a raiz das collections não pode ser apagada".into(),
            ));
        }
        let abs = self.resolve(rel)?;
        if !abs.exists() {
            return Err(Error::NotFound(rel.into()));
        }
        let trash = self.trash_dir()?;
        self.purge_trash(&trash);
        let id = format!(
            "{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        );
        let slot = trash.join(&id);
        std::fs::create_dir_all(&slot).map_err(|e| Error::io(&slot, e))?;
        std::fs::write(slot.join("origin"), self.rel_of(&abs)).map_err(|e| Error::io(&slot, e))?;
        let name = abs
            .file_name()
            .ok_or_else(|| Error::InvalidPath(rel.into()))?;
        std::fs::rename(&abs, slot.join(name)).map_err(|e| Error::io(&abs, e))?;
        Ok(id)
    }

    /// Volta da lixeira para o lugar de origem (ou um nome livre ao lado). Devolve o caminho.
    pub fn restore(&self, id: &str) -> Result<String, Error> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
            return Err(Error::InvalidPath(id.into()));
        }
        let slot = self.trash_dir()?.join(id);
        let origin = std::fs::read_to_string(slot.join("origin"))
            .map_err(|_| Error::NotFound(format!("lixeira: {id}")))?;
        let entry = std::fs::read_dir(&slot)
            .map_err(|e| Error::io(&slot, e))?
            .flatten()
            .find(|e| e.file_name() != "origin")
            .ok_or_else(|| Error::NotFound(format!("lixeira: {id}")))?;
        let target = self.resolve(&origin)?;
        let parent = target
            .parent()
            .ok_or_else(|| Error::InvalidPath(origin.clone()))?;
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        let target = if target.exists() {
            let file = target.file_name().unwrap().to_string_lossy().into_owned();
            let is_file = entry.path().is_file();
            let (base, ext) = if is_file {
                (stem(&file), ".yaml")
            } else {
                (file.clone(), "")
            };
            unique(parent, &base, ext)
        } else {
            target
        };
        std::fs::rename(entry.path(), &target).map_err(|e| Error::io(&target, e))?;
        let _ = std::fs::remove_dir_all(&slot);
        Ok(self.rel_of(&target))
    }

    fn trash_dir(&self) -> Result<PathBuf, Error> {
        let dot = self.root.join(".raven");
        let trash = dot.join("trash");
        std::fs::create_dir_all(&trash).map_err(|e| Error::io(&trash, e))?;
        let ignore = dot.join(".gitignore");
        if !ignore.exists() {
            std::fs::write(&ignore, "*\n").map_err(|e| Error::io(&ignore, e))?;
        }
        Ok(trash)
    }

    fn purge_trash(&self, trash: &Path) {
        let week = std::time::Duration::from_secs(7 * 24 * 3600);
        for e in std::fs::read_dir(trash).into_iter().flatten().flatten() {
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > week);
            if old {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }

    /// Move uma requisição ou pasta para dentro de outra pasta (`""` = raiz).
    pub fn move_item(&self, rel: &str, dest_folder: &str) -> Result<String, Error> {
        let from = self.resolve(rel)?;
        if !from.exists() || rel.trim_matches('/').is_empty() {
            return Err(Error::NotFound(rel.into()));
        }
        let dest = self.resolve(dest_folder)?;
        if !dest.is_dir() {
            return Err(Error::NotFound(dest_folder.into()));
        }
        if dest.starts_with(&from) {
            return Err(Error::InvalidPath(
                "uma pasta não pode ir para dentro dela mesma".into(),
            ));
        }
        if from.parent() == Some(dest.as_path()) {
            return Ok(self.rel_of(&from));
        }
        let file = from.file_name().unwrap().to_string_lossy().into_owned();
        let target = if from.is_file() {
            unique(&dest, &stem(&file), ".yaml")
        } else {
            unique(&dest, &file, "")
        };
        std::fs::rename(&from, &target).map_err(|e| Error::io(&from, e))?;
        Ok(self.rel_of(&target))
    }

    /// Cópia ao lado do original, com " (cópia)" no nome.
    pub fn duplicate(&self, rel: &str) -> Result<String, Error> {
        let from = self.resolve(rel)?;
        let parent = from
            .parent()
            .ok_or_else(|| Error::InvalidPath(rel.into()))?;
        if from.is_file() {
            let mut req: Request = read_yaml(&from)?;
            req.name = format!("{} (cópia)", req.name);
            let target = unique(parent, &slugify(&req.name), ".yaml");
            write_yaml(&target, &req)?;
            Ok(self.rel_of(&target))
        } else if from.is_dir() {
            let mut cfg = self.folder_config_abs(&from)?;
            let shown = cfg
                .name
                .clone()
                .unwrap_or_else(|| from.file_name().unwrap().to_string_lossy().into_owned());
            let name = format!("{shown} (cópia)");
            let target = unique(parent, &slugify(&name), "");
            copy_dir(&from, &target)?;
            cfg.name = Some(name);
            self.write_folder_config_abs(&target, &cfg)?;
            Ok(self.rel_of(&target))
        } else {
            Err(Error::NotFound(rel.into()))
        }
    }

    pub fn folder_config(&self, rel: &str) -> Result<FolderConfig, Error> {
        self.folder_config_abs(&self.resolve(rel)?)
    }

    pub fn write_folder_config(&self, rel: &str, cfg: &FolderConfig) -> Result<(), Error> {
        self.write_folder_config_abs(&self.resolve(rel)?, cfg)
    }

    fn folder_config_abs(&self, dir: &Path) -> Result<FolderConfig, Error> {
        let f = dir.join(FOLDER_FILE);
        if f.is_file() {
            read_yaml(&f)
        } else {
            Ok(FolderConfig::default())
        }
    }

    fn write_folder_config_abs(&self, dir: &Path, cfg: &FolderConfig) -> Result<(), Error> {
        let f = dir.join(FOLDER_FILE);
        if *cfg == FolderConfig::default() {
            if f.exists() {
                std::fs::remove_file(&f).map_err(|e| Error::io(&f, e))?;
            }
            return Ok(());
        }
        write_yaml(&f, cfg)
    }

    /// Variáveis, headers e scripts que a requisição herda: workspace, depois
    /// cada pasta da raiz até a dela. A mais próxima ganha.
    pub fn inherited(&self, request_rel: &str) -> Result<Inherited, Error> {
        let mut out = Inherited {
            variables: self.config.variables.clone().into_iter().collect(),
            ..Default::default()
        };
        let parts: Vec<&str> = request_rel.split('/').filter(|p| !p.is_empty()).collect();
        let mut dir = self.collections();
        let mut folders = vec![dir.clone()];
        for part in parts.iter().take(parts.len().saturating_sub(1)) {
            dir = dir.join(part);
            folders.push(dir.clone());
        }
        for f in folders {
            let cfg = self.folder_config_abs(&f)?;
            out.variables.extend(cfg.variables);
            out.headers.extend(cfg.headers);
            if let Some(s) = cfg.scripts.filter(|s| !s.is_empty()) {
                out.scripts.push(s);
            }
            if let Some(a) = cfg.auth.filter(|a| *a != crate::Auth::Inherit) {
                let name = f
                    .strip_prefix(self.collections())
                    .ok()
                    .and_then(|r| r.to_str())
                    .filter(|r| !r.is_empty())
                    .map(|r| r.replace('\\', "/"))
                    .unwrap_or_else(|| "collections".into());
                out.auth = Some((a, name));
            }
        }
        Ok(out)
    }

    /// Camadas de variáveis que valem para uma requisição, da mais fraca para a
    /// mais forte: workspace e depois cada pasta, da raiz até a da requisição.
    pub fn variable_layers(&self, request_rel: Option<&str>) -> Result<Vec<VarLayer>, Error> {
        let mut layers = vec![(
            "workspace".to_string(),
            self.config
                .variables
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        )];
        let Some(rel) = request_rel else {
            return Ok(layers);
        };
        let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
        let mut dir = self.collections();
        let mut folders = vec![(dir.clone(), "collections".to_string())];
        for part in parts.iter().take(parts.len().saturating_sub(1)) {
            dir = dir.join(part);
            folders.push((dir.clone(), (*part).to_string()));
        }
        for (f, slug) in folders {
            let cfg = self.folder_config_abs(&f)?;
            if cfg.variables.is_empty() {
                continue;
            }
            let shown = cfg.name.clone().unwrap_or(slug);
            layers.push((
                format!("pasta {shown}"),
                cfg.variables
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            ));
        }
        Ok(layers)
    }

    // ---------- ambientes ----------

    pub fn list_environments(&self) -> Result<Vec<String>, Error> {
        let dir = self.environments();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&dir).map_err(|e| Error::io(&dir, e))? {
            let entry = entry.map_err(|e| Error::io(&dir, e))?;
            let n = entry.file_name().to_string_lossy().into_owned();
            if n.ends_with(".secret.yaml") {
                continue;
            }
            if let Some(stem) = n.strip_suffix(".yaml").or_else(|| n.strip_suffix(".yml")) {
                names.push(stem.to_string());
            }
        }
        names.sort();
        Ok(names)
    }

    fn env_paths(&self, name: &str) -> Result<(PathBuf, PathBuf), Error> {
        if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
            return Err(Error::InvalidPath(name.into()));
        }
        let dir = self.environments();
        Ok((
            dir.join(format!("{name}.yaml")),
            dir.join(format!("{name}.secret.yaml")),
        ))
    }

    pub fn read_environment(&self, name: &str) -> Result<Environment, Error> {
        let (public, secret) = self.env_paths(name)?;
        if !public.is_file() {
            return Err(Error::NotFound(format!("ambiente {name}")));
        }
        let public: EnvFile = read_yaml(&public)?;
        let secret: EnvFile = if secret.is_file() {
            read_yaml(&secret)?
        } else {
            EnvFile::default()
        };
        let mut variables: Vec<EnvVar> = public
            .variables
            .into_iter()
            .filter(|(k, _)| !secret.variables.contains_key(k))
            .map(|(key, value)| EnvVar {
                key,
                value,
                secret: false,
            })
            .collect();
        variables.extend(secret.variables.into_iter().map(|(key, value)| EnvVar {
            key,
            value,
            secret: true,
        }));
        Ok(Environment {
            name: name.into(),
            variables,
        })
    }

    pub fn write_environment(&self, env: &Environment) -> Result<(), Error> {
        let (public_path, secret_path) = self.env_paths(&env.name)?;
        let mut public = EnvFile::default();
        let mut secret = EnvFile::default();
        for v in env.variables.iter().filter(|v| !v.key.trim().is_empty()) {
            let target = if v.secret { &mut secret } else { &mut public };
            target
                .variables
                .insert(v.key.trim().into(), v.value.clone());
        }
        write_yaml(&public_path, &public)?;
        if secret.variables.is_empty() {
            if secret_path.exists() {
                std::fs::remove_file(&secret_path).map_err(|e| Error::io(&secret_path, e))?;
            }
        } else {
            write_yaml(&secret_path, &secret)?;
        }
        Ok(())
    }

    pub fn delete_environment(&self, name: &str) -> Result<(), Error> {
        let (public, secret) = self.env_paths(name)?;
        if !public.exists() {
            return Err(Error::NotFound(format!("ambiente {name}")));
        }
        std::fs::remove_file(&public).map_err(|e| Error::io(&public, e))?;
        if secret.exists() {
            std::fs::remove_file(&secret).map_err(|e| Error::io(&secret, e))?;
        }
        Ok(())
    }

    /// Variáveis do ambiente num mapa simples (secretas incluídas).
    pub fn environment_vars(&self, name: &str) -> Result<HashMap<String, String>, Error> {
        Ok(self
            .read_environment(name)?
            .variables
            .into_iter()
            .map(|v| (v.key, v.value))
            .collect())
    }
}

fn is_request_file(name: &str) -> bool {
    (name.ends_with(".yaml") || name.ends_with(".yml")) && name != FOLDER_FILE
}

fn stem(file_name: &str) -> String {
    file_name
        .trim_end_matches(".yaml")
        .trim_end_matches(".yml")
        .to_string()
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), Error> {
    std::fs::create_dir_all(to).map_err(|e| Error::io(to, e))?;
    for e in std::fs::read_dir(from)
        .map_err(|e| Error::io(from, e))?
        .flatten()
    {
        let dst = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &dst)?;
        } else {
            std::fs::copy(e.path(), &dst).map_err(|err| Error::io(&dst, err))?;
        }
    }
    Ok(())
}

/// `dir/base.ext`, ou `dir/base-2.ext`, `-3`... se já existir.
fn unique(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{base}{ext}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{base}-{n}{ext}")))
        .find(|p| !p.exists())
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::tempdir;

    fn ws() -> Workspace {
        Workspace::init(&tempdir("ws"), "Teste").unwrap()
    }

    fn req(name: &str, method: &str) -> Request {
        Request {
            name: name.into(),
            method: method.into(),
            url: "{{base_url}}/x".into(),
            ..Default::default()
        }
    }

    #[test]
    fn init_e_open() {
        let w = ws();
        assert!(w.root.join("collections").is_dir());
        assert!(w.root.join("environments").is_dir());
        assert_eq!(
            std::fs::read_to_string(w.root.join(".gitignore")).unwrap(),
            "*.secret.yaml\n"
        );
        let again = Workspace::open(&w.root).unwrap();
        assert_eq!(again.config.name, "Teste");
        assert!(matches!(
            Workspace::init(&w.root, "x"),
            Err(Error::AlreadyExists(_))
        ));
        assert!(matches!(
            Workspace::open(&tempdir("vazio")),
            Err(Error::NotAWorkspace(_))
        ));
    }

    #[test]
    fn arvore_com_pastas_primeiro_e_ordem_alfabetica() {
        let w = ws();
        let users = w.create_folder("", "Usuários").unwrap();
        assert_eq!(users, "usuarios");
        w.create_request(&users, &req("Listar", "GET")).unwrap();
        w.create_request(&users, &req("Criar usuário", "post"))
            .unwrap();
        w.create_request("", &req("Health", "GET")).unwrap();
        let tree = w.tree().unwrap();
        assert_eq!(tree.len(), 2);
        let Node::Folder { name, children, .. } = &tree[0] else {
            panic!()
        };
        assert_eq!(name, "Usuários");
        let names: Vec<_> = children
            .iter()
            .map(|n| match n {
                Node::Request { name, method, path } => format!("{method} {name} {path}"),
                _ => panic!(),
            })
            .collect();
        assert_eq!(
            names,
            [
                "POST Criar usuário usuarios/criar-usuario.yaml",
                "GET Listar usuarios/listar.yaml"
            ]
        );
        assert_eq!(
            w.requests_in("").unwrap(),
            [
                "usuarios/criar-usuario.yaml",
                "usuarios/listar.yaml",
                "health.yaml"
            ]
        );
    }

    #[test]
    fn nomes_repetidos_ganham_sufixo() {
        let w = ws();
        assert_eq!(w.create_request("", &req("A", "GET")).unwrap(), "a.yaml");
        assert_eq!(w.create_request("", &req("A", "GET")).unwrap(), "a-2.yaml");
    }

    #[test]
    fn renomear_e_apagar() {
        let w = ws();
        let p = w.create_request("", &req("Velho", "GET")).unwrap();
        let p2 = w.rename(&p, "Novo nome").unwrap();
        assert_eq!(p2, "novo-nome.yaml");
        assert_eq!(w.read_request(&p2).unwrap().name, "Novo nome");
        assert!(!w.resolve(&p).unwrap().exists());

        let f = w.create_folder("", "pasta").unwrap();
        w.create_request(&f, &req("R", "GET")).unwrap();
        let f2 = w.rename(&f, "Pasta Nova").unwrap();
        assert_eq!(f2, "pasta-nova");
        assert_eq!(w.requests_in(&f2).unwrap(), ["pasta-nova/r.yaml"]);
        w.delete(&f2).unwrap();
        assert!(
            w.tree()
                .unwrap()
                .iter()
                .all(|n| matches!(n, Node::Request { .. }))
        );
        assert!(w.delete("").is_err());
    }

    #[test]
    fn apagar_vai_para_a_lixeira_e_volta() {
        let w = ws();
        let f = w.create_folder("", "Pasta").unwrap();
        let p = w.create_request(&f, &req("Um", "GET")).unwrap();
        let id = w.delete(&f).unwrap();
        assert!(!w.resolve(&f).unwrap().exists());
        assert_eq!(
            std::fs::read_to_string(w.root.join(".raven/.gitignore")).unwrap(),
            "*\n"
        );
        assert_eq!(w.restore(&id).unwrap(), f);
        assert!(w.resolve(&p).unwrap().is_file());
        assert!(w.restore(&id).is_err());
        assert!(w.restore("../x").is_err());
        // Se o nome foi ocupado nesse meio tempo, volta com sufixo.
        let id = w.delete(&p).unwrap();
        w.create_request(&f, &req("Um", "POST")).unwrap();
        assert_eq!(w.restore(&id).unwrap(), "pasta/um-2.yaml");
    }

    #[test]
    fn mover_e_duplicar() {
        let w = ws();
        let a = w.create_folder("", "A").unwrap();
        let b = w.create_folder("", "B").unwrap();
        let p = w.create_request(&a, &req("Req", "GET")).unwrap();
        let moved = w.move_item(&p, &b).unwrap();
        assert_eq!(moved, "b/req.yaml");
        assert_eq!(w.move_item(&moved, &b).unwrap(), moved);
        assert!(w.move_item(&a, &a).is_err());
        let sub = w.create_folder(&a, "Sub").unwrap();
        assert!(w.move_item(&a, &sub).is_err());
        assert_eq!(w.move_item(&b, &a).unwrap(), "a/b");
        assert_eq!(w.move_item("a/b/req.yaml", "").unwrap(), "req.yaml");

        let copy = w.duplicate("req.yaml").unwrap();
        assert_eq!(copy, "req-copia.yaml");
        assert_eq!(w.read_request(&copy).unwrap().name, "Req (cópia)");
        w.create_request("a", &req("Dentro", "GET")).unwrap();
        let fcopy = w.duplicate("a").unwrap();
        assert_eq!(fcopy, "a-copia");
        assert!(w.resolve("a-copia/dentro.yaml").unwrap().is_file());
        assert_eq!(
            w.folder_config("a-copia").unwrap().name.as_deref(),
            Some("A (cópia)")
        );
    }

    #[test]
    fn recusa_caminho_fora_do_workspace() {
        let w = ws();
        assert!(matches!(
            w.read_request("../raven.yaml"),
            Err(Error::InvalidPath(_))
        ));
        assert!(matches!(
            w.read_request("/etc/passwd"),
            Err(Error::InvalidPath(_))
        ));
        assert!(matches!(
            w.write_request("x.txt", &req("a", "GET")),
            Err(Error::InvalidPath(_))
        ));
    }

    #[test]
    fn heranca_de_pasta() {
        let mut w = ws();
        w.config
            .variables
            .insert("base_url".into(), "http://ws".into());
        w.config.variables.insert("so_ws".into(), "1".into());
        let a = w.create_folder("", "a").unwrap();
        let b = w.create_folder(&a, "b").unwrap();
        let mut ca = FolderConfig::default();
        ca.variables.insert("base_url".into(), "http://a".into());
        ca.headers
            .insert("Authorization".into(), "Bearer {{token}}".into());
        ca.scripts = Some(Scripts {
            pre: Some("1".into()),
            post: None,
        });
        w.write_folder_config(&a, &ca).unwrap();
        let mut cb = FolderConfig::default();
        cb.variables.insert("base_url".into(), "http://b".into());
        cb.scripts = Some(Scripts {
            pre: Some("2".into()),
            post: None,
        });
        w.write_folder_config(&b, &cb).unwrap();

        let inh = w.inherited(&format!("{b}/r.yaml")).unwrap();
        assert_eq!(inh.variables["base_url"], "http://b");
        assert_eq!(inh.variables["so_ws"], "1");
        assert_eq!(inh.headers["Authorization"], "Bearer {{token}}");
        let pres: Vec<_> = inh.scripts.iter().map(|s| s.pre.clone().unwrap()).collect();
        assert_eq!(pres, ["1", "2"]);
    }

    #[test]
    fn ambientes_com_segredos_separados() {
        let w = ws();
        let env = Environment {
            name: "dev".into(),
            variables: vec![
                EnvVar {
                    key: "base_url".into(),
                    value: "http://localhost".into(),
                    secret: false,
                },
                EnvVar {
                    key: "token".into(),
                    value: "s3cr3t".into(),
                    secret: true,
                },
            ],
        };
        w.write_environment(&env).unwrap();
        let public = std::fs::read_to_string(w.root.join("environments/dev.yaml")).unwrap();
        assert!(public.contains("base_url") && !public.contains("s3cr3t"));
        let secret = std::fs::read_to_string(w.root.join("environments/dev.secret.yaml")).unwrap();
        assert!(secret.contains("s3cr3t"));
        assert_eq!(w.list_environments().unwrap(), ["dev"]);
        assert_eq!(w.read_environment("dev").unwrap(), env);
        assert_eq!(w.environment_vars("dev").unwrap()["token"], "s3cr3t");
        w.delete_environment("dev").unwrap();
        assert!(w.list_environments().unwrap().is_empty());
        assert!(!w.root.join("environments/dev.secret.yaml").exists());
        assert!(w.read_environment("../x").is_err());
    }
}
