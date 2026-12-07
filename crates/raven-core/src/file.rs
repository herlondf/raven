//! Lê e grava requisições em arquivo YAML.

use std::path::Path;

use crate::{Error, Request};

pub fn load(path: &Path) -> Result<Request, Error> {
    let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.into(),
        source,
    })?;
    serde_yaml_ng::from_str(&text).map_err(|source| Error::Yaml {
        path: path.into(),
        source,
    })
}

pub fn save(path: &Path, request: &Request) -> Result<(), Error> {
    let text = serde_yaml_ng::to_string(request).map_err(|source| Error::Yaml {
        path: path.into(),
        source,
    })?;
    std::fs::write(path, text).map_err(|source| Error::Io {
        path: path.into(),
        source,
    })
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
        let dir = std::env::temp_dir().join(format!("raven-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("criar.yaml");
        save(&path, &original).unwrap();
        assert_eq!(load(&path).unwrap(), original);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn erro_de_yaml_cita_o_arquivo() {
        let dir = std::env::temp_dir().join(format!("raven-test-yaml-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ruim.yaml");
        std::fs::write(&path, "headers: [nao, e, mapa").unwrap();
        let err = load(&path).unwrap_err().to_string();
        assert!(err.contains("ruim.yaml"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
