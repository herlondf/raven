//! `raven-cli`: usa o mesmo núcleo do app, sem tela.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use raven_core::{RunReport, Session};

#[derive(Parser)]
#[command(name = "raven-cli", version, about = "Raven na linha de comando")]
struct Cli {
    /// Pasta do workspace (com raven.yaml).
    #[arg(short, long, default_value = ".", global = true)]
    workspace: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Roda os testes de uma pasta (ou de tudo). Sai com código 1 se algo falhar.
    Run {
        /// Pasta ou requisição, relativo a collections/. Vazio = tudo.
        #[arg(default_value = "")]
        target: String,
        /// Ambiente a usar.
        #[arg(short, long)]
        env: Option<String>,
        /// Relatório em JSON.
        #[arg(long)]
        json: bool,
        /// CSV ou JSON com dados: uma volta por linha, colunas viram variáveis.
        #[arg(short, long)]
        data: Option<PathBuf>,
        /// Número de voltas (sem --data).
        #[arg(short = 'n', long)]
        iterations: Option<usize>,
        /// Espera entre requisições, em ms.
        #[arg(long, default_value_t = 0)]
        delay: u64,
        /// Para na primeira falha.
        #[arg(long)]
        bail: bool,
        /// Grava relatório JUnit (XML) para o CI.
        #[arg(long, value_name = "ARQUIVO")]
        junit: Option<PathBuf>,
        /// Grava relatório HTML.
        #[arg(long, value_name = "ARQUIVO")]
        html: Option<PathBuf>,
    },
    /// Dispara uma requisição e mostra a resposta.
    Send {
        path: String,
        #[arg(short, long)]
        env: Option<String>,
    },
    /// Importa Postman, OpenAPI/Swagger, Insomnia, HAR ou a pasta do Bruno.
    Import {
        file: PathBuf,
        /// Pasta de destino, relativo a collections/.
        #[arg(long, default_value = "")]
        into: String,
    },
    /// Gera OpenAPI 3 (YAML) de uma pasta (ou de tudo).
    ExportOpenapi {
        /// Pasta, relativo a collections/. Vazio = tudo.
        #[arg(default_value = "")]
        target: String,
        /// Arquivo de saída (sem ele, escreve na tela).
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Ambiente para resolver o servidor (base_url).
        #[arg(short, long)]
        env: Option<String>,
    },
    /// Gera a documentação (HTML se o arquivo terminar em .html, senão Markdown).
    Docs {
        /// Pasta ou requisição, relativo a collections/. Vazio = tudo.
        #[arg(default_value = "")]
        target: String,
        /// Arquivo de saída (sem ele, escreve o Markdown na tela).
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Cria um workspace novo.
    Init {
        #[arg(long)]
        name: Option<String>,
    },
    /// Mostra a árvore de requisições.
    List,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(code) => code,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::from(2)
        }
    }
}

async fn run(cli: Cli) -> Result<ExitCode, raven_core::Error> {
    let session = Session::new();
    if let Cmd::Init { name } = &cli.cmd {
        let name = name.clone().unwrap_or_else(|| {
            std::fs::canonicalize(&cli.workspace)
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "workspace".into())
        });
        std::fs::create_dir_all(&cli.workspace).ok();
        session.create_workspace(&cli.workspace, &name)?;
        println!("workspace criado em {}", cli.workspace.display());
        return Ok(ExitCode::SUCCESS);
    }
    session.open_workspace(&cli.workspace)?;
    match cli.cmd {
        Cmd::Run {
            target,
            env,
            json,
            data,
            iterations,
            delay,
            bail,
            junit,
            html,
        } => {
            let opts = raven_core::RunOptions {
                environment: env,
                data: match &data {
                    Some(f) => raven_core::data::load(f)?,
                    None => Vec::new(),
                },
                iterations,
                delay_ms: delay,
                bail,
            };
            let report = session.run_with(&target, &opts).await?;
            if let Some(f) = &junit {
                session.export_run(f, "junit")?;
                eprintln!("JUnit em {}", f.display());
            }
            if let Some(f) = &html {
                session.export_run(f, "html")?;
                eprintln!("HTML em {}", f.display());
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap());
            } else {
                print_report(&report);
            }
            Ok(if report.passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Cmd::Send { path, env } => {
            if env.is_some() {
                session.set_active_environment(env.as_deref())?;
            }
            let o = session.send_path(&path).await?;
            if let Some(s) = &o.sent {
                eprintln!("> {} {}", s.method, s.url);
            }
            if let Some(r) = &o.response {
                eprintln!(
                    "< {} {} ({} ms, {} B)",
                    r.status, r.status_text, r.elapsed_ms, r.size
                );
                println!("{}", r.body);
            }
            for t in &o.tests {
                eprintln!("{} {}", if t.passed { "✓" } else { "✗" }, t.name);
            }
            for l in &o.logs {
                eprintln!("log: {l}");
            }
            if let Some(e) = &o.error {
                eprintln!("erro: {e}");
            }
            Ok(if o.passed() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Cmd::Import { file, into } => {
            let rep = session.import_file(&file, &into)?;
            let n = |q: usize, one: &str, many: &str| {
                format!("{q} {}", if q == 1 { one } else { many })
            };
            if rep.kind == "dump" {
                println!(
                    "exportação do Postman \"{}\" importada: {}, {}, {} em {}",
                    rep.name,
                    n(rep.collections, "collection", "collections"),
                    n(rep.environments, "ambiente", "ambientes"),
                    n(rep.requests, "requisição", "requisições"),
                    n(rep.folders, "pasta", "pastas")
                );
            } else if rep.kind == "environment" {
                println!(
                    "ambiente \"{}\" importado como {}: {}",
                    rep.name,
                    rep.target,
                    n(rep.variables, "variável", "variáveis")
                );
            } else {
                println!(
                    "collection \"{}\" importada em {}: {}, {}, {}",
                    rep.name,
                    rep.target,
                    n(rep.requests, "requisição", "requisições"),
                    n(rep.folders, "pasta", "pastas"),
                    n(rep.variables, "variável", "variáveis")
                );
            }
            for w in &rep.warnings {
                println!("  aviso: {w}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::ExportOpenapi { target, out, env } => {
            if env.is_some() {
                session.set_active_environment(env.as_deref())?;
            }
            let (yaml, warnings) = session.export_openapi(&target)?;
            for w in &warnings {
                eprintln!("aviso: {w}");
            }
            match out {
                Some(f) => {
                    std::fs::write(&f, yaml)
                        .map_err(|e| raven_core::Error::Other(format!("{}: {e}", f.display())))?;
                    eprintln!("OpenAPI em {}", f.display());
                }
                None => print!("{yaml}"),
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Docs { target, out } => {
            match out {
                Some(f) => {
                    session.export_docs(&target, &f)?;
                    eprintln!("Documentação em {}", f.display());
                }
                None => print!("{}", session.docs(&target)?.markdown),
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::List => {
            fn walk(nodes: &[raven_core::Node], depth: usize) {
                for n in nodes {
                    match n {
                        raven_core::Node::Folder { name, children, .. } => {
                            println!("{}{name}/", "  ".repeat(depth));
                            walk(children, depth + 1);
                        }
                        raven_core::Node::Request { name, method, path } => {
                            println!("{}{method:<7} {name}  ({path})", "  ".repeat(depth));
                        }
                    }
                }
            }
            walk(&session.tree()?, 0);
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Init { .. } => unreachable!(),
    }
}

fn print_report(r: &RunReport) {
    for item in &r.items {
        if r.iterations > 1
            && r.items.iter().position(|i| i.iteration == item.iteration)
                == r.items.iter().position(|i| std::ptr::eq(i, item))
        {
            println!("── volta {} de {}", item.iteration + 1, r.iterations);
        }
        let status = item
            .status
            .map(|s| s.to_string())
            .unwrap_or_else(|| "---".into());
        let time = item
            .elapsed_ms
            .map(|t| format!("{t} ms"))
            .unwrap_or_default();
        println!(
            "{} {:<7} {}  {status}  {time}",
            if item.passed { "✓" } else { "✗" },
            item.method,
            item.name
        );
        for t in &item.tests {
            if t.passed {
                println!("    ✓ {}", t.name);
            } else {
                println!("    ✗ {}: {}", t.name, t.error.clone().unwrap_or_default());
            }
        }
        if let Some(e) = &item.error {
            println!("    erro: {e}");
        }
    }
    let n = |q: usize, one: &str, many: &str| format!("{q} {}", if q == 1 { one } else { many });
    println!(
        "\n{} ({} com falha), {} ({} com falha), {} ms{}",
        n(r.requests, "requisição", "requisições"),
        r.failed_requests,
        n(r.tests, "teste", "testes"),
        r.failed_tests,
        r.duration_ms,
        r.environment
            .as_ref()
            .map(|e| format!(", ambiente {e}"))
            .unwrap_or_default()
    );
}
