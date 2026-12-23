// yaml.rs
// Responsabilidade: ler e injetar o caminho do template no front matter YAML
// de um `.qmd` (chave `format.pdf.template`), preservando o restante do arquivo.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::templates::config::absolute;
use crate::templates::text::yaml_quote;

static RE_FORMAT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*)format\s*:\s*(.*)$").expect("regex format"));
static RE_PDF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*)pdf\s*:\s*(.*)$").expect("regex pdf"));
static RE_TEMPLATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*)template\s*:\s*(.*)$").expect("regex template"));

struct DocLines {
    lines: Vec<String>,
    newline: &'static str,
    trailing_newline: bool,
}

fn split_lines(content: &str) -> DocLines {
    let newline = if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let trailing_newline = content.ends_with('\n');
    let mut lines: Vec<String> = content
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
        .collect();
    if trailing_newline {
        lines.pop();
    }
    DocLines {
        lines,
        newline,
        trailing_newline,
    }
}

fn join_lines(doc: &DocLines) -> String {
    let mut out = doc.lines.join(doc.newline);
    if doc.trailing_newline {
        out.push_str(doc.newline);
    }
    out
}

fn indent_of(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ' || *c == '\t').count()
}

fn is_blank_or_comment(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}

/// Retorna `(linha_abertura, linha_fechamento)` do front matter, se existir.
fn front_matter_range(lines: &[String]) -> Option<(usize, usize)> {
    let first = lines.first()?;
    let first_clean = first.strip_prefix('\u{feff}').unwrap_or(first).trim();
    if first_clean != "---" {
        return None;
    }
    for (i, line) in lines.iter().enumerate().skip(1) {
        let trimmed = line.trim();
        if trimmed == "---" || trimmed == "..." {
            return Some((0, i));
        }
    }
    None
}

/// Fim do bloco indentado que começa em `start`: primeira linha não vazia/não
/// comentário com indentação <= `block_indent`, limitado a `limit`.
fn block_end(lines: &[String], start: usize, block_indent: usize, limit: usize) -> usize {
    for (i, line) in lines.iter().enumerate().take(limit).skip(start + 1) {
        if is_blank_or_comment(line) {
            continue;
        }
        if indent_of(line) <= block_indent {
            return i;
        }
    }
    limit
}

fn first_child_indent(
    lines: &[String],
    start: usize,
    end: usize,
    parent_indent: usize,
) -> Option<usize> {
    for line in lines.iter().take(end).skip(start) {
        if is_blank_or_comment(line) {
            continue;
        }
        let ind = indent_of(line);
        if ind > parent_indent {
            return Some(ind);
        }
        break;
    }
    None
}

fn unquote_scalar(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        return inner.replace("\\\"", "\"").replace("\\\\", "\\");
    }
    if trimmed.len() >= 2 && trimmed.starts_with('\'') && trimmed.ends_with('\'') {
        let inner = &trimmed[1..trimmed.len() - 1];
        return inner.replace("''", "'");
    }
    // Remove comentário inline apenas fora de aspas.
    match trimmed.find(" #") {
        Some(idx) => trimmed[..idx].trim().to_string(),
        None => trimmed.to_string(),
    }
}

/// Extrai `format.pdf.template` do front matter de um `.qmd`.
pub fn extract_yaml_template(content: &str) -> Option<String> {
    let doc = split_lines(content);
    let lines = &doc.lines;
    let (_, close) = front_matter_range(lines)?;

    let format_idx = (1..close).find(|&i| {
        !is_blank_or_comment(&lines[i])
            && indent_of(&lines[i]) == 0
            && RE_FORMAT.is_match(&lines[i])
    })?;

    let format_caps = RE_FORMAT.captures(&lines[format_idx])?;
    let format_value = format_caps[2].trim();
    if !format_value.is_empty() && !format_value.starts_with('#') {
        return None; // format: <scalar>
    }

    let format_indent = indent_of(&lines[format_idx]);
    let format_end = block_end(lines, format_idx, format_indent, close);
    let format_child_indent = first_child_indent(lines, format_idx + 1, format_end, format_indent)?;

    let pdf_idx = (format_idx + 1..format_end).find(|&i| {
        !is_blank_or_comment(&lines[i])
            && indent_of(&lines[i]) == format_child_indent
            && RE_PDF.is_match(&lines[i])
    })?;

    let pdf_caps = RE_PDF.captures(&lines[pdf_idx])?;
    let pdf_value = pdf_caps[2].trim();
    if !pdf_value.is_empty() && !pdf_value.starts_with('#') {
        return None; // pdf: <scalar>
    }

    let pdf_indent = indent_of(&lines[pdf_idx]);
    let pdf_end = block_end(lines, pdf_idx, pdf_indent, format_end);
    let pdf_child_indent = first_child_indent(lines, pdf_idx + 1, pdf_end, pdf_indent)?;

    for line in lines.iter().take(pdf_end).skip(pdf_idx + 1) {
        if is_blank_or_comment(line) || indent_of(line) != pdf_child_indent {
            continue;
        }
        if let Some(caps) = RE_TEMPLATE.captures(line) {
            let value = unquote_scalar(&caps[2]);
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

/// Injeta `template_path` em `format.pdf.template`, criando a estrutura YAML
/// necessária quando ausente. `template_path` deve ser absoluto (barras `/`).
pub fn inject_template_path(content: &str, template_path: &str) -> String {
    let normalized = template_path.replace('\\', "/");
    let quoted = yaml_quote(&normalized);
    let mut doc = split_lines(content);

    let Some((_, close)) = front_matter_range(&doc.lines) else {
        // Sem front matter: cria um novo no topo.
        let new_front = [
            "---".to_string(),
            "format:".to_string(),
            "  pdf:".to_string(),
            format!("    template: {quoted}"),
            "---".to_string(),
        ];
        let mut out = new_front.join(doc.newline);
        out.push_str(doc.newline);
        if !content.is_empty() {
            out.push_str(doc.newline);
            out.push_str(content);
        }
        return out;
    };

    let lines = &mut doc.lines;

    let format_idx = (1..close).find(|&i| {
        !is_blank_or_comment(&lines[i])
            && indent_of(&lines[i]) == 0
            && RE_FORMAT.is_match(&lines[i])
    });

    let Some(format_idx) = format_idx else {
        // Sem chave format: adiciona no fim do front matter.
        let insert = [
            "format:".to_string(),
            "  pdf:".to_string(),
            format!("    template: {quoted}"),
        ];
        lines.splice(close..close, insert);
        return join_lines(&doc);
    };

    let format_caps = RE_FORMAT
        .captures(&lines[format_idx])
        .expect("format match");
    let format_indent = indent_of(&lines[format_idx]);
    let format_indent_str = format_caps[1].to_string();
    let format_value = format_caps[2].trim().to_string();

    if !format_value.is_empty() && !format_value.starts_with('#') {
        // `format: <scalar>` -> converte em mapa.
        let scalar = format_value
            .split(" #")
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        lines[format_idx] = format!("{format_indent_str}format:");
        let mut insert = Vec::new();
        if !scalar.is_empty() && scalar != "pdf" {
            insert.push(format!("{format_indent_str}  {scalar}: default"));
        }
        insert.push(format!("{format_indent_str}  pdf:"));
        insert.push(format!("{format_indent_str}    template: {quoted}"));
        lines.splice(format_idx + 1..format_idx + 1, insert);
        return join_lines(&doc);
    }

    let format_end = block_end(lines, format_idx, format_indent, close);
    let format_child_indent = first_child_indent(lines, format_idx + 1, format_end, format_indent);

    let pdf_idx = format_child_indent.and_then(|child_indent| {
        (format_idx + 1..format_end).find(|&i| {
            !is_blank_or_comment(&lines[i])
                && indent_of(&lines[i]) == child_indent
                && RE_PDF.is_match(&lines[i])
        })
    });

    let Some(pdf_idx) = pdf_idx else {
        // Sem `pdf:` sob format: adiciona no fim do bloco format.
        let child_indent = format_child_indent.unwrap_or(format_indent + 2);
        let insert = [
            format!("{}pdf:", " ".repeat(child_indent)),
            format!("{}template: {quoted}", " ".repeat(child_indent + 2)),
        ];
        lines.splice(format_end..format_end, insert);
        return join_lines(&doc);
    };

    let pdf_caps = RE_PDF.captures(&lines[pdf_idx]).expect("pdf match");
    let pdf_indent = indent_of(&lines[pdf_idx]);
    let pdf_indent_str = pdf_caps[1].to_string();
    let pdf_value = pdf_caps[2].trim().to_string();

    if !pdf_value.is_empty() && !pdf_value.starts_with('#') {
        // `pdf: <scalar>` -> converte em mapa com template.
        lines[pdf_idx] = format!("{pdf_indent_str}pdf:");
        lines.insert(
            pdf_idx + 1,
            format!("{}template: {quoted}", " ".repeat(pdf_indent + 2)),
        );
        return join_lines(&doc);
    }

    let pdf_end = block_end(lines, pdf_idx, pdf_indent, format_end);
    let pdf_child_indent = first_child_indent(lines, pdf_idx + 1, pdf_end, pdf_indent);
    let template_idx = pdf_child_indent.and_then(|child_indent| {
        (pdf_idx + 1..pdf_end).find(|&i| {
            !is_blank_or_comment(&lines[i])
                && indent_of(&lines[i]) == child_indent
                && RE_TEMPLATE.is_match(&lines[i])
        })
    });

    match template_idx {
        Some(template_idx) => {
            let caps = RE_TEMPLATE
                .captures(&lines[template_idx])
                .expect("template match");
            let indent_str = caps[1].to_string();
            lines[template_idx] = format!("{indent_str}template: {quoted}");
        }
        None => {
            let child_indent = pdf_child_indent.unwrap_or(pdf_indent + 2);
            lines.insert(
                pdf_end,
                format!("{}template: {quoted}", " ".repeat(child_indent)),
            );
        }
    }

    join_lines(&doc)
}

/// Lê o valor de `format.pdf.template` de um arquivo `.qmd`.
pub fn read_yaml_template_file(qmd_path: &Path) -> Option<String> {
    let content = fs::read_to_string(qmd_path).ok()?;
    extract_yaml_template(&content)
}

/// Injeta o caminho absoluto do template no `.qmd`, preservando quebras de
/// linha e o restante do conteúdo. Retorna o caminho absoluto gravado (barras `/`).
pub fn inject_template_into_file(qmd_path: &Path, template_path: &Path) -> Result<String, String> {
    if !qmd_path.is_file() {
        return Err(format!(
            "arquivo .qmd não encontrado: '{}'",
            qmd_path.display()
        ));
    }
    let is_qmd = qmd_path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("qmd"))
        .unwrap_or(false);
    if !is_qmd {
        return Err(format!(
            "o arquivo '{}' não tem extensão .qmd",
            qmd_path.display()
        ));
    }

    let template_abs = absolute(PathBuf::from(template_path));
    if !template_abs.is_file() {
        return Err(format!(
            "arquivo de template não encontrado: '{}'",
            template_abs.display()
        ));
    }

    let content = fs::read_to_string(qmd_path)
        .map_err(|e| format!("falha ao ler '{}': {e}", qmd_path.display()))?;
    let path_str = template_abs.to_string_lossy().replace('\\', "/");
    let new_content = inject_template_path(&content, &path_str);
    if new_content != content {
        fs::write(qmd_path, new_content.as_bytes())
            .map_err(|e| format!("falha ao escrever '{}': {e}", qmd_path.display()))?;
    }
    Ok(path_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrai_template_de_yaml_com_pdf() {
        let content =
            "---\ntitle: Teste\nformat:\n  pdf:\n    template: \"/tmp/base.tex\"\n---\n\n# Texto\n";
        assert_eq!(
            extract_yaml_template(content).as_deref(),
            Some("/tmp/base.tex")
        );
    }

    #[test]
    fn extrai_template_sem_aspas() {
        let content = "---\nformat:\n  pdf:\n    template: ../templates/x.tex\n---\n";
        assert_eq!(
            extract_yaml_template(content).as_deref(),
            Some("../templates/x.tex")
        );
    }

    #[test]
    fn sem_template_retorna_none() {
        let content = "---\ntitle: Teste\nformat:\n  pdf:\n    toc: true\n---\n";
        assert!(extract_yaml_template(content).is_none());
        assert!(extract_yaml_template("---\ntitle: Teste\n---\n").is_none());
        assert!(extract_yaml_template("# sem front matter\n").is_none());
    }

    #[test]
    fn injeta_substituindo_template_existente() {
        let content = "---\ntitle: Teste\nformat:\n  pdf:\n    template: old.tex\n    toc: true\n---\n\nCorpo\n";
        let out = inject_template_path(content, "C:/tmp/novo.tex");
        assert!(out.contains("    template: \"C:/tmp/novo.tex\""));
        assert!(out.contains("    toc: true"));
        assert!(out.contains("title: Teste"));
        assert!(!out.contains("old.tex"));
        assert_eq!(
            extract_yaml_template(&out).as_deref(),
            Some("C:/tmp/novo.tex")
        );
    }

    #[test]
    fn injeta_quando_nao_existe_template() {
        let content = "---\ntitle: Teste\nformat:\n  pdf:\n    toc: true\n---\n";
        let out = inject_template_path(content, "/x/t.tex");
        assert!(out.contains("    template: \"/x/t.tex\""));
        assert!(out.contains("    toc: true"));
        assert_eq!(extract_yaml_template(&out).as_deref(), Some("/x/t.tex"));
    }

    #[test]
    fn injeta_quando_nao_existe_pdf() {
        let content = "---\ntitle: Teste\nformat:\n  html:\n    toc: true\n---\n";
        let out = inject_template_path(content, "/x/t.tex");
        assert!(out.contains("  pdf:"));
        assert!(out.contains("    template: \"/x/t.tex\""));
        assert_eq!(extract_yaml_template(&out).as_deref(), Some("/x/t.tex"));
    }

    #[test]
    fn injeta_quando_nao_existe_format() {
        let content = "---\ntitle: Teste\n---\n\nCorpo\n";
        let out = inject_template_path(content, "/x/t.tex");
        assert!(out.contains("format:"));
        assert!(out.contains("  pdf:"));
        assert_eq!(extract_yaml_template(&out).as_deref(), Some("/x/t.tex"));
        assert!(out.contains("title: Teste"));
    }

    #[test]
    fn injeta_quando_nao_existe_front_matter() {
        let out = inject_template_path("# Só corpo\n", "/x/t.tex");
        assert!(out.starts_with("---\n"));
        assert!(out.contains("format:\n  pdf:\n    template: \"/x/t.tex\"\n---\n"));
        assert!(out.contains("# Só corpo"));
        assert_eq!(extract_yaml_template(&out).as_deref(), Some("/x/t.tex"));
    }

    #[test]
    fn injeta_em_format_scalar() {
        let content = "---\ntitle: Teste\nformat: pdf\n---\n";
        let out = inject_template_path(content, "/x/t.tex");
        assert!(out.contains("format:"));
        assert!(out.contains("  pdf:"));
        assert_eq!(extract_yaml_template(&out).as_deref(), Some("/x/t.tex"));
    }

    #[test]
    fn preserva_crlf() {
        let content = "---\r\ntitle: Teste\r\n---\r\n\r\nCorpo\r\n";
        let out = inject_template_path(content, "/x/t.tex");
        assert!(out.contains("\r\n"));
        assert!(!out.replace("\r\n", "").contains('\n'));
    }
}
