// preview.rs
// Responsabilidade: renderizar uma prévia real (PDF) de um template usando
// Quarto + um documento de exemplo mínimo, e abrir o PDF no visualizador padrão.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::service::egine::texinputs_for;
use crate::templates::config::absolute;

const SAMPLE_QMD: &str = r#"---
title: "Prévia do Template"
subtitle: "ABNT Engine"
author: "ABNT Engine"
date: "2026"
cidade: "São Paulo"
format:
  pdf:
    pdf-engine: lualatex
---

# Introdução

Este documento é uma prévia gerada automaticamente pelo ABNT Engine para
visualizar o comportamento do template selecionado.

## Desenvolvimento

O template define a capa, a folha de rosto, o sumário e o estilo tipográfico
do trabalho acadêmico.

> Citação de exemplo para observar o recuo e a fonte das citações.

A equação de exemplo:

$$ a^2 + b^2 = c^2 $$

- Primeiro item da lista;
- Segundo item da lista.

# Considerações finais

Fim da prévia.
"#;

/// Renderiza um PDF de prévia do template em um diretório temporário.
///
/// - `sample_qmd`: opcional; quando `None`, usa o documento de exemplo interno.
/// - `open`: abre o PDF gerado no visualizador padrão do sistema.
///
/// Retorna o caminho do PDF gerado.
pub fn render_sample(
    system_path: &str,
    template_path: &Path,
    sample_qmd: Option<&Path>,
    open: bool,
) -> Result<PathBuf, String> {
    let template_abs = absolute(PathBuf::from(template_path));
    if !template_abs.is_file() {
        return Err(format!(
            "arquivo de template não encontrado: '{}'",
            template_abs.display()
        ));
    }

    let label = template_abs
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "template".to_string());
    let stem = template_abs
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "template".to_string());
    let safe_label: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe_stem: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();

    let work_dir = std::env::temp_dir()
        .join("abnt_preview")
        .join(format!("{safe_label}_{safe_stem}"));
    if work_dir.exists() {
        let _ = fs::remove_dir_all(&work_dir);
    }
    fs::create_dir_all(&work_dir)
        .map_err(|e| format!("falha ao criar '{}': {e}", work_dir.display()))?;

    let qmd_path = work_dir.join("preview.qmd");
    let content = match sample_qmd {
        Some(sample) => {
            if !sample.is_file() {
                return Err(format!(
                    "arquivo de exemplo não encontrado: '{}'",
                    sample.display()
                ));
            }
            fs::read_to_string(sample)
                .map_err(|e| format!("falha ao ler exemplo '{}': {e}", sample.display()))?
        }
        None => SAMPLE_QMD.to_string(),
    };
    fs::write(&qmd_path, content.as_bytes())
        .map_err(|e| format!("falha ao escrever '{}': {e}", qmd_path.display()))?;

    let texinputs = texinputs_for(&template_abs);
    let template_arg = template_abs.to_string_lossy().replace('\\', "/");
    let args = [
        "render".to_string(),
        "preview.qmd".to_string(),
        "--template".to_string(),
        template_arg,
    ];

    let output = Command::new("quarto")
        .args(&args)
        .current_dir(&work_dir)
        .env("PATH", system_path)
        .env("TEXINPUTS", &texinputs)
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let pdf = work_dir.join("preview.pdf");
            if !pdf.is_file() {
                return Err(format!(
                    "quarto render terminou com sucesso mas '{}' não foi gerado",
                    pdf.display()
                ));
            }
            if open {
                let _ = open_file(&pdf);
            }
            Ok(pdf)
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let stdout = String::from_utf8_lossy(&out.stdout);
            let tail = tail_lines(&format!("{stderr}\n{stdout}"), 12);
            Err(format!(
                "quarto render falhou (exit {}):\n{}",
                out.status, tail
            ))
        }
        Err(e) => Err(format!("falha ao executar quarto: {e}")),
    }
}

fn tail_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(count);
    lines[start..].join("\n")
}

fn open_file(path: &Path) -> std::io::Result<()> {
    let path_str = path.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &path_str])
            .spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(&path_str).spawn()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(&path_str).spawn()?;
    }
    Ok(())
}
