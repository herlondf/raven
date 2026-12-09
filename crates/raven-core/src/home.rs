//! Pasta do Raven: onde os workspaces moram por padrão, como a ~/Postman do Postman.
//! Cada subpasta com `raven.yaml` é um workspace. Dá para trocar a pasta nos Ajustes
//! e ainda abrir um workspace de qualquer lugar.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::workspace::Workspace;

/// `~/Raven` (no Windows, `%USERPROFILE%\Raven`).
pub fn default_home() -> PathBuf {
    let base = std::env::var_os("USERPROFILE")
        .filter(|_| cfg!(windows))
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Raven")
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HomeWorkspace {
    pub path: PathBuf,
    pub name: String,
}

/// Os workspaces dentro da pasta do Raven, em ordem alfabética.
pub fn workspaces(home: &Path) -> Vec<HomeWorkspace> {
    let mut out: Vec<HomeWorkspace> = std::fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let ws = Workspace::open(&path).ok()?;
            Some(HomeWorkspace {
                name: ws.config.name,
                path,
            })
        })
        .collect();
    out.sort_by_key(|w| w.name.to_lowercase());
    out
}

/// Nome de pasta seguro para `name` (mantém acentos e espaços).
pub fn folder_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_matches('.').trim();
    if clean.is_empty() {
        "Workspace".into()
    } else {
        clean.into()
    }
}

/// Pasta nova dentro da pasta do Raven para um workspace chamado `name`
/// ("Loja", "Loja 2", "Loja 3"… se já existir).
pub fn new_dir(home: &Path, name: &str) -> PathBuf {
    let base = folder_name(name);
    let mut dir = home.join(&base);
    let mut n = 2;
    while dir.exists() {
        dir = home.join(format!("{base} {n}"));
        n += 1;
    }
    dir
}

/// Cria um workspace chamado `name` dentro da pasta do Raven.
pub fn create(home: &Path, name: &str) -> Result<Workspace, crate::Error> {
    let dir = new_dir(home, name);
    Workspace::init(&dir, name.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pastas_sem_colisao_e_lista() {
        let home = crate::testutil::tempdir("home");
        assert_eq!(folder_name("PRODUÇÃO <<CUIDADO>>"), "PRODUÇÃO CUIDADO");
        create(&home, "Loja").unwrap();
        let ws = create(&home, "Loja").unwrap();
        assert_eq!(ws.root, home.join("Loja 2"));
        std::fs::create_dir_all(home.join("solta")).unwrap();
        let names: Vec<_> = workspaces(&home).into_iter().map(|w| w.name).collect();
        assert_eq!(names, ["Loja", "Loja"]);
    }
}
