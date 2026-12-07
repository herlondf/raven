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

    pub fn delete(&self, rel: &str) -> Result<(), Error> {
        if rel.trim_matches('/').is_empty() {
            return Err(Error::InvalidPath(
                "a raiz das collections não pode ser apagada".into(),
            ));
        }
        let abs = self.resolve(rel)?;
        if abs.is_dir() {
            std::fs::remove_dir_all(&abs).map_err(|e| Error::io(&abs, e))
        } else if abs.is_file() {
            std::fs::remove_file(&abs).map_err(|e| Error::io(&abs, e))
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
        }
        Ok(out)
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
