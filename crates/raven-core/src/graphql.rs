//! GraphQL: corpo `{query, variables}`, introspecção e um resumo do schema em
//! SDL (para a IA ler sem o JSON gigante da introspecção).

use serde_json::Value;

/// Pergunta padrão de introspecção (a dos clientes GraphQL, sem descrições
/// de argumentos para ficar menor).
pub const INTROSPECTION: &str = r#"query IntrospectionQuery {
  __schema {
    queryType { name }
    mutationType { name }
    subscriptionType { name }
    types { ...FullType }
    directives { name description locations args { ...InputValue } }
  }
}
fragment FullType on __Type {
  kind name description
  fields(includeDeprecated: true) { name description args { ...InputValue } type { ...TypeRef } isDeprecated deprecationReason }
  inputFields { ...InputValue }
  interfaces { ...TypeRef }
  enumValues(includeDeprecated: true) { name description isDeprecated deprecationReason }
  possibleTypes { ...TypeRef }
}
fragment InputValue on __InputValue { name description type { ...TypeRef } defaultValue }
fragment TypeRef on __Type {
  kind name
  ofType { kind name ofType { kind name ofType { kind name ofType { kind name ofType { kind name ofType { kind name ofType { kind name } } } } } } }
}"#;

/// Corpo JSON de uma operação. `variables` é texto (pode ter `{{variáveis}}`,
/// resolvidas depois junto com o resto do corpo).
pub fn payload(query: &str, variables: &str, operation: Option<&str>) -> String {
    let vars = if variables.trim().is_empty() {
        "{}"
    } else {
        variables.trim()
    };
    let op = operation
        .filter(|o| !o.trim().is_empty())
        .map(|o| format!(",\n  \"operationName\": {}", Value::from(o.trim())))
        .unwrap_or_default();
    format!(
        "{{\n  \"query\": {},\n  \"variables\": {vars}{op}\n}}",
        Value::from(query)
    )
}

fn type_ref(t: &Value) -> String {
    match t.get("kind").and_then(Value::as_str) {
        Some("NON_NULL") => format!("{}!", type_ref(&t["ofType"])),
        Some("LIST") => format!("[{}]", type_ref(&t["ofType"])),
        _ => t
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string(),
    }
}

fn args(f: &Value) -> String {
    let a: Vec<String> = f
        .get("args")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|a| {
            let mut s = format!(
                "{}: {}",
                a["name"].as_str().unwrap_or("?"),
                type_ref(&a["type"])
            );
            if let Some(d) = a.get("defaultValue").and_then(Value::as_str) {
                s.push_str(&format!(" = {d}"));
            }
            s
        })
        .collect();
    if a.is_empty() {
        String::new()
    } else {
        format!("({})", a.join(", "))
    }
}

/// Schema da introspecção (`data` ou `data.__schema`) em SDL compacto.
pub fn sdl(data: &Value) -> String {
    let schema = data.get("__schema").unwrap_or(data);
    let mut out = String::new();
    let root = |k: &str| {
        schema
            .pointer(&format!("/{k}/name"))
            .and_then(Value::as_str)
    };
    let roots: Vec<String> = [
        ("query", root("queryType")),
        ("mutation", root("mutationType")),
        ("subscription", root("subscriptionType")),
    ]
    .into_iter()
    .filter_map(|(k, v)| v.map(|v| format!("  {k}: {v}")))
    .collect();
    if !roots.is_empty() {
        out.push_str(&format!("schema {{\n{}\n}}\n\n", roots.join("\n")));
    }
    for t in schema
        .get("types")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = t["name"].as_str().unwrap_or("");
        if name.starts_with("__") {
            continue;
        }
        let builtin =
            t["kind"] == "SCALAR" && matches!(name, "String" | "Int" | "Float" | "Boolean" | "ID");
        if builtin {
            continue;
        }
        if let Some(d) = t.get("description").and_then(Value::as_str)
            && !d.trim().is_empty()
        {
            out.push_str(&format!("\"\"\"{}\"\"\"\n", d.trim()));
        }
        match t["kind"].as_str().unwrap_or("") {
            "SCALAR" => {
                out.push_str(&format!("scalar {name}\n\n"));
                continue;
            }
            "ENUM" => {
                let vals: Vec<&str> = t["enumValues"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v["name"].as_str())
                    .collect();
                out.push_str(&format!("enum {name} {{ {} }}\n\n", vals.join(" ")));
                continue;
            }
            "UNION" => {
                let ts: Vec<String> = t["possibleTypes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(type_ref)
                    .collect();
                out.push_str(&format!("union {name} = {}\n\n", ts.join(" | ")));
                continue;
            }
            kind => {
                let kw = match kind {
                    "INPUT_OBJECT" => "input",
                    "INTERFACE" => "interface",
                    _ => "type",
                };
                let ifaces: Vec<String> = t["interfaces"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(type_ref)
                    .collect();
                let imp = if ifaces.is_empty() {
                    String::new()
                } else {
                    format!(" implements {}", ifaces.join(" & "))
                };
                out.push_str(&format!("{kw} {name}{imp} {{\n"));
                let fields = t
                    .get("fields")
                    .filter(|f| f.is_array())
                    .or_else(|| t.get("inputFields"))
                    .and_then(Value::as_array);
                for f in fields.into_iter().flatten() {
                    let dep = if f["isDeprecated"].as_bool() == Some(true) {
                        " @deprecated"
                    } else {
                        ""
                    };
                    out.push_str(&format!(
                        "  {}{}: {}{dep}\n",
                        f["name"].as_str().unwrap_or("?"),
                        args(f),
                        type_ref(&f["type"])
                    ));
                }
                out.push_str("}\n\n");
            }
        }
    }
    out.trim_end().to_string() + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn corpo_da_operacao() {
        let p = payload(
            "query($id: ID!) { user(id: $id) { nome } }",
            "{\"id\": \"{{id}}\"}",
            Some("U"),
        );
        let v: Value = serde_json::from_str(&p).unwrap();
        assert_eq!(v["variables"]["id"], "{{id}}");
        assert_eq!(v["operationName"], "U");
        assert!(
            serde_json::from_str::<Value>(&payload("{ a }", "  ", None)).unwrap()["variables"]
                .is_object()
        );
    }

    #[test]
    fn sdl_da_introspeccao() {
        let nn = |n: &str| json!({"kind": "NON_NULL", "ofType": {"kind": "SCALAR", "name": n}});
        let data = json!({"__schema": {
            "queryType": {"name": "Query"},
            "mutationType": null,
            "types": [
                {"kind": "OBJECT", "name": "Query", "fields": [
                    {"name": "user", "args": [{"name": "id", "type": nn("ID")}],
                     "type": {"kind": "OBJECT", "name": "User"}},
                    {"name": "users", "args": [],
                     "type": {"kind": "LIST", "ofType": {"kind": "OBJECT", "name": "User"}}}
                ], "interfaces": []},
                {"kind": "OBJECT", "name": "User", "description": "Pessoa", "fields": [
                    {"name": "nome", "args": [], "type": nn("String")},
                    {"name": "velho", "args": [], "type": {"kind": "SCALAR", "name": "Int"}, "isDeprecated": true}
                ], "interfaces": []},
                {"kind": "ENUM", "name": "Papel", "enumValues": [{"name": "ADMIN"}, {"name": "USER"}]},
                {"kind": "INPUT_OBJECT", "name": "NovoUser", "fields": null, "inputFields": [{"name": "nome", "type": nn("String")}]},
                {"kind": "SCALAR", "name": "String", "description": "Texto nativo"},
                {"kind": "OBJECT", "name": "__Type", "fields": []}
            ]
        }});
        let s = sdl(&data);
        assert!(s.contains("schema {\n  query: Query\n}"), "{s}");
        assert!(
            s.contains("  user(id: ID!): User\n  users: [User]\n"),
            "{s}"
        );
        assert!(
            s.contains(
                "\"\"\"Pessoa\"\"\"\ntype User {\n  nome: String!\n  velho: Int @deprecated"
            ),
            "{s}"
        );
        assert!(s.contains("enum Papel { ADMIN USER }"), "{s}");
        assert!(s.contains("input NovoUser {\n  nome: String!\n}"), "{s}");
        assert!(
            !s.contains("__Type") && !s.contains("scalar String") && !s.contains("Texto nativo"),
            "{s}"
        );
    }
}
