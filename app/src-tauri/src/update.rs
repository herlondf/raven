//! Atualização pelo próprio app, como no Spider: procura a última release de
//! herlondf/raven no GitHub e, se o usuário aceitar, baixa o arquivo certo para
//! esta instalação, confere com o `SHA256SUMS` da release e instala.
//!
//! - Windows (instalado pelo instalador Inno Setup, `unins000.exe` ao lado do
//!   programa): roda o novo `raven-windows-x86_64-setup.exe` em modo silencioso,
//!   que fecha o Raven e abre a versão nova (ver packaging/windows/raven.iss).
//! - Linux AppImage (`$APPIMAGE`): troca o arquivo no lugar e reinicia.
//! - O resto (.deb, .rpm, cópia avulsa): abre a página da release.
//!
//! A API do GitHub sem token tem limite por IP, que costuma estourar. Se ela
//! falhar, a última versão sai do redirecionamento de
//! `github.com/<repo>/releases/latest` e os links dos arquivos são montados pelo
//! nome conhecido (ver `scripts/package.sh` e `.github/workflows/ci.yml`).

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

const REPO: &str = "herlondf/raven";
const CHECKSUMS: &str = "SHA256SUMS";
const USER_AGENT: &str = concat!("raven/", env!("CARGO_PKG_VERSION"));
const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Pedido de cancelar o download em andamento.
static CANCEL: AtomicBool = AtomicBool::new(false);
/// Um download por vez.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Uma release publicada.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Release {
    /// Versão sem o `v`, ex.: `0.3.0`.
    version: String,
    /// Página da release.
    url: String,
    assets: Vec<Asset>,
}

/// Arquivo de uma release.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asset {
    name: String,
    url: String,
}

/// Como esta cópia do Raven foi instalada.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Install {
    /// Um AppImage neste caminho (`$APPIMAGE`).
    AppImage(PathBuf),
    /// Pelo instalador do Windows, nesta pasta.
    WindowsInstaller(PathBuf),
    /// .deb, .rpm ou cópia avulsa: o usuário baixa pela página da release.
    Manual,
}

impl Install {
    fn current() -> Install {
        let exe = std::env::current_exe().unwrap_or_default();
        detect(
            &exe,
            std::env::var_os("APPIMAGE").map(PathBuf::from).as_deref(),
        )
    }

    fn kind(&self) -> &'static str {
        match self {
            Install::AppImage(_) => "appimage",
            Install::WindowsInstaller(_) => "windows",
            Install::Manual => "manual",
        }
    }
}

fn detect(exe: &Path, appimage: Option<&Path>) -> Install {
    if let Some(a) = appimage.filter(|a| a.is_file()) {
        return Install::AppImage(a.to_path_buf());
    }
    // O Inno Setup deixa o desinstalador ao lado do programa.
    if let Some(dir) = exe.parent()
        && dir.join("unins000.exe").is_file()
    {
        return Install::WindowsInstaller(dir.to_path_buf());
    }
    Install::Manual
}

/// O arquivo da release para esta instalação (nomes de scripts/package.sh e da CI).
fn asset_name(install: &Install, version: &str, arch: &str) -> Option<String> {
    match install {
        Install::AppImage(_) => {
            let arch = if arch == "x86_64" { "amd64" } else { arch };
            Some(format!("Raven_{version}_{arch}.AppImage"))
        }
        Install::WindowsInstaller(_) => Some(format!("raven-windows-{arch}-setup.exe")),
        Install::Manual => None,
    }
}

/// Se a versão `a` é mais nova que `b` (números com ponto; sufixo de pré-release
/// como `-rc.1` conta como anterior à versão final).
fn is_newer(a: &str, b: &str) -> bool {
    fn parse(v: &str) -> (Vec<u64>, bool) {
        let v = v.trim().trim_start_matches(['v', 'V']);
        let (main, pre) = match v.split_once(['-', '+']) {
            Some((m, _)) => (m, true),
            None => (v, false),
        };
        (
            main.split('.').map(|n| n.parse().unwrap_or(0)).collect(),
            pre,
        )
    }
    let (mut na, pa) = parse(a);
    let (mut nb, pb) = parse(b);
    let len = na.len().max(nb.len());
    na.resize(len, 0);
    nb.resize(len, 0);
    match na.cmp(&nb) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => !pa && pb,
    }
}

/// A tag no `Location` de `releases/latest` (`…/releases/tag/v0.3.0`).
fn tag_from_location(location: &str) -> Option<String> {
    let (_, rest) = location.split_once("/releases/tag/")?;
    let tag = rest.split(['?', '#', '/']).next()?.trim();
    (!tag.is_empty()).then(|| tag.to_owned())
}

/// A resposta de `GET /repos/{repo}/releases/latest`.
fn parse_release(body: &Value) -> Option<Release> {
    let tag = body.get("tag_name")?.as_str()?;
    let url = body.get("html_url")?.as_str()?;
    let assets = body
        .get("assets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Asset {
                name: a.get("name")?.as_str()?.to_owned(),
                url: a.get("browser_download_url")?.as_str()?.to_owned(),
            })
        })
        .collect();
    Some(Release {
        version: tag.trim_start_matches(['v', 'V']).to_owned(),
        url: url.to_owned(),
        assets,
    })
}

/// A release montada só a partir da tag, sem a API: os links seguem o padrão
/// `releases/download/<tag>/<arquivo>`.
fn release_from_tag(tag: &str) -> Release {
    let version = tag.trim_start_matches(['v', 'V']).to_owned();
    let base = format!("https://github.com/{REPO}/releases/download/{tag}");
    let arch = std::env::consts::ARCH;
    let names = [
        asset_name(&Install::AppImage(PathBuf::new()), &version, arch),
        asset_name(&Install::WindowsInstaller(PathBuf::new()), &version, arch),
        Some(CHECKSUMS.to_owned()),
    ];
    Release {
        url: format!("https://github.com/{REPO}/releases/tag/{tag}"),
        assets: names
            .into_iter()
            .flatten()
            .map(|name| Asset {
                url: format!("{base}/{name}"),
                name,
            })
            .collect(),
        version,
    }
}

/// O SHA-256 de `name` numa lista no formato do `sha256sum`.
fn checksum_for(list: &str, name: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        let file = file.trim().trim_start_matches('*');
        (file == name && hash.len() == 64).then(|| hash.to_lowercase())
    })
}

fn client(timeout: Option<Duration>) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(20))
        .timeout(timeout)
        .build()
        .map_err(net)
}

fn net(e: impl std::fmt::Display) -> String {
    format!("erro de rede: {e}")
}

fn from_api() -> Result<Release, String> {
    let resp = client(Some(Duration::from_secs(20)))?
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(net)?;
    if !resp.status().is_success() {
        return Err(format!("API do GitHub respondeu {}", resp.status()));
    }
    let body: Value = resp.json().map_err(net)?;
    parse_release(&body).ok_or_else(|| "resposta inesperada do GitHub".to_owned())
}

fn from_redirect() -> Result<Release, String> {
    let resp = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(net)?
        .head(format!("https://github.com/{REPO}/releases/latest"))
        .send()
        .map_err(net)?;
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|l| l.to_str().ok())
        .unwrap_or_default();
    let tag = tag_from_location(location)
        .ok_or_else(|| format!("nenhuma release publicada ({})", resp.status()))?;
    Ok(release_from_tag(&tag))
}

/// A última release: pela API e, se ela falhar (limite de uso, por exemplo),
/// pelo redirecionamento da página.
fn latest_release() -> Result<Release, String> {
    from_api().or_else(|api| from_redirect().map_err(|page| format!("{api}; {page}")))
}

/// Resultado da procura, para a tela.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    current: String,
    latest: String,
    available: bool,
    /// Página da release.
    url: String,
    /// "windows", "appimage" ou "manual" (só abre a página).
    install: &'static str,
}

/// Procura uma versão nova. `auto`: a procura da partida, que fica desligada nos
/// builds de desenvolvimento, no modo gravação e com `RAVEN_NO_UPDATE_CHECK`
/// (aí devolve nada).
#[tauri::command]
pub async fn check_update(auto: bool) -> Result<Option<UpdateCheck>, String> {
    if auto
        && (cfg!(debug_assertions)
            || std::env::var_os("RAVEN_NO_UPDATE_CHECK").is_some()
            || std::env::var("RAVEN_RECORDING").is_ok_and(|v| v == "1"))
    {
        return Ok(None);
    }
    tauri::async_runtime::spawn_blocking(|| {
        let release = latest_release()?;
        let install = Install::current();
        Ok(Some(UpdateCheck {
            current: CURRENT.to_owned(),
            available: is_newer(&release.version, CURRENT),
            latest: release.version,
            url: release.url,
            install: install.kind(),
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Clone, Serialize)]
struct Progress {
    done: u64,
    total: u64,
}

/// Baixa `asset` em `dest` conferindo o SHA-256; em qualquer falha apaga `dest`.
fn download_checked(app: &AppHandle, asset: &Asset, want: &str, dest: &Path) -> Result<(), String> {
    let mut resp = client(None)?.get(&asset.url).send().map_err(net)?;
    if !resp.status().is_success() {
        return Err(format!("{}: {}", asset.name, resp.status()));
    }
    let total = resp.content_length().unwrap_or(0);
    let result = (|| -> Result<String, String> {
        let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0; 64 * 1024];
        let mut done = 0u64;
        let mut last = Instant::now();
        loop {
            if CANCEL.load(Ordering::Relaxed) {
                return Err("atualização cancelada".into());
            }
            let n = resp.read(&mut buf).map_err(net)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            if last.elapsed() > Duration::from_millis(100) {
                last = Instant::now();
                let _ = app.emit("update-progress", Progress { done, total });
            }
        }
        file.flush().map_err(|e| e.to_string())?;
        let _ = app.emit("update-progress", Progress { done, total });
        Ok(hasher.finalize().iter().fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        }))
    })();
    match result {
        Ok(got) if got == want => Ok(()),
        Ok(got) => {
            let _ = std::fs::remove_file(dest);
            Err(format!(
                "o checksum de {} não confere: esperado {want}, veio {got}",
                asset.name
            ))
        }
        Err(e) => {
            let _ = std::fs::remove_file(dest);
            Err(e)
        }
    }
}

/// Baixa e instala a última versão. Devolve "quit" quando o instalador do Windows
/// assumiu (o Raven fecha em seguida) ou "restart" quando o AppImage foi trocado.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<&'static str, String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("a atualização já está em andamento".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || install_blocking(&handle))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    BUSY.store(false, Ordering::SeqCst);
    if result == Ok("quit") {
        app.exit(0);
    }
    result
}

fn install_blocking(app: &AppHandle) -> Result<&'static str, String> {
    let install = Install::current();
    let release = latest_release()?;
    let name = asset_name(&install, &release.version, std::env::consts::ARCH)
        .ok_or("esta instalação é atualizada pela página da release")?;
    let find = |n: &str| {
        release
            .assets
            .iter()
            .find(|a| a.name == n)
            .ok_or_else(|| format!("a release não tem {n}"))
    };
    let asset = find(&name)?;
    let sums = client(Some(Duration::from_secs(30)))?
        .get(&find(CHECKSUMS)?.url)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.text())
        .map_err(net)?;
    let want = checksum_for(&sums, &name).ok_or_else(|| format!("{CHECKSUMS} não lista {name}"))?;
    match &install {
        Install::AppImage(target) => {
            // Ao lado do AppImage, para a troca ser um rename no mesmo disco.
            let dir = target.parent().ok_or("pasta do AppImage desconhecida")?;
            let part = dir.join(format!(".{name}.part"));
            download_checked(app, asset, &want, &part)?;
            replace_file(&part, target).inspect_err(|_| {
                let _ = std::fs::remove_file(&part);
            })?;
            Ok("restart")
        }
        Install::WindowsInstaller(_) => {
            let part = std::env::temp_dir().join(format!(".{name}.part"));
            download_checked(app, asset, &want, &part)?;
            let setup = std::env::temp_dir().join("raven-setup.exe");
            let _ = std::fs::remove_file(&setup);
            std::fs::rename(&part, &setup).map_err(|e| e.to_string())?;
            // Sem perguntas; fecha o Raven e abre a versão nova (raven.iss).
            std::process::Command::new(&setup)
                .args([
                    "/SILENT",
                    "/SUPPRESSMSGBOXES",
                    "/NORESTART",
                    "/CLOSEAPPLICATIONS",
                    "/RELAUNCH=1",
                ])
                .spawn()
                .map_err(|e| format!("não foi possível abrir o instalador: {e}"))?;
            Ok("quit")
        }
        Install::Manual => Err("esta instalação é atualizada pela página da release".into()),
    }
}

/// Troca `target` por `new` (mesma pasta), mantendo o executável.
fn replace_file(new: &Path, target: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(new, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    // Rename por cima é atômico; a cópia em execução segue com o inode antigo.
    std::fs::rename(new, target).map_err(|e| e.to_string())
}

/// Cancela o download em andamento.
#[tauri::command]
pub fn cancel_update() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// Abre o AppImage novo e fecha este.
#[tauri::command]
pub fn restart_after_update(app: AppHandle) -> Result<(), String> {
    let Install::AppImage(path) = Install::current() else {
        return Err("nada para reiniciar".into());
    };
    std::process::Command::new(&path)
        .spawn()
        .map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}

/// Abre a página de uma release do Raven no navegador (só links do repositório).
#[tauri::command]
pub fn open_release_page(url: String) {
    let prefix = format!("https://github.com/{REPO}/releases");
    let url = if url.starts_with(&prefix) {
        url
    } else {
        prefix
    };
    crate::cloud::open_browser(&url);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.3.0", "0.2.2"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(is_newer("0.2.10", "0.2.9"));
        assert!(is_newer("0.1.1", "0.1"));
        assert!(!is_newer("0.2.2", "0.2.2"));
        assert!(!is_newer("0.2.1", "0.2.2"));
        assert!(is_newer("0.3.0", "0.3.0-rc.1"));
        assert!(!is_newer("0.3.0-rc.1", "0.3.0"));
    }

    #[test]
    fn reads_the_tag_from_the_redirect() {
        let loc = "https://github.com/herlondf/raven/releases/tag/v0.3.0";
        assert_eq!(tag_from_location(loc).as_deref(), Some("v0.3.0"));
        assert_eq!(
            tag_from_location("/herlondf/raven/releases/tag/v1.2.3?x=1").as_deref(),
            Some("v1.2.3")
        );
        // Sem release publicada o GitHub manda para a lista.
        assert_eq!(
            tag_from_location("https://github.com/herlondf/raven/releases"),
            None
        );
        assert_eq!(tag_from_location(""), None);
        assert_eq!(tag_from_location(".../releases/tag/"), None);
    }

    #[test]
    fn builds_the_release_from_the_tag() {
        let r = release_from_tag("v0.3.0");
        assert_eq!(r.version, "0.3.0");
        assert_eq!(
            r.url,
            "https://github.com/herlondf/raven/releases/tag/v0.3.0"
        );
        let sums = r.assets.iter().find(|a| a.name == CHECKSUMS).unwrap();
        assert_eq!(
            sums.url,
            "https://github.com/herlondf/raven/releases/download/v0.3.0/SHA256SUMS"
        );
        let name = asset_name(
            &Install::WindowsInstaller(PathBuf::new()),
            "0.3.0",
            std::env::consts::ARCH,
        )
        .unwrap();
        let setup = r.assets.iter().find(|a| a.name == name).unwrap();
        assert!(setup.url.ends_with(&format!("/download/v0.3.0/{name}")));
    }

    #[test]
    fn picks_the_asset_for_the_install() {
        let image = Install::AppImage("/x".into());
        assert_eq!(
            asset_name(&image, "0.3.0", "x86_64").unwrap(),
            "Raven_0.3.0_amd64.AppImage"
        );
        let win = Install::WindowsInstaller("/x".into());
        assert_eq!(
            asset_name(&win, "0.3.0", "x86_64").unwrap(),
            "raven-windows-x86_64-setup.exe"
        );
        assert!(asset_name(&Install::Manual, "0.3.0", "x86_64").is_none());
    }

    #[test]
    fn detects_the_install_kind() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("Raven.AppImage");
        std::fs::write(&image, b"").unwrap();
        let exe = Path::new("/tmp/.mount_x/usr/bin/raven");
        assert_eq!(detect(exe, Some(&image)), Install::AppImage(image));
        // $APPIMAGE apontando para nada é ignorado.
        assert_eq!(detect(exe, Some(Path::new("/nope"))), Install::Manual);
        assert_eq!(detect(Path::new("/usr/bin/raven"), None), Install::Manual);

        let win = dir.path().join("Programs").join("Raven");
        std::fs::create_dir_all(&win).unwrap();
        std::fs::write(win.join("unins000.exe"), b"").unwrap();
        assert_eq!(
            detect(&win.join("raven.exe"), None),
            Install::WindowsInstaller(win.clone())
        );
    }

    #[test]
    fn reads_the_api_answer_and_the_checksums() {
        let body = serde_json::json!({
            "tag_name": "v0.3.1",
            "html_url": "https://github.com/herlondf/raven/releases/tag/v0.3.1",
            "assets": [{ "name": "SHA256SUMS", "browser_download_url": "https://e/SHA256SUMS" }],
        });
        let r = parse_release(&body).unwrap();
        assert_eq!(r.version, "0.3.1");
        assert_eq!(r.assets[0].name, "SHA256SUMS");
        assert!(
            parse_release(&serde_json::json!({"message": "API rate limit exceeded"})).is_none()
        );

        let a = "a".repeat(64);
        let b = "B".repeat(64);
        let list =
            format!("{a}  Raven_0.3.1_amd64.AppImage\n{b} *raven-windows-x86_64-setup.exe\nruim\n");
        assert_eq!(checksum_for(&list, "Raven_0.3.1_amd64.AppImage"), Some(a));
        assert_eq!(
            checksum_for(&list, "raven-windows-x86_64-setup.exe"),
            Some("b".repeat(64))
        );
        assert_eq!(checksum_for(&list, "outro"), None);
    }

    #[test]
    fn replaces_the_appimage() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Raven.AppImage");
        let new = dir.path().join(".new.part");
        std::fs::write(&target, b"old").unwrap();
        std::fs::write(&new, b"new").unwrap();
        replace_file(&new, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        assert!(!new.exists());
    }
}
