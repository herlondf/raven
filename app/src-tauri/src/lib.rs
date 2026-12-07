//! Casca do app: expõe o raven-core para a tela por meio de commands.

use std::collections::HashMap;
use std::path::PathBuf;

use raven_core::Request;
use raven_core::http::Response;

/// Erros chegam à tela como texto.
type CmdResult<T> = Result<T, String>;

#[tauri::command]
async fn send_request(
    client: tauri::State<'_, reqwest::Client>,
    request: Request,
    vars: HashMap<String, String>,
) -> CmdResult<Response> {
    raven_core::http::send(&client, &request, &vars)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn load_request(path: PathBuf) -> CmdResult<Request> {
    raven_core::file::load(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_request(path: PathBuf, request: Request) -> CmdResult<()> {
    raven_core::file::save(&path, &request).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(raven_core::http::client())
        .invoke_handler(tauri::generate_handler![
            send_request,
            load_request,
            save_request
        ])
        .run(tauri::generate_context!())
        .expect("falha ao iniciar o Raven");
}
