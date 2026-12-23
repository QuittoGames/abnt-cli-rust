// cli.rs
// Responsabilidade: parsing de argumentos de topo e dispatch entre render e
// subcomandos `template`.

use std::process::ExitCode;

use crate::service::egine;
use crate::templates::commands as template_commands;
use crate::templates::config::Context;
use crate::templates::registry::Registry;

pub fn run(system_path: &str, args: &[String]) -> ExitCode {
    if args.is_empty() {
        eprintln!("[ERROR] missing arguments");
        print_usage();
        return ExitCode::from(1);
    }

    match args[0].as_str() {
        "template" | "templates" => template_commands::run(system_path, &args[1..]),
        "-h" | "--help" | "help" => {
            print_help();
            ExitCode::SUCCESS
        }
        "-V" | "--version" => {
            println!("abnt runner {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => run_render(system_path, args),
    }
}

fn print_usage() {
    eprintln!(
        "Uso:\n  abnt <arquivo.qmd> [--template <id|caminho>]\n  abnt template <subcomando> [opções]\n  abnt --help"
    );
}

fn print_help() {
    println!(
        r#"ABNT Engine — runner de documentos ABNT (Quarto + LuaLaTeX + abntex2)

Uso:
  abnt <arquivo.qmd> [--template <id|caminho>]
  abnt template <subcomando> [opções]
  abnt --version | --help

Precedência do template no render:
  ABNT_TEMPLATE > --template <id> > YAML do .qmd > template ativo > base

Subcomandos de templates:
  abnt template list
  abnt template search <termo...>
  abnt template use <id> [arquivo.qmd]
  abnt template inject <id> <arquivo.qmd>
  abnt template add <arquivo.tex> [opções]
  abnt template create <id> [opções]
  abnt template remove <id>
  abnt template info <id>
  abnt template preview <id> [--render] [--no-open] [--sample <arq.qmd>]
  abnt template path <id>
  abnt template reindex
  abnt template tui

Rode 'abnt template --help' para detalhes dos subcomandos."#
    );
}

fn run_render(system_path: &str, args: &[String]) -> ExitCode {
    let mut qmd: Option<String> = None;
    let mut flag_template: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--template" {
            i += 1;
            match args.get(i) {
                Some(value) => flag_template = Some(value.clone()),
                None => {
                    eprintln!("[ERROR] --template requer um valor");
                    return ExitCode::from(1);
                }
            }
        } else if let Some(value) = arg.strip_prefix("--template=") {
            if value.is_empty() {
                eprintln!("[ERROR] --template requer um valor");
                return ExitCode::from(1);
            }
            flag_template = Some(value.to_string());
        } else if arg.starts_with('-') {
            eprintln!("[ERROR] flag desconhecida: {arg}");
            return ExitCode::from(1);
        } else if qmd.is_none() {
            qmd = Some(arg.clone());
        } else {
            eprintln!("[ERROR] argumento extra inesperado: {arg}");
            return ExitCode::from(1);
        }
        i += 1;
    }

    let Some(qmd) = qmd else {
        eprintln!("[ERROR] missing qmd filename argument");
        print_usage();
        return ExitCode::from(1);
    };

    let ctx = Context::discover();
    let registry = match Registry::load(&ctx) {
        Ok(registry) => {
            for warning in &registry.warnings {
                eprintln!("[WARN] {warning}");
            }
            registry
        }
        Err(e) => {
            eprintln!("[WARN] falha ao carregar o registro de templates ({e}); usando fallback");
            Registry::fallback(&ctx)
        }
    };

    let resolved = match egine::resolve_render_template(&qmd, flag_template.as_deref(), &registry) {
        Ok(resolved) => resolved,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };

    if std::env::var_os("ABNT_DEBUG").is_some() {
        eprintln!(
            "[DEBUG] template: {} (origem: {})",
            resolved.path.display(),
            resolved.source.label()
        );
    }

    egine::render_pdf(
        system_path,
        &qmd,
        &resolved.path,
        resolved.pass_cli_template,
    )
}
