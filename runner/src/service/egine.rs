// egine.rs
// Responsabilidade: resolver o template ABNT (via registro/env/YAML) e
// orquestrar `quarto render`.

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::errors;
use crate::service::yaml;
use crate::templates::config::Context;
use crate::templates::registry::Registry;
use crate::utils;

/// De onde o template efetivo veio (para diagnóstico/reporte).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateSource {
    Env,
    Flag,
    Yaml,
    Active,
    Fallback,
}

impl TemplateSource {
    pub fn label(self) -> &'static str {
        match self {
            TemplateSource::Env => "ABNT_TEMPLATE",
            TemplateSource::Flag => "--template",
            TemplateSource::Yaml => "yaml",
            TemplateSource::Active => "ativo",
            TemplateSource::Fallback => "base",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedRenderTemplate {
    pub path: PathBuf,
    pub source: TemplateSource,
    /// `false` quando o template veio do YAML do `.qmd` (o Quarto já o usa;
    /// passar `--template` junto sobrescreveria o YAML).
    pub pass_cli_template: bool,
}

/// Resolve o template do render com prioridade:
///
///   ABNT_TEMPLATE > --template > YAML do .qmd > template ativo > base
///
/// O fallback legado (`<repo>/templetes/template.tex`) cobre o caso em que o
/// registro não pôde ser carregado.
pub fn resolve_render_template(
    qmd_filename: &str,
    flag_template: Option<&str>,
    registry: &Registry,
) -> Result<ResolvedRenderTemplate, String> {
    let env_template = env::var("ABNT_TEMPLATE").ok();
    resolve_render_template_with(
        qmd_filename,
        flag_template,
        registry,
        env_template.as_deref(),
    )
}

pub fn resolve_render_template_with(
    qmd_filename: &str,
    flag_template: Option<&str>,
    registry: &Registry,
    env_template: Option<&str>,
) -> Result<ResolvedRenderTemplate, String> {
    // 1. ABNT_TEMPLATE (compatibilidade máxima)
    if let Some(raw) = env_template {
        if !raw.trim().is_empty() {
            let path = PathBuf::from(raw);
            if path.is_file() {
                return Ok(ResolvedRenderTemplate {
                    path,
                    source: TemplateSource::Env,
                    pass_cli_template: true,
                });
            }
            return Err(format!(
                "ABNT_TEMPLATE points to '{}' but file does not exist",
                raw
            ));
        }
    }

    // 2. --template explícito (id/alias ou caminho direto de arquivo)
    if let Some(key) = flag_template {
        let path = if Path::new(key).is_file() {
            PathBuf::from(key)
        } else {
            match registry.get(key) {
                Some(entry) if !entry.missing && entry.path.is_file() => entry.path.clone(),
                Some(_) => {
                    return Err(format!("template '{}' file is missing on disk", key));
                }
                None => {
                    return Err(format!(
                        "template '{}' not found (use 'abnt template list' to see available templates)",
                        key
                    ));
                }
            }
        };
        if !path.is_file() {
            return Err(format!("template file not found: '{}'", path.display()));
        }
        return Ok(ResolvedRenderTemplate {
            path,
            source: TemplateSource::Flag,
            pass_cli_template: true,
        });
    }

    // 3. YAML do .qmd (`format.pdf.template`)
    if let Some(value) = yaml::read_yaml_template_file(Path::new(qmd_filename)) {
        let qmd_dir = Path::new(qmd_filename)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let raw = PathBuf::from(&value);
        let resolved = if raw.is_absolute() {
            raw
        } else {
            qmd_dir.join(raw)
        };
        if !resolved.is_file() {
            return Err(format!(
                "template defined in .qmd YAML '{}' not found: '{}'",
                value,
                resolved.display()
            ));
        }
        return Ok(ResolvedRenderTemplate {
            path: resolved,
            source: TemplateSource::Yaml,
            pass_cli_template: false,
        });
    }

    // 4. Template ativo no registro do usuário
    if let Some(active_key) = registry.active.clone() {
        if let Some(entry) = registry.get(&active_key) {
            if !entry.missing && entry.path.is_file() {
                return Ok(ResolvedRenderTemplate {
                    path: entry.path.clone(),
                    source: TemplateSource::Active,
                    pass_cli_template: true,
                });
            }
        }
    }

    // 5. Base (builtin `abnt` ou fallback legado)
    if let Some(entry) = registry.get("abnt") {
        if !entry.missing && entry.path.is_file() {
            return Ok(ResolvedRenderTemplate {
                path: entry.path.clone(),
                source: TemplateSource::Fallback,
                pass_cli_template: true,
            });
        }
    }
    if let Some(path) = legacy_base_template() {
        return Ok(ResolvedRenderTemplate {
            path,
            source: TemplateSource::Fallback,
            pass_cli_template: true,
        });
    }

    Err(errors::TEMPLATE_NOT_FOUND.to_string())
}

/// Fallback legado: `<repo>/templetes/template.tex` descoberto pela raiz do repo.
fn legacy_base_template() -> Option<PathBuf> {
    let repo = Context::discover().repo_dir?;
    let candidate = repo.join("templetes").join("template.tex");
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

/// Resolve o diretório onde procurar `.bib` (o do .qmd / projeto).
fn project_dir_for(qmd_filename: &str) -> PathBuf {
    Path::new(qmd_filename)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Retorna o valor da env var `TEXINPUTS` para as chamadas do Quarto.
///
/// Inclui o diretório do template (e a pasta `templetes/` do repo, como
/// fallback para `components/`) na busca do LaTeX, cobrindo
/// `\input{components/abnt-header}`.
///
/// Sintaxe kpathsea: separador ':' (Unix) ou ';' (Windows), '//' = busca
/// recursiva, elemento vazio no final = anexa aos paths default.
pub(crate) fn texinputs_for(template_path: &Path) -> String {
    #[cfg(windows)]
    const PATH_SEP: char = ';';
    #[cfg(not(windows))]
    const PATH_SEP: char = ':';

    let mut parts: Vec<String> = Vec::new();
    if let Some(dir) = template_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
    {
        parts.push(format!("{}//", dir.to_string_lossy().replace('\\', "/")));
    }
    if let Some(repo_templates) = Context::discover().repo_templates_dir() {
        if repo_templates.is_dir() {
            let repo_part = format!("{}//", repo_templates.to_string_lossy().replace('\\', "/"));
            if !parts.contains(&repo_part) {
                parts.push(repo_part);
            }
        }
    }

    if parts.is_empty() {
        PATH_SEP.to_string()
    } else {
        let mut out = String::new();
        for part in parts {
            out.push_str(&part);
            out.push(PATH_SEP);
        }
        out
    }
}

pub fn render_pdf(
    system_path: &str,
    qmd_filename: &str,
    template_path: &Path,
    pass_cli_template: bool,
) -> ExitCode {
    let texinputs = texinputs_for(template_path);

    // 1. Verificar se quarto está instalado
    let version_check = Command::new("quarto")
        .arg("--version")
        .env("PATH", system_path)
        .env("TEXINPUTS", &texinputs)
        .status();
    if version_check.is_err() {
        eprintln!("{}", errors::QUARTO_NOT_FOUND);
        return ExitCode::from(2);
    }

    // 2. Limpar cache
    let clear_status = Command::new("quarto")
        .args(["render", "--clear"])
        .env("PATH", system_path)
        .env("TEXINPUTS", &texinputs)
        .status();

    if let Ok(s) = clear_status {
        if !s.success() {
            eprintln!("{}", errors::QUARTO_RENDER_CLEAR_FAILED);
            return ExitCode::from(1);
        }
    }

    // 3. Construir args do render
    // Buscar .bib no diretório do .qmd (projeto), não no template
    let qmd_dir = project_dir_for(qmd_filename);
    let template_arg_owned = if pass_cli_template {
        Some(template_path.to_string_lossy().to_string())
    } else {
        None
    };
    let args =
        utils::environment::build_opts(qmd_filename, &qmd_dir, template_arg_owned.as_deref());

    // 4. Render
    let render_status = Command::new("quarto")
        .args(&args)
        .env("PATH", system_path)
        .env("TEXINPUTS", &texinputs)
        .status();

    match render_status {
        Ok(s) if s.success() => ExitCode::SUCCESS,
        Ok(_) => {
            eprintln!("{}", errors::QUARTO_RENDER_FAILED);
            ExitCode::from(1)
        }
        Err(_) => {
            eprintln!("{}", errors::QUARTO_NOT_FOUND);
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::config::Context;

    fn test_ctx(tag: &str) -> (Context, PathBuf) {
        let mut user_dir = std::env::temp_dir();
        user_dir.push(format!(
            "abnt_egine_test_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&user_dir);
        std::fs::create_dir_all(&user_dir).unwrap();
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let ctx = Context::with_dirs(Some(repo), user_dir.clone());
        (ctx, user_dir)
    }

    #[test]
    fn prioridade_flag_vence_yaml_e_env_vence_flag() {
        let (ctx, user_dir) = test_ctx("priority");
        let registry = Registry::load(&ctx).unwrap();

        let qmd = user_dir.join("doc.qmd");
        let yaml_path = ctx
            .repo_templates_dir()
            .unwrap()
            .join("template-canello-marques.tex");
        std::fs::write(
            &qmd,
            format!(
                "---\nformat:\n  pdf:\n    template: \"{}\"\n---\n",
                yaml_path.to_string_lossy().replace('\\', "/")
            ),
        )
        .unwrap();

        // YAML vence o ativo/base
        let resolved =
            resolve_render_template_with(qmd.to_str().unwrap(), None, &registry, None).unwrap();
        assert_eq!(resolved.source, TemplateSource::Yaml);
        assert!(!resolved.pass_cli_template);
        assert_eq!(resolved.path, yaml_path);

        // Flag vence YAML
        let resolved =
            resolve_render_template_with(qmd.to_str().unwrap(), Some("abnt"), &registry, None)
                .unwrap();
        assert_eq!(resolved.source, TemplateSource::Flag);
        assert!(resolved.pass_cli_template);
        assert!(resolved.path.ends_with("template.tex"));

        // Env vence flag
        let env_path = ctx
            .repo_templates_dir()
            .unwrap()
            .join("template-canello-marques.tex");
        let resolved = resolve_render_template_with(
            qmd.to_str().unwrap(),
            Some("abnt"),
            &registry,
            Some(env_path.to_str().unwrap()),
        )
        .unwrap();
        assert_eq!(resolved.source, TemplateSource::Env);
        assert_eq!(resolved.path, env_path);
    }

    #[test]
    fn yaml_ausente_cai_no_ativo_e_depois_base() {
        let (ctx, user_dir) = test_ctx("active");
        let mut registry = Registry::load(&ctx).unwrap();
        let qmd = user_dir.join("doc.qmd");
        std::fs::write(&qmd, "---\ntitle: x\n---\n").unwrap();

        // Sem ativo -> base (abnt)
        let resolved =
            resolve_render_template_with(qmd.to_str().unwrap(), None, &registry, None).unwrap();
        assert_eq!(resolved.source, TemplateSource::Fallback);
        assert!(resolved.pass_cli_template);

        // Ativo -> canello-marques
        registry.set_active("canello-marques").unwrap();
        let resolved =
            resolve_render_template_with(qmd.to_str().unwrap(), None, &registry, None).unwrap();
        assert_eq!(resolved.source, TemplateSource::Active);
        assert!(resolved.path.ends_with("template-canello-marques.tex"));
    }

    #[test]
    fn flag_inexistente_gera_erro() {
        let (ctx, user_dir) = test_ctx("missing");
        let registry = Registry::load(&ctx).unwrap();
        let qmd = user_dir.join("doc.qmd");
        std::fs::write(&qmd, "---\ntitle: x\n---\n").unwrap();
        let err = resolve_render_template_with(
            qmd.to_str().unwrap(),
            Some("nao-existe"),
            &registry,
            None,
        )
        .unwrap_err();
        assert!(err.contains("not found"));
    }
}
