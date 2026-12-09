use super::*;

// Os segredos de exemplo são montados na hora: este arquivo não guarda nenhum.
fn join(parts: &[&str]) -> String {
    parts.concat()
}

fn scanner() -> Scanner {
    Scanner::default()
}

fn rules_in(line: &str) -> Vec<String> {
    scanner()
        .scan_line("src/x.rs", 1, line)
        .into_iter()
        .map(|f| f.rule)
        .collect()
}

#[test]
fn provider_tokens_are_found() {
    let cases = [
        (
            join(&["key = \"AKIA", "IOSFODNN7EXAMPLE\""]),
            "aws-access-key",
        ),
        (
            join(&[
                "aws_secret_access_key = wJalrXUtnFEMI/K7MDENG/",
                "bPxRfiCYzQ1w2E3r4T",
            ]),
            "aws-secret-key",
        ),
        (
            join(&["ghp_", "1234567890abcdefghijABCDEFGHIJ123456"]),
            "github-token",
        ),
        (
            join(&[
                "github_pat_",
                "11ABCDEFG0123456789_abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123",
            ]),
            "github-pat",
        ),
        (join(&["glpat-", "xY12abCD34efGH56ijKL"]), "gitlab-token"),
        (join(&["xoxb-", "123456789012-abcdefghijkl"]), "slack-token"),
        (
            join(&[
                "https://hooks.slack.com/services/",
                "T00000000/B00000000/XXXXXXXXXXXXXXXXXXXXXXXX",
            ]),
            "slack-webhook",
        ),
        (
            join(&["sk_live_", "4eC39HqLyjWDarjtT1zdp7dc"]),
            "stripe-key",
        ),
        (
            join(&["AIza", "SyD-1234567890abcdefghijklmnopqrstu"]),
            "google-api-key",
        ),
        (
            join(&[
                "sk-proj-",
                "abcdEFGH1234ijklMNOP5678qrstUVWX9012yzabCDEF3456",
            ]),
            "openai-key",
        ),
        (
            join(&["sk-ant-api03-", &"aB3dE6gH9jK2mN5pQ8sT1vW4yZ7".repeat(4)]),
            "anthropic-key",
        ),
        (
            join(&["-----BEGIN RSA ", "PRIVATE KEY-----"]),
            "private-key",
        ),
        (
            join(&["-----BEGIN OPENSSH ", "PRIVATE KEY-----"]),
            "private-key",
        ),
        (
            join(&[
                "token: eyJhbGciOiJIUzI1NiJ9",
                ".eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
            ]),
            "jwt",
        ),
        (
            join(&[
                "//registry.npmjs.org/:_authToken=npm_",
                "abcdefghijklmnopqrstuvwxyz0123456789",
            ]),
            "npm-token",
        ),
        (
            join(&["postgres://admin:", "Xk9mQ2vLp7@db.internal:5432/app"]),
            "url-password",
        ),
        (
            join(&["DB_PASSWORD = \"Tr0ub4dor&", "3x\""]),
            "secret-assignment",
        ),
    ];
    for (line, rule) in cases {
        let found = rules_in(&line);
        assert!(
            found.iter().any(|r| r == rule),
            "{rule} not found in {line}: {found:?}"
        );
    }
}

#[test]
fn random_strings_are_found_but_hashes_and_names_are_not() {
    let random = join(&["let k = \"Zx8Qm2Lp9Vt4Rb7Nc1Hs", "6Kd3Wf5Jg0Ye8Ua2Io\";"]);
    assert_eq!(rules_in(&random), vec!["entropy".to_owned()]);
    for line in [
        // Um hash de commit, um checksum, identificadores, um caminho, uma imagem base64.
        "let id = \"9fceb02d0ae598e95dc970b74767f19372d61af8\";",
        "checksum = \"2d0ae598e95dc970b74767f19372d61af89fceb02d0ae598e95dc970b74767f1\"",
        "use crate::ui::sidebar_model::RepoPrefsWithLongNamesAndMore;",
        "const P: &str = \"/usr/share/icons/hicolor/256x256/apps/raven.png\";",
        "src=\"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk\"",
        "let token = std::env::var(\"GITHUB_TOKEN\")?;",
        "password: \"changeme123\",",
        "api_key = \"${API_KEY}\"",
        "secret = \"<your secret here>\"",
        "https://user:password@example.com/repo.git",
        "let url = format!(\"https://{user}:{token}@{host}\");",
        "AKIAEXAMPLE",
    ] {
        assert!(
            rules_in(line).is_empty(),
            "false positive: {line}: {:?}",
            rules_in(line)
        );
    }
}

#[test]
fn allow_comment_and_masked_report() {
    let line = join(&["k = \"ghp_", "1234567890abcdefghijABCDEFGHIJ123456\""]);
    assert!(rules_in(&format!("{line} // raven:allow")).is_empty());
    assert!(!rules_in(&format!("{line} // spider:allow")).is_empty());
    // O segredo aparece mascarado no relato.
    let f = &scanner().scan_line("a.rs", 1, &line)[0];
    assert!(!f.text.contains("1234567890abcdefghij"));
    assert!(f.text.contains("ghp_"));
    assert_eq!(f.name, "Token do GitHub");
}

#[test]
fn custom_patterns_and_disabled_rules() {
    let config = Config {
        disabled: vec!["aws-access-key".into()],
        custom: vec![
            CustomPattern {
                name: "Internal token".into(),
                regex: r"ACME-[0-9]{6}".into(),
            },
            CustomPattern {
                name: "Broken".into(),
                regex: "([".into(),
            },
        ],
        ..Default::default()
    };
    let (s, errors) = Scanner::new(&config);
    assert_eq!(errors.len(), 1);
    let f = s.scan_line("a", 3, "id = ACME-123456");
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].name, "Internal token");
    assert_eq!(f[0].line, 3);
    assert!(
        s.scan_line("a", 1, &join(&["AKIA", "IOSFODNN7EXAMPLE"]))
            .is_empty()
    );
}

#[test]
fn sensitive_files() {
    for p in [
        ".env",
        "app/.env.production",
        "deploy/server.pem",
        "home/.ssh/id_ed25519",
    ] {
        assert!(sensitive_file(p).is_some(), "{p}");
    }
    for p in [
        ".env.example",
        ".env.sample",
        "src/env.rs",
        "README.md",
        "keys.rs",
    ] {
        assert!(sensitive_file(p).is_none(), "{p}");
    }
}

#[test]
fn sensitive_paths_and_disabled_checks() {
    let s = scanner();
    assert_eq!(
        s.scan_path("conf\\.env").map(|f| f.name),
        Some("Arquivo de ambiente".to_owned())
    );
    let off = Scanner::new(&Config {
        sensitive_files: false,
        entropy: false,
        ..Default::default()
    })
    .0;
    assert!(off.scan_path(".env").is_none());
    let random = join(&["let k = \"Zx8Qm2Lp9Vt4Rb7Nc1Hs", "6Kd3Wf5Jg0Ye8Ua2Io\";"]);
    assert!(off.scan_line("a.rs", 1, &random).is_empty());
    assert_eq!(s.scan_text("a.txt", &format!("ok\n{random}\n"))[0].line, 2);
}
