//! Arquivos na pasta de app oculta do Google Drive do usuário
//! (`appDataFolder`): só o Raven os vê e eles não contam como arquivos do
//! usuário. Drive API v3.

use serde_json::Value;

use crate::crypto::{base64url, random};
use crate::error::{Result, SyncError};
use crate::http::{self, encode};

/// Endereços da API do Drive (servidores de teste trocam os do Google).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveUrls {
    /// `https://www.googleapis.com/drive/v3`.
    pub api: String,
    /// `https://www.googleapis.com/upload/drive/v3`.
    pub upload: String,
}

impl Default for DriveUrls {
    fn default() -> Self {
        Self {
            api: "https://www.googleapis.com/drive/v3".into(),
            upload: "https://www.googleapis.com/upload/drive/v3".into(),
        }
    }
}

/// O Drive com um access token.
pub struct Drive {
    pub urls: DriveUrls,
    pub token: String,
}

impl Drive {
    pub fn new(urls: DriveUrls, token: &str) -> Self {
        Self {
            urls,
            token: token.to_owned(),
        }
    }

    /// O id do arquivo `name` da pasta de app (o mais recente), se houver.
    pub fn find(&self, name: &str) -> Result<Option<String>> {
        let q = format!("name = '{}' and trashed = false", name.replace('\'', "\\'"));
        let url = format!(
            "{}/files?spaces=appDataFolder&fields=files(id,name,modifiedTime)&orderBy=modifiedTime%20desc&q={}",
            self.urls.api,
            encode(&q)
        );
        let body = http::get(&url, &self.token)?.checked()?.json()?;
        Ok(body
            .get("files")
            .and_then(Value::as_array)
            .and_then(|f| f.first())
            .and_then(|f| f.get("id"))
            .and_then(Value::as_str)
            .map(str::to_owned))
    }

    /// O conteúdo do arquivo; `None` quando ele foi apagado.
    pub fn download(&self, id: &str) -> Result<Option<String>> {
        let url = format!("{}/files/{}?alt=media", self.urls.api, encode(id));
        let reply = http::get(&url, &self.token)?;
        if reply.status == 404 {
            return Ok(None);
        }
        Ok(Some(reply.checked()?.text))
    }

    /// Cria `name` na pasta de app (upload multipart); devolve o id.
    pub fn create(&self, name: &str, content: &str) -> Result<String> {
        let boundary = format!("raven-{}", base64url(&random::<12>()));
        let meta = serde_json::json!({ "name": name, "parents": ["appDataFolder"] });
        let body = format!(
            "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n\
             --{boundary}\r\nContent-Type: application/json\r\n\r\n{content}\r\n--{boundary}--\r\n"
        );
        let reply = http::send(
            &format!("{}/files?uploadType=multipart&fields=id", self.urls.upload),
            &self.token,
            &format!("multipart/related; boundary={boundary}"),
            &body,
            false,
        )?;
        reply
            .checked()?
            .json()?
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or(SyncError::RespostaInvalida)
    }

    /// Troca o conteúdo do arquivo `id`. `Ok(false)` quando ele não existe mais.
    pub fn update(&self, id: &str, content: &str) -> Result<bool> {
        let reply = http::send(
            &format!(
                "{}/files/{}?uploadType=media&fields=id",
                self.urls.upload,
                encode(id)
            ),
            &self.token,
            "application/json",
            content,
            true,
        )?;
        if reply.status == 404 {
            return Ok(false);
        }
        reply.checked().map(|_| true)
    }

    /// Atualiza `id` ou, se ele sumiu (ou não há id), cria `name`; devolve o id.
    pub fn save(&self, id: &str, name: &str, content: &str) -> Result<String> {
        if !id.is_empty() && self.update(id, content)? {
            return Ok(id.to_owned());
        }
        self.create(name, content)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let url = format!("{}/files/{}", self.urls.api, encode(id));
        let reply = http::delete(&url, &self.token)?;
        if reply.status == 404 {
            return Ok(());
        }
        reply.checked().map(drop)
    }

    /// Apaga todos os arquivos `name` da pasta de app.
    pub fn delete_all(&self, name: &str) -> Result<()> {
        let mut seen = std::collections::BTreeSet::new();
        while let Some(id) = self.find(name)? {
            // A busca pode demorar a refletir a remoção: não apaga duas vezes.
            if !seen.insert(id.clone()) {
                break;
            }
            self.delete(&id)?;
        }
        Ok(())
    }
}
