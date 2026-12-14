//! Variáveis `{{nome}}` em URL, headers e corpo.

use std::collections::HashMap;

/// Variáveis dinâmicas (`{{$uuid}}`...), com os nomes do Postman também.
/// Valem só quando ninguém definiu uma variável com o mesmo nome.
pub const DYNAMIC: &[(&str, &str)] = &[
    ("$uuid", "UUID v4 aleatório"),
    ("$guid", "UUID v4 aleatório (Postman)"),
    ("$randomUUID", "UUID v4 aleatório (Postman)"),
    ("$timestamp", "segundos desde 1970"),
    ("$timestampMs", "milissegundos desde 1970"),
    ("$isoTimestamp", "data e hora em ISO 8601, UTC"),
    ("$isoDate", "data em ISO 8601 (AAAA-MM-DD), UTC"),
    ("$randomInt", "inteiro de 0 a 1000"),
    ("$randomBoolean", "true ou false"),
    ("$randomEmail", "e-mail aleatório"),
    ("$randomFirstName", "nome aleatório"),
    ("$randomLastName", "sobrenome aleatório"),
];

/// Gera, uma vez, o valor de cada variável dinâmica que aparece em `text` e
/// não está em `vars`. Assim o mesmo `{{$uuid}}` vale igual na URL, nos headers,
/// no corpo e no que a tela mostra como enviado.
pub fn add_dynamic(vars: &mut HashMap<String, String>, text: &str) {
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { return };
        let name = after[..end].trim();
        if name.starts_with('$')
            && !vars.contains_key(name)
            && let Some(v) = dynamic_value(name)
        {
            vars.insert(name.to_string(), v);
        }
        rest = &after[end + 2..];
    }
}

fn dynamic_value(name: &str) -> Option<String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    let n = u64::from_le_bytes(b[..8].try_into().unwrap());
    const FIRST: &[&str] = &[
        "Ana", "Bruno", "Carla", "Diego", "Elisa", "Felipe", "Gabi", "Heitor", "Iara", "João",
        "Lia", "Marcos",
    ];
    const LAST: &[&str] = &[
        "Silva", "Souza", "Costa", "Lima", "Rocha", "Alves", "Pereira", "Gomes", "Ribeiro",
        "Martins",
    ];
    Some(match name {
        "$uuid" | "$guid" | "$randomUUID" => {
            b[6] = (b[6] & 0x0f) | 0x40;
            b[8] = (b[8] & 0x3f) | 0x80;
            let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
            format!(
                "{}-{}-{}-{}-{}",
                &h[..8],
                &h[8..12],
                &h[12..16],
                &h[16..20],
                &h[20..]
            )
        }
        "$timestamp" => now.as_secs().to_string(),
        "$timestampMs" => now.as_millis().to_string(),
        "$isoTimestamp" => iso(now.as_secs(), now.subsec_millis(), true),
        "$isoDate" => iso(now.as_secs(), 0, false),
        "$randomInt" => (n % 1001).to_string(),
        "$randomBoolean" => (n % 2 == 0).to_string(),
        "$randomEmail" => {
            format!("{}.{}@exemplo.com", FIRST[(n % 12) as usize], n % 10_000).to_lowercase()
        }
        "$randomFirstName" => FIRST[(n % FIRST.len() as u64) as usize].into(),
        "$randomLastName" => LAST[(n % LAST.len() as u64) as usize].into(),
        _ => return None,
    })
}

/// `2026-12-08T14:05:09.123Z` (ou só a data), sem depender de crate de datas.
pub(crate) fn iso(secs: u64, millis: u32, time: bool) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Dias desde 1970 para ano/mês/dia (algoritmo de Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    if !time {
        return format!("{y:04}-{m:02}-{d:02}");
    }
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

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
    fn dinamicas_geradas_uma_vez() {
        let mut v = vars(&[("$timestamp", "fixo")]);
        add_dynamic(
            &mut v,
            "{{$uuid}}/{{$uuid}}/{{$timestamp}}/{{$nao_existe}}/{{$isoDate}}",
        );
        let u = &v["$uuid"];
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        assert_eq!(v["$timestamp"], "fixo");
        assert!(!v.contains_key("$nao_existe"));
        assert_eq!(v["$isoDate"].len(), 10);
        let out = resolve_vars("{{$uuid}}={{$uuid}}", &v);
        assert_eq!(out, format!("{u}={u}"));
    }

    #[test]
    fn data_iso() {
        assert_eq!(iso(0, 0, true), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1_765_202_709, 123, true), "2025-12-08T14:05:09.123Z");
        assert_eq!(iso(951_782_400, 0, false), "2000-02-29");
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
