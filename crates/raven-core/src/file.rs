//! Lê e grava arquivos YAML.

use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{Error, Request};

pub fn load(path: &Path) -> Result<Request, Error> {
    read_yaml(path)
}

pub fn save(path: &Path, request: &Request) -> Result<(), Error> {
    write_yaml(path, request)
}

pub fn read_yaml<T: DeserializeOwned>(path: &Path) -> Result<T, Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    if text.trim().is_empty() {
        // Arquivo vazio vale como `{}`.
        return serde_yaml_ng::from_str("{}").map_err(|source| Error::Yaml {
            path: path.into(),
            source,
        });
    }
    serde_yaml_ng::from_str(&text).map_err(|source| Error::Yaml {
        path: path.into(),
        source,
    })
}

pub fn write_yaml<T: Serialize>(path: &Path, value: &T) -> Result<(), Error> {
    let text = serde_yaml_ng::to_string(value).map_err(|source| Error::Yaml {
        path: path.into(),
        source,
    })?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    std::fs::write(path, text).map_err(|e| Error::io(path, e))
}

/// "Criar usuário" → "criar-usuario".
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let c = fold_accent(c).to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "item".into() } else { out }
}

fn fold_accent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXEMPLO: &str = r#"name: Criar usuário
method: POST
url: "{{base_url}}/users"
headers:
  Content-Type: application/json
  Authorization: "Bearer {{token}}"
body:
  json: |
    { "name": "Ana" }
scripts:
  post: |
    expect(res.status).toBe(201);
    env.set("user_id", res.json().id);
"#;

    #[test]
    fn le_o_exemplo_da_proposta() {
        let req: Request = serde_yaml_ng::from_str(EXEMPLO).unwrap();
        assert_eq!(req.name, "Criar usuário");
        assert_eq!(req.method, "POST");
        assert_eq!(req.url, "{{base_url}}/users");
        let keys: Vec<_> = req.headers.keys().collect();
        assert_eq!(keys, ["Content-Type", "Authorization"]);
        assert_eq!(req.body.unwrap().json.unwrap(), "{ \"name\": \"Ana\" }\n");
        assert!(req.scripts.unwrap().post.unwrap().contains("toBe(201)"));
    }

    #[test]
    fn metodo_padrao_e_get() {
        let req: Request = serde_yaml_ng::from_str("url: https://x.com").unwrap();
        assert_eq!(req.method, "GET");
        assert!(req.headers.is_empty() && req.body.is_none());
    }

    #[test]
    fn salva_e_le_de_volta() {
        let original: Request = serde_yaml_ng::from_str(EXEMPLO).unwrap();
        let dir = crate::testutil::tempdir("roundtrip");
        let path = dir.join("criar.yaml");
        save(&path, &original).unwrap();
        assert_eq!(load(&path).unwrap(), original);
    }

    #[test]
    fn erro_de_yaml_cita_o_arquivo() {
        let dir = crate::testutil::tempdir("yaml-ruim");
        let path = dir.join("ruim.yaml");
        std::fs::write(&path, "headers: [nao, e, mapa").unwrap();
        let err = load(&path).unwrap_err().to_string();
        assert!(err.contains("ruim.yaml"), "{err}");
    }

    #[test]
    fn slug() {
        assert_eq!(slugify("Criar usuário"), "criar-usuario");
        assert_eq!(slugify("  GET /users/:id  "), "get-users-id");
        assert_eq!(slugify("***"), "item");
    }
}
