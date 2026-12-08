//! Dados do runner: um CSV (primeira linha = nomes) ou um JSON (lista de
//! objetos). Cada linha vira uma volta, e cada coluna, uma variável.

use std::collections::HashMap;
use std::path::Path;

use crate::Error;

pub type Rows = Vec<HashMap<String, String>>;

/// Lê o arquivo pelo conteúdo: começa com `[` é JSON; senão, CSV.
pub fn load(path: &Path) -> Result<Rows, Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    parse(&text).map_err(|e| Error::Other(format!("{}: {e}", path.display())))
}

pub fn parse(text: &str) -> Result<Rows, String> {
    let t = text.trim_start_matches('\u{feff}').trim();
    if t.starts_with('[') {
        parse_json(t)
    } else {
        parse_csv(t)
    }
}

fn parse_json(text: &str) -> Result<Rows, String> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("JSON inválido: {e}"))?;
    let arr = v
        .as_array()
        .ok_or("o JSON precisa ser uma lista de objetos")?;
    arr.iter()
        .enumerate()
        .map(|(i, item)| {
            let obj = item
                .as_object()
                .ok_or_else(|| format!("item {} não é um objeto", i + 1))?;
            Ok(obj
                .iter()
                .map(|(k, v)| {
                    let s = match v {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Null => String::new(),
                        other => other.to_string(),
                    };
                    (k.clone(), s)
                })
                .collect())
        })
        .collect()
}

/// CSV com vírgula ou ponto e vírgula (o que aparecer na primeira linha),
/// aspas duplas e aspas escapadas (`""`).
fn parse_csv(text: &str) -> Result<Rows, String> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let first = text.lines().next().unwrap_or("");
    let sep = if first.matches(';').count() > first.matches(',').count() {
        ';'
    } else {
        ','
    };
    let records = csv_records(text, sep)?;
    let mut it = records.into_iter();
    let header: Vec<String> = it
        .next()
        .unwrap_or_default()
        .into_iter()
        .map(|h| h.trim().to_string())
        .collect();
    if header.iter().all(String::is_empty) {
        return Err("o CSV não tem cabeçalho".into());
    }
    Ok(it
        .filter(|r| !(r.len() == 1 && r[0].trim().is_empty()))
        .map(|r| {
            header
                .iter()
                .enumerate()
                .filter(|(_, h)| !h.is_empty())
                .map(|(i, h)| (h.clone(), r.get(i).cloned().unwrap_or_default()))
                .collect()
        })
        .collect())
}

fn csv_records(text: &str, sep: char) -> Result<Vec<Vec<String>>, String> {
    let mut out = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                c => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            c if c == sep => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                out.push(std::mem::take(&mut row));
            }
            c => field.push(c),
        }
    }
    if quoted {
        return Err("aspas sem fechar no CSV".into());
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        out.push(row);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_com_aspas_e_ponto_e_virgula() {
        let rows =
            parse("nome,email,obs\nAna,ana@x.com,\"oi, tudo \"\"bem\"\"\"\r\nBia,bia@x.com,\n\n")
                .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["obs"], "oi, tudo \"bem\"");
        assert_eq!(rows[1]["email"], "bia@x.com");
        assert_eq!(rows[1]["obs"], "");

        let rows = parse("id;valor\n1;10,5\n").unwrap();
        assert_eq!(rows[0]["valor"], "10,5");
    }

    #[test]
    fn json_lista_de_objetos() {
        let rows = parse(r#"[{"id": 1, "nome": "Ana", "ativo": true, "x": null}]"#).unwrap();
        assert_eq!(rows[0]["id"], "1");
        assert_eq!(rows[0]["ativo"], "true");
        assert_eq!(rows[0]["x"], "");
        assert!(parse(r#"[1, 2]"#).is_err());
        assert!(parse("\"a\nb").is_err());
    }
}
