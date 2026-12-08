//! Git do workspace, pelo `git` instalado na máquina (usa a config e as
//! credenciais de quem usa). Só olha a pasta do workspace, mesmo que ela
//! esteja dentro de um repositório maior.

use std::path::Path;
use std::process::{Command, Output};

use serde::Serialize;

use crate::Error;

#[derive(Debug, Clone, Serialize)]
pub struct FileStatus {
    /// Relativo à pasta do workspace (ex.: collections/loja/criar.yaml).
    pub path: String,
    /// "modified", "added", "deleted", "renamed" ou "untracked".
    pub status: &'static str,
    /// Já está no stage (git add).
    pub staged: bool,
    /// Renomeado: de onde veio.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Commit {
    pub hash: String,
    pub subject: String,
    pub author: String,
    /// "há 2 horas"
    pub when: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// O git está instalado.
    pub available: bool,
    /// A pasta está num repositório.
    pub repo: bool,
    pub branch: Option<String>,
    /// Commits a mandar e a receber, se houver upstream.
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
    pub files: Vec<FileStatus>,
    pub recent: Vec<Commit>,
}

fn git(root: &Path, args: &[&str]) -> std::io::Result<Output> {
    let mut c = Command::new("git");
    c.arg("-C")
        .arg(root)
        .args(["-c", "core.quotepath=off"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c.output()
}

/// Roda e devolve a saída; erro com o stderr do git.
fn run(root: &Path, args: &[&str]) -> Result<String, Error> {
    let out = git(root, args).map_err(|e| Error::Other(format!("git não encontrado: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(Error::Other(if err.is_empty() {
            format!("git {} falhou", args.join(" "))
        } else {
            err
        }));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Caminho da pasta dentro do repositório ("" na raiz, "apis/loja/" abaixo).
fn prefix(root: &Path) -> Result<String, Error> {
    Ok(run(root, &["rev-parse", "--show-prefix"])?
        .trim()
        .to_string())
}

pub fn status(root: &Path) -> Status {
    let mut st = Status {
        available: git(root, &["--version"]).is_ok_and(|o| o.status.success()),
        repo: false,
        branch: None,
        ahead: None,
        behind: None,
        files: Vec::new(),
        recent: Vec::new(),
    };
    if !st.available {
        return st;
    }
    let Ok(pre) = prefix(root) else {
        return st;
    };
    st.repo = true;
    st.branch = run(root, &["branch", "--show-current"])
        .ok()
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty());
    if let Ok(c) = run(
        root,
        &["rev-list", "--left-right", "--count", "@{upstream}...HEAD"],
    ) {
        let mut it = c.split_whitespace().filter_map(|n| n.parse().ok());
        st.behind = it.next();
        st.ahead = it.next();
    }
    if let Ok(out) = run(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--",
            ".",
        ],
    ) {
        let mut parts = out.split('\0').filter(|p| !p.is_empty());
        while let Some(entry) = parts.next() {
            if entry.len() < 4 {
                continue;
            }
            let (x, y) = (entry.as_bytes()[0] as char, entry.as_bytes()[1] as char);
            let rel = |p: &str| p.strip_prefix(&pre).unwrap_or(p).to_string();
            let path = rel(&entry[3..]);
            let from = if x == 'R' || x == 'C' {
                parts.next().map(rel)
            } else {
                None
            };
            let status = match (x, y) {
                ('?', _) => "untracked",
                ('R', _) => "renamed",
                ('A', _) => "added",
                ('D', _) | (_, 'D') => "deleted",
                _ => "modified",
            };
            st.files.push(FileStatus {
                path,
                status,
                staged: x != ' ' && x != '?',
                from,
            });
        }
    }
    if let Ok(log) = run(
        root,
        &["log", "-8", "--format=%h%x1f%s%x1f%an%x1f%ar", "--", "."],
    ) {
        st.recent = log
            .lines()
            .filter_map(|l| {
                let mut p = l.split('\x1f');
                Some(Commit {
                    hash: p.next()?.into(),
                    subject: p.next()?.into(),
                    author: p.next()?.into(),
                    when: p.next()?.into(),
                })
            })
            .collect();
    }
    st
}

/// Diff de um arquivo: a versão do último commit contra a do disco.
pub fn diff(root: &Path, rel: &str) -> Result<Vec<crate::diff::Line>, Error> {
    if rel.contains("..") {
        return Err(Error::Other("caminho fora do workspace".into()));
    }
    let pre = prefix(root)?;
    let old = run(root, &["show", &format!("HEAD:{pre}{rel}")]).unwrap_or_default();
    let new = std::fs::read_to_string(root.join(rel)).unwrap_or_default();
    Ok(crate::diff::lines(&old, &new))
}

/// `git add` + `git commit` dos caminhos (ou de tudo no workspace).
/// Devolve o hash curto.
pub fn commit(root: &Path, message: &str, paths: &[String]) -> Result<String, Error> {
    if message.trim().is_empty() {
        return Err(Error::Other("escreva a mensagem do commit".into()));
    }
    if paths.iter().any(|p| p.contains("..")) {
        return Err(Error::Other("caminho fora do workspace".into()));
    }
    let all = [".".to_string()];
    let paths: &[String] = if paths.is_empty() { &all } else { paths };
    let mut add = vec!["add", "-A", "--"];
    add.extend(paths.iter().map(String::as_str));
    run(root, &add)?;
    let mut c = vec!["commit", "-m", message.trim(), "--"];
    c.extend(paths.iter().map(String::as_str));
    run(root, &c).map_err(|e| {
        let m = e.to_string();
        if m.contains("tell me who you are") || m.contains("user.email") {
            Error::Other(
                "o git não sabe seu nome e e-mail: rode git config --global user.name \"…\" e user.email \"…\""
                    .into(),
            )
        } else if m.contains("nothing to commit") || m.contains("no changes added") {
            Error::Other("nada para commitar".into())
        } else {
            e
        }
    })?;
    Ok(run(root, &["rev-parse", "--short", "HEAD"])?
        .trim()
        .to_string())
}

pub fn init(root: &Path) -> Result<(), Error> {
    run(root, &["init"]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(root: &Path, args: &[&str]) {
        assert!(git(root, args).unwrap().status.success(), "git {args:?}");
    }

    #[test]
    fn status_diff_e_commit() {
        let repo = crate::testutil::tempdir("git");
        let ws = repo.join("apis/loja");
        std::fs::create_dir_all(ws.join("collections")).unwrap();
        // Fora do repositório: só diz que não é.
        let st = status(&ws);
        if !st.available {
            return; // máquina sem git
        }
        assert!(!st.repo);
        init(&repo).unwrap();
        sh(&repo, &["config", "user.email", "teste@raven.local"]);
        sh(&repo, &["config", "user.name", "Teste"]);
        std::fs::write(ws.join("collections/a.yaml"), "name: A\nurl: /a\n").unwrap();
        std::fs::write(repo.join("fora.txt"), "não é do workspace").unwrap();
        let st = status(&ws);
        assert!(st.repo);
        assert_eq!(st.files.len(), 1, "{:?}", st.files);
        assert_eq!(st.files[0].path, "collections/a.yaml");
        assert_eq!(st.files[0].status, "untracked");

        let hash = commit(&ws, "primeira", &[]).unwrap();
        assert!(!hash.is_empty());
        let st = status(&ws);
        assert!(st.files.is_empty());
        assert_eq!(st.recent[0].subject, "primeira");

        std::fs::write(ws.join("collections/a.yaml"), "name: A\nurl: /a2\n").unwrap();
        let st = status(&ws);
        assert_eq!(st.files[0].status, "modified");
        let d = diff(&ws, "collections/a.yaml").unwrap();
        let changed: Vec<_> = d
            .iter()
            .filter(|l| l.op != crate::diff::Op::Same)
            .map(|l| l.text.as_str())
            .collect();
        assert_eq!(changed, ["url: /a", "url: /a2"]);
        assert!(commit(&ws, "  ", &[]).is_err());
        assert!(diff(&ws, "../fora.txt").is_err());
    }
}
