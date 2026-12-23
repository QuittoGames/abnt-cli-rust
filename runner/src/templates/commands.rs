// commands.rs
// Responsabilidade: subcomandos `abnt template ...` (list, search, use,
// inject, add, create, remove, info, preview, path, reindex, tui).

use std::collections::{HashMap, HashSet};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::config::Context;
use super::index::{load_index, refresh_entries, save_index, seed_repo_index};
use super::registry::Registry;
use super::store::{AddOptions, CreateOptions, add_template, create_template, remove_template};
use crate::service::{preview, yaml};
use crate::ui::{rich, tui};

struct Parsed {
    positional: Vec<String>,
    values: HashMap<String, String>,
    bools: HashSet<String>,
}

fn parse_args(
    args: &[String],
    value_flags: &[&str],
    bool_flags: &[&str],
) -> Result<Parsed, String> {
    let mut positional = Vec::new();
    let mut values = HashMap::new();
    let mut bools = HashSet::new();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if let Some(rest) = arg.strip_prefix("--") {
            let (key, inline) = match rest.split_once('=') {
                Some((k, v)) => (k.to_string(), Some(v.to_string())),
                None => (rest.to_string(), None),
            };
            if bool_flags.contains(&key.as_str()) {
                bools.insert(key);
            } else if value_flags.contains(&key.as_str()) {
                let value = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("flag --{key} requer um valor"))?
                    }
                };
                values.insert(key, value);
            } else {
                return Err(format!("flag desconhecida: --{key}"));
            }
        } else {
            positional.push(arg.clone());
        }
        i += 1;
    }
    Ok(Parsed {
        positional,
        values,
        bools,
    })
}

fn fail(message: impl AsRef<str>) -> ExitCode {
    eprintln!("[ERROR] {}", message.as_ref());
    ExitCode::from(1)
}

fn split_list(value: Option<&String>) -> Vec<String> {
    value
        .map(|v| {
            v.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub fn run(system_path: &str, args: &[String]) -> ExitCode {
    let ctx = Context::discover();

    if args.is_empty() {
        if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
            return cmd_tui(&ctx, system_path);
        }
        return cmd_list(&ctx);
    }

    match args[0].as_str() {
        "tui" => cmd_tui(&ctx, system_path),
        "list" | "ls" => cmd_list(&ctx),
        "search" | "find" => cmd_search(&ctx, &args[1..]),
        "use" => cmd_use(&ctx, &args[1..]),
        "inject" => cmd_inject(&ctx, &args[1..]),
        "add" => cmd_add(&ctx, &args[1..]),
        "create" | "new" => cmd_create(&ctx, &args[1..]),
        "remove" | "rm" => cmd_remove(&ctx, &args[1..]),
        "info" | "show" => cmd_info(&ctx, &args[1..]),
        "preview" => cmd_preview(&ctx, system_path, &args[1..]),
        "path" => cmd_path(&ctx, &args[1..]),
        "reindex" => cmd_reindex(&ctx),
        "-h" | "--help" | "help" => {
            print_template_help();
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("[ERROR] subcomando desconhecido: {other}");
            print_template_help();
            ExitCode::from(1)
        }
    }
}

fn print_template_help() {
    println!(
        r#"Uso: abnt template <subcomando> [opções]

Subcomandos:
  tui                                    Interface interativa (padrão em terminal)
  list                                   Lista templates do repo e do usuário
  search <termo...>                      Busca full-text + metadados (case/acento-insensitive)
  use <id>                               Define o template ativo (persistente)
  use <id> <arquivo.qmd>                 Injeta o template no YAML do .qmd (format.pdf.template)
  inject <id> <arquivo.qmd>              Idem ao use com .qmd
  info <id>                              Mostra metadados, traços do .tex e trecho
  preview <id> [--render] [--no-open]    Preview textual; --render gera PDF real via Quarto
              [--sample <arq.qmd>] [--lines <n>]
  add <arquivo.tex> [--id <id>] [--name <nome>] [--institution <inst>]
      [--description <desc>] [--tags a,b] [--aliases a,b] [--force]
  create <id> [--from <id>] [--name <nome>] [--institution <inst>]
      [--description <desc>] [--tags a,b] [--aliases a,b] [--force]
  remove <id>                            Remove template do usuário
  path <id>                              Mostra o caminho absoluto do .tex
  reindex                                Força reindexação dos índices JSON

Índices:
  builtin: <repo>/templetes/index.json
  usuário: %APPDATA%\abnt\index.json (Windows) ou ~/.config/abnt/index.json (Unix)
           (sobrescrevível por ABNT_USER_DIR; repo por ABNT_REPO_DIR)

Precedência do template no render:
  ABNT_TEMPLATE > --template <id> > YAML do .qmd > template ativo > base"#
    );
}

fn cmd_list(ctx: &Context) -> ExitCode {
    match Registry::load(ctx) {
        Ok(registry) => {
            rich::print_warnings(&registry);
            rich::print_list(&registry);
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

fn cmd_search(ctx: &Context, args: &[String]) -> ExitCode {
    let query = args.join(" ").trim().to_string();
    if query.is_empty() {
        return fail("uso: abnt template search <termo>");
    }
    match Registry::load(ctx) {
        Ok(registry) => {
            rich::print_warnings(&registry);
            let hits = registry.search(&query);
            rich::print_search(&registry, &query, &hits);
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

fn cmd_use(ctx: &Context, args: &[String]) -> ExitCode {
    let parsed = match parse_args(args, &[], &[]) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    if parsed.positional.is_empty() {
        return fail("uso: abnt template use <id> [arquivo.qmd]");
    }
    let key = &parsed.positional[0];
    if parsed.positional.len() >= 2 {
        return cmd_inject_with(ctx, key, &parsed.positional[1]);
    }
    match Registry::load(ctx) {
        Ok(mut registry) => {
            rich::print_warnings(&registry);
            match registry.set_active(key) {
                Ok(id) => {
                    let color = rich::use_color();
                    println!("Template ativo definido: {}", rich::green(&id, color));
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        Err(e) => fail(e),
    }
}

fn cmd_inject(ctx: &Context, args: &[String]) -> ExitCode {
    let parsed = match parse_args(args, &[], &[]) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    if parsed.positional.len() < 2 {
        return fail("uso: abnt template inject <id> <arquivo.qmd>");
    }
    cmd_inject_with(ctx, &parsed.positional[0], &parsed.positional[1])
}

fn cmd_inject_with(ctx: &Context, key: &str, qmd: &str) -> ExitCode {
    let registry = match Registry::load(ctx) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    rich::print_warnings(&registry);
    let Some(entry) = registry.get(key) else {
        return fail(format!(
            "template '{key}' não encontrado (veja 'abnt template list')"
        ));
    };
    if entry.missing {
        return fail(format!(
            "arquivo do template '{}' está ausente: '{}'",
            entry.entry.id,
            entry.path.display()
        ));
    }
    match yaml::inject_template_into_file(Path::new(qmd), &entry.path) {
        Ok(written) => {
            println!("Template '{}' injetado em '{}'", entry.entry.id, qmd);
            println!("  format.pdf.template = {written}");
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

fn cmd_add(ctx: &Context, args: &[String]) -> ExitCode {
    let parsed = match parse_args(
        args,
        &[
            "id",
            "name",
            "institution",
            "description",
            "tags",
            "aliases",
        ],
        &["force"],
    ) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    if parsed.positional.len() != 1 {
        return fail("uso: abnt template add <arquivo.tex> [opções]");
    }
    let opts = AddOptions {
        path: PathBuf::from(&parsed.positional[0]),
        id: parsed.values.get("id").cloned(),
        name: parsed.values.get("name").cloned(),
        institution: parsed.values.get("institution").cloned(),
        description: parsed.values.get("description").cloned(),
        tags: split_list(parsed.values.get("tags")),
        aliases: split_list(parsed.values.get("aliases")),
        force: parsed.bools.contains("force"),
    };
    match add_template(ctx, opts) {
        Ok(entry) => {
            let color = rich::use_color();
            println!("Template adicionado: {}", rich::green(&entry.id, color));
            println!("  arquivo: {}", ctx.user_dir.join(&entry.file).display());
            println!("  use 'abnt template use {}' para ativá-lo", entry.id);
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

fn cmd_create(ctx: &Context, args: &[String]) -> ExitCode {
    let parsed = match parse_args(
        args,
        &[
            "from",
            "name",
            "institution",
            "description",
            "tags",
            "aliases",
        ],
        &["force"],
    ) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    if parsed.positional.len() != 1 {
        return fail("uso: abnt template create <id> [opções]");
    }
    let opts = CreateOptions {
        id: parsed.positional[0].clone(),
        from: parsed.values.get("from").cloned(),
        name: parsed.values.get("name").cloned(),
        institution: parsed.values.get("institution").cloned(),
        description: parsed.values.get("description").cloned(),
        tags: split_list(parsed.values.get("tags")),
        aliases: split_list(parsed.values.get("aliases")),
        force: parsed.bools.contains("force"),
    };
    match create_template(ctx, opts) {
        Ok(entry) => {
            let color = rich::use_color();
            println!("Template criado: {}", rich::green(&entry.id, color));
            println!("  arquivo: {}", ctx.user_dir.join(&entry.file).display());
            println!(
                "  edite o .tex e rode 'abnt template preview {} --render'",
                entry.id
            );
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

fn cmd_remove(ctx: &Context, args: &[String]) -> ExitCode {
    let parsed = match parse_args(args, &[], &[]) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    if parsed.positional.len() != 1 {
        return fail("uso: abnt template remove <id>");
    }
    match remove_template(ctx, &parsed.positional[0]) {
        Ok(id) => {
            let color = rich::use_color();
            println!("Template removido: {}", rich::yellow(&id, color));
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

fn cmd_info(ctx: &Context, args: &[String]) -> ExitCode {
    let parsed = match parse_args(args, &["lines"], &[]) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    if parsed.positional.len() != 1 {
        return fail("uso: abnt template info <id> [--lines <n>]");
    }
    let max_lines = match parsed.values.get("lines") {
        Some(raw) => match raw.parse::<usize>() {
            Ok(n) => Some(n),
            Err(_) => return fail(format!("valor inválido para --lines: '{raw}'")),
        },
        None => Some(30),
    };
    let registry = match Registry::load(ctx) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    rich::print_warnings(&registry);
    let Some(entry) = registry.get(&parsed.positional[0]) else {
        return fail(format!(
            "template '{}' não encontrado (veja 'abnt template list')",
            parsed.positional[0]
        ));
    };
    rich::print_preview(entry, registry.active_id().as_deref(), max_lines);
    ExitCode::SUCCESS
}

fn cmd_preview(ctx: &Context, system_path: &str, args: &[String]) -> ExitCode {
    let parsed = match parse_args(args, &["sample", "lines"], &["render", "no-open"]) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    if parsed.positional.len() != 1 {
        return fail(
            "uso: abnt template preview <id> [--render] [--no-open] [--sample <arq.qmd>] [--lines <n>]",
        );
    }
    let registry = match Registry::load(ctx) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    rich::print_warnings(&registry);
    let Some(entry) = registry.get(&parsed.positional[0]) else {
        return fail(format!(
            "template '{}' não encontrado (veja 'abnt template list')",
            parsed.positional[0]
        ));
    };

    let max_lines = match parsed.values.get("lines") {
        Some(raw) => match raw.parse::<usize>() {
            Ok(n) => Some(n),
            Err(_) => return fail(format!("valor inválido para --lines: '{raw}'")),
        },
        None => Some(40),
    };
    rich::print_preview(entry, registry.active_id().as_deref(), max_lines);

    if parsed.bools.contains("render") {
        let sample = parsed.values.get("sample").map(PathBuf::from);
        let open = !parsed.bools.contains("no-open");
        let color = rich::use_color();
        println!();
        println!("{}", rich::bold("Renderizando prévia com Quarto...", color));
        match preview::render_sample(system_path, &entry.path, sample.as_deref(), open) {
            Ok(pdf) => {
                println!("[OK] PDF gerado: {}", pdf.display());
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        }
    } else {
        println!();
        println!(
            "{}",
            rich::dim(
                "Dica: '--render' gera o PDF real com Quarto; '--render --no-open' só gera o arquivo.",
                rich::use_color()
            )
        );
        ExitCode::SUCCESS
    }
}

fn cmd_path(ctx: &Context, args: &[String]) -> ExitCode {
    let parsed = match parse_args(args, &[], &[]) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    if parsed.positional.len() != 1 {
        return fail("uso: abnt template path <id>");
    }
    let registry = match Registry::load(ctx) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    match registry.get(&parsed.positional[0]) {
        Some(entry) => {
            println!("{}", entry.path.display());
            ExitCode::SUCCESS
        }
        None => fail(format!(
            "template '{}' não encontrado (veja 'abnt template list')",
            parsed.positional[0]
        )),
    }
}

fn cmd_reindex(ctx: &Context) -> ExitCode {
    let color = rich::use_color();

    if let (Some(dir), Some(path)) = (ctx.repo_templates_dir(), ctx.repo_index_path()) {
        let mut index = if path.exists() {
            match load_index(&path) {
                Ok(idx) => idx,
                Err(e) => return fail(e),
            }
        } else {
            seed_repo_index(&dir)
        };
        let (_, warnings) = refresh_entries(&mut index, &dir);
        for w in &warnings {
            eprintln!("[WARN] {w}");
        }
        if let Err(e) = save_index(&path, &index) {
            return fail(e);
        }
        println!(
            "repo: {} template(s) em {}",
            rich::bold(&index.templates.len().to_string(), color),
            path.display()
        );
    }

    let user_path = ctx.user_index_path();
    let mut user_index = match load_index(&user_path) {
        Ok(idx) => idx,
        Err(e) => return fail(e),
    };
    if user_path.exists() || !user_index.templates.is_empty() {
        let (_, warnings) = refresh_entries(&mut user_index, &ctx.user_dir);
        for w in &warnings {
            eprintln!("[WARN] {w}");
        }
        if let Err(e) = save_index(&user_path, &user_index) {
            return fail(e);
        }
        println!(
            "user: {} template(s) em {}",
            rich::bold(&user_index.templates.len().to_string(), color),
            user_path.display()
        );
    } else {
        println!("user: nenhum índice ainda ({})", user_path.display());
    }

    ExitCode::SUCCESS
}

fn cmd_tui(ctx: &Context, system_path: &str) -> ExitCode {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return fail(
            "a TUI requer um terminal interativo (use 'abnt template list' em scripts/CI)",
        );
    }
    match tui::run(ctx, system_path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(e),
    }
}
