// rich.rs
// Responsabilidade: saída "rica" no terminal (cores ANSI, tabelas, preview
// textual) compartilhada entre os subcomandos e a TUI.

use std::env;
use std::io::IsTerminal;

use crate::templates::model::{ResolvedEntry, Source};
use crate::templates::registry::Registry;
use crate::templates::search::SearchHit;
use crate::templates::text::truncate_chars;
use crate::templates::traits::extract_traits;

pub fn use_color() -> bool {
    std::io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none()
}

fn paint(enabled: bool, code: &str, text: &str) -> String {
    if enabled && !text.is_empty() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

pub fn bold(text: &str, color: bool) -> String {
    paint(color, "1", text)
}
pub fn dim(text: &str, color: bool) -> String {
    paint(color, "2", text)
}
pub fn cyan(text: &str, color: bool) -> String {
    paint(color, "36", text)
}
pub fn green(text: &str, color: bool) -> String {
    paint(color, "32", text)
}
pub fn yellow(text: &str, color: bool) -> String {
    paint(color, "33", text)
}
pub fn magenta(text: &str, color: bool) -> String {
    paint(color, "35", text)
}
pub fn red(text: &str, color: bool) -> String {
    paint(color, "31", text)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TexKind {
    Normal,
    Command,
    Variable,
    Comment,
}

/// Divide uma linha LaTeX em spans coloríveis (comando, variável, comentário).
pub fn tex_spans(line: &str) -> Vec<(String, TexKind)> {
    let chars: Vec<char> = line.chars().collect();
    let mut comment_start = None;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            let escaped = i > 0 && chars[i - 1] == '\\';
            if !escaped {
                comment_start = Some(i);
                break;
            }
        }
        i += 1;
    }

    let code_end = comment_start.unwrap_or(chars.len());
    let mut spans: Vec<(String, TexKind)> = Vec::new();
    let mut normal = String::new();
    let mut idx = 0;

    let flush = |normal: &mut String, spans: &mut Vec<(String, TexKind)>| {
        if !normal.is_empty() {
            spans.push((std::mem::take(normal), TexKind::Normal));
        }
    };

    while idx < code_end {
        let ch = chars[idx];
        if ch == '\\' && idx + 1 < code_end {
            let next = chars[idx + 1];
            if next.is_ascii_alphabetic() || next == '@' {
                flush(&mut normal, &mut spans);
                let mut cmd = String::new();
                cmd.push('\\');
                idx += 1;
                while idx < code_end && (chars[idx].is_ascii_alphabetic() || chars[idx] == '@') {
                    cmd.push(chars[idx]);
                    idx += 1;
                }
                spans.push((cmd, TexKind::Command));
                continue;
            }
        }
        if ch == '$' {
            // procura fechamento de $...$ ou $$...$$
            let mut j = idx + 1;
            let double = j < code_end && chars[j] == '$';
            if double {
                j += 1;
            }
            let mut found = None;
            while j < code_end {
                if chars[j] == '$' && !(j > 0 && chars[j - 1] == '\\') {
                    if double {
                        if j + 1 < code_end && chars[j + 1] == '$' {
                            found = Some(j + 1);
                            break;
                        }
                    } else {
                        found = Some(j);
                        break;
                    }
                }
                j += 1;
            }
            if let Some(end) = found {
                flush(&mut normal, &mut spans);
                let text: String = chars[idx..=end].iter().collect();
                spans.push((text, TexKind::Variable));
                idx = end + 1;
                continue;
            }
        }
        normal.push(ch);
        idx += 1;
    }
    flush(&mut normal, &mut spans);

    if let Some(start) = comment_start {
        let comment: String = chars[start..].iter().collect();
        spans.push((comment, TexKind::Comment));
    }
    spans
}

#[derive(Debug, Clone)]
pub enum PreviewLine {
    Heading(String),
    Field(String, String),
    Text(String),
    Code(String),
    Blank,
}

fn source_label(entry: &ResolvedEntry) -> String {
    match (entry.source, entry.shadows, entry.missing) {
        (Source::Builtin, _, true) => "builtin (arquivo ausente)".to_string(),
        (Source::Builtin, _, false) => "builtin".to_string(),
        (Source::User, true, _) => "user (sombreia builtin)".to_string(),
        (Source::User, false, _) => "user".to_string(),
    }
}

/// Monta o preview textual (metadados + traços + trecho do .tex).
pub fn build_preview(entry: &ResolvedEntry, active_id: Option<&str>) -> Vec<PreviewLine> {
    let e = &entry.entry;
    let mut lines = Vec::new();
    let active = active_id
        .map(|id| id.eq_ignore_ascii_case(&e.id))
        .unwrap_or(false);

    lines.push(PreviewLine::Heading(format!("Template '{}'", e.id)));
    lines.push(PreviewLine::Field("Nome".into(), e.name.clone()));
    lines.push(PreviewLine::Field(
        "Instituição".into(),
        if e.institution.is_empty() {
            "—".into()
        } else {
            e.institution.clone()
        },
    ));
    lines.push(PreviewLine::Field("Origem".into(), source_label(entry)));
    lines.push(PreviewLine::Field(
        "Ativo".into(),
        if active { "sim".into() } else { "não".into() },
    ));
    lines.push(PreviewLine::Field(
        "Arquivo".into(),
        entry.path.to_string_lossy().to_string(),
    ));
    lines.push(PreviewLine::Field(
        "Aliases".into(),
        if e.aliases.is_empty() {
            "—".into()
        } else {
            e.aliases.join(", ")
        },
    ));
    lines.push(PreviewLine::Field(
        "Tags".into(),
        if e.tags.is_empty() {
            "—".into()
        } else {
            e.tags.join(", ")
        },
    ));
    if !e.description.is_empty() {
        lines.push(PreviewLine::Field(
            "Descrição".into(),
            e.description.clone(),
        ));
    }
    if !e.sha256.is_empty() {
        let short: String = e.sha256.chars().take(12).collect();
        lines.push(PreviewLine::Field("sha256".into(), short));
    }

    lines.push(PreviewLine::Blank);
    lines.push(PreviewLine::Heading("Traços do .tex".into()));

    let traits = extract_traits(&e.content);
    lines.push(PreviewLine::Field(
        "documentclass".into(),
        match &traits.document_class {
            Some(class) => {
                if traits.class_options.is_empty() {
                    class.clone()
                } else {
                    format!("{} [{}]", class, traits.class_options.join(", "))
                }
            }
            None => "—".into(),
        },
    ));
    lines.push(PreviewLine::Field(
        "Fonte principal".into(),
        traits.main_font.clone().unwrap_or_else(|| "—".into()),
    ));
    lines.push(PreviewLine::Field(
        "parskip / parindent".into(),
        format!(
            "{} / {}",
            traits.parskip.clone().unwrap_or_else(|| "—".into()),
            traits.parindent.clone().unwrap_or_else(|| "—".into())
        ),
    ));
    lines.push(PreviewLine::Field(
        "Estrutura".into(),
        format!(
            "capa: {} · folha de rosto: {} · sumário: {}",
            if traits.has_capa { "sim" } else { "não" },
            if traits.has_folha_rosto {
                "sim"
            } else {
                "não"
            },
            if traits.has_sumario { "sim" } else { "não" }
        ),
    ));
    lines.push(PreviewLine::Field(
        "Includes".into(),
        if traits.includes.is_empty() {
            "—".into()
        } else {
            traits.includes.join(", ")
        },
    ));
    lines.push(PreviewLine::Field(
        "Bibliografia".into(),
        if traits.uses_biblatex {
            if traits.biblatex_style_abnt {
                "biblatex (style=abnt)".into()
            } else {
                "biblatex".into()
            }
        } else {
            "—".into()
        },
    ));
    lines.push(PreviewLine::Field(
        "Tamanho".into(),
        format!("{} linhas · {} bytes", traits.lines, traits.bytes),
    ));

    lines.push(PreviewLine::Blank);
    lines.push(PreviewLine::Heading("Trecho do template (.tex)".into()));
    if e.content.is_empty() {
        lines.push(PreviewLine::Text(
            "(conteúdo não indexado ou arquivo ausente)".into(),
        ));
    } else {
        for line in e.content.lines() {
            lines.push(PreviewLine::Code(line.to_string()));
        }
    }

    lines
}

/// Imprime o preview textual no terminal. `max_code_lines = Some(0)` = todas.
pub fn print_preview(
    entry: &ResolvedEntry,
    active_id: Option<&str>,
    max_code_lines: Option<usize>,
) {
    let color = use_color();
    let preview = build_preview(entry, active_id);
    let mut code_seen = 0usize;
    let mut omitted = 0usize;

    for line in &preview {
        match line {
            PreviewLine::Heading(text) => {
                println!("{}", bold(&format!("── {text} ──"), color));
            }
            PreviewLine::Field(key, value) => {
                println!("  {}: {}", cyan(key, color), value);
            }
            PreviewLine::Text(text) => {
                println!("  {}", dim(text, color));
            }
            PreviewLine::Blank => println!(),
            PreviewLine::Code(text) => match max_code_lines {
                Some(limit) if limit > 0 && code_seen >= limit => {
                    omitted += 1;
                }
                _ => {
                    println!("{}", paint_tex_line(text, color));
                    code_seen += 1;
                }
            },
        }
    }

    if omitted > 0 {
        println!(
            "  {}",
            dim(
                &format!("… {omitted} linha(s) omitida(s); use --lines 0 para mostrar todas"),
                color
            )
        );
    }
}

pub fn paint_tex_line(line: &str, color: bool) -> String {
    let mut out = String::new();
    for (text, kind) in tex_spans(line) {
        let painted = match kind {
            TexKind::Normal => text,
            TexKind::Command => cyan(&text, color),
            TexKind::Variable => yellow(&text, color),
            TexKind::Comment => dim(&text, color),
        };
        out.push_str(&painted);
    }
    out
}

pub fn print_warnings(registry: &Registry) {
    for warning in &registry.warnings {
        eprintln!("[WARN] {warning}");
    }
}

pub fn print_list(registry: &Registry) {
    let color = use_color();
    let active_id = registry.active_id();
    let entries = registry.list_sorted();

    let headers = ["", "ID", "NOME", "INSTITUIÇÃO", "ORIGEM", "TAGS"];
    let mut rows: Vec<[String; 6]> = Vec::new();
    for entry in &entries {
        let e = &entry.entry;
        let marker = if active_id
            .as_deref()
            .map(|a| a.eq_ignore_ascii_case(&e.id))
            .unwrap_or(false)
        {
            "●".to_string()
        } else if entry.missing {
            "!".to_string()
        } else {
            " ".to_string()
        };
        rows.push([
            marker,
            e.id.clone(),
            e.name.clone(),
            if e.institution.is_empty() {
                "—".to_string()
            } else {
                e.institution.clone()
            },
            source_label(entry),
            if e.tags.is_empty() {
                "—".to_string()
            } else {
                e.tags.join(",")
            },
        ]);
    }

    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for row in &rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count().min(40));
        }
    }
    let max_widths = [1usize, 22, 32, 26, 24, 24];
    for i in 0..widths.len() {
        widths[i] = widths[i].min(max_widths[i]);
    }

    let mut header_line = String::new();
    for (i, h) in headers.iter().enumerate() {
        header_line.push_str(&pad(h, widths[i]));
        if i + 1 < headers.len() {
            header_line.push_str("  ");
        }
    }
    println!("{}", bold(header_line.trim_end(), color));
    let total: usize = widths.iter().sum::<usize>() + 2 * (widths.len() - 1);
    println!("{}", dim(&"─".repeat(total), color));

    for row in &rows {
        let mut line = String::new();
        for (i, cell) in row.iter().enumerate() {
            let truncated = truncate_chars(cell, widths[i]);
            let padded = pad(&truncated, widths[i]);
            let painted = match i {
                0 => {
                    if cell == "●" {
                        green(&padded, color)
                    } else if cell == "!" {
                        red(&padded, color)
                    } else {
                        padded
                    }
                }
                1 => bold(&padded, color),
                4 => {
                    if cell.starts_with("user") {
                        if cell.contains("sombreia") {
                            yellow(&padded, color)
                        } else {
                            magenta(&padded, color)
                        }
                    } else if cell.contains("ausente") {
                        red(&padded, color)
                    } else {
                        cyan(&padded, color)
                    }
                }
                _ => padded,
            };
            line.push_str(&painted);
            if i + 1 < row.len() {
                line.push_str("  ");
            }
        }
        println!("{}", line.trim_end());
    }

    println!();
    let active_display = active_id.as_deref().unwrap_or("(nenhum)");
    println!(
        "{} {}   {} {}",
        bold("Ativo:", color),
        green(active_display, color),
        bold("Total:", color),
        entries.len()
    );
    println!(
        "{}",
        dim(
            "Dica: 'abnt template tui' abre a interface interativa · 'abnt template search <termo>' busca full-text",
            color
        )
    );
}

fn pad(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len >= width {
        text.to_string()
    } else {
        format!("{text}{}", " ".repeat(width - len))
    }
}

pub fn print_search(registry: &Registry, query: &str, hits: &[SearchHit]) {
    let color = use_color();
    let active_id = registry.active_id();
    println!(
        "{} {} — {} resultado(s)",
        bold("Busca:", color),
        cyan(&format!("\"{query}\""), color),
        hits.len()
    );
    if hits.is_empty() {
        println!("{}", dim("  Nenhum template encontrado.", color));
        return;
    }
    for hit in hits {
        let Some(entry) = registry.get(&hit.id) else {
            continue;
        };
        let e = &entry.entry;
        let marker = if active_id
            .as_deref()
            .map(|a| a.eq_ignore_ascii_case(&e.id))
            .unwrap_or(false)
        {
            green("●", color)
        } else {
            " ".to_string()
        };
        let institution = if e.institution.is_empty() {
            String::new()
        } else {
            format!(" — {}", e.institution)
        };
        println!(
            "  {} {} {} {}{}",
            marker,
            bold(&e.id, color),
            dim(&format!("[{}]", source_label(entry)), color),
            e.name,
            institution
        );
        if let Some(snippet) = &hit.snippet {
            println!("      {}", dim(&format!("↳ {snippet}"), color));
        }
    }
}
