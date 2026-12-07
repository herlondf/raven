//! Variáveis `{{nome}}` em URL, headers e corpo.

use std::collections::HashMap;

/// Troca cada `{{nome}}` pelo valor em `vars`.
/// Variável que não existe fica como está, igual ao Postman.
pub fn resolve_vars(template: &str, vars: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let name = after[..end].trim();
                match vars.get(name) {
                    Some(value) => out.push_str(value),
                    None => out.push_str(&rest[start..start + 2 + end + 2]),
                }
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn troca_variaveis_conhecidas() {
        let v = vars(&[("base_url", "https://api.x.com"), ("id", "42")]);
        assert_eq!(
            resolve_vars("{{base_url}}/users/{{ id }}", &v),
            "https://api.x.com/users/42"
        );
    }

    #[test]
    fn mantem_variavel_desconhecida() {
        assert_eq!(
            resolve_vars("Bearer {{token}}", &vars(&[])),
            "Bearer {{token}}"
        );
    }

    #[test]
    fn mantem_chave_sem_fechamento() {
        assert_eq!(resolve_vars("a {{b", &vars(&[("b", "x")])), "a {{b");
    }

    #[test]
    fn texto_sem_variavel_nao_muda() {
        assert_eq!(resolve_vars("ção { } }}", &vars(&[])), "ção { } }}");
    }
}
