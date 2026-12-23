// traits.rs
// Responsabilidade: extrair "traços" legíveis de um template .tex para exibir
// no preview (documentclass, pacotes, fonte, parskip, capa, includes, etc.).

use std::sync::LazyLock;

use regex::Regex;

static RE_DOCCLASS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\documentclass(?:\[([^\]]*)\])?\{([^}]+)\}").expect("regex documentclass")
});
static RE_USEPACKAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\usepackage(?:\[([^\]]*)\])?\{([^}]+)\}").expect("regex usepackage")
});
static RE_MAINFONT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\setmainfont(?:\[[^\]]*\])?\{([^}]+)\}").expect("regex setmainfont")
});
static RE_PARSKIP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\setlength\{\\parskip\}\{([^}]+)\}").expect("regex parskip"));
static RE_PARINDENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\setlength\{\\parindent\}\{([^}]+)\}").expect("regex parindent")
});
static RE_INPUT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\input\{([^}]+)\}").expect("regex input"));

#[derive(Debug, Clone, Default)]
pub struct TemplateTraits {
    pub document_class: Option<String>,
    pub class_options: Vec<String>,
    pub font_size: Option<String>,
    pub packages: Vec<String>,
    pub main_font: Option<String>,
    pub parskip: Option<String>,
    pub parindent: Option<String>,
    pub has_capa: bool,
    pub has_folha_rosto: bool,
    pub has_sumario: bool,
    pub includes: Vec<String>,
    pub uses_biblatex: bool,
    pub biblatex_style_abnt: bool,
    pub uses_biblatex_abnt: bool,
    pub lines: usize,
    pub bytes: usize,
}

pub fn extract_traits(content: &str) -> TemplateTraits {
    let mut traits = TemplateTraits {
        lines: content.lines().count(),
        bytes: content.len(),
        ..TemplateTraits::default()
    };

    if let Some(caps) = RE_DOCCLASS.captures(content) {
        if let Some(options) = caps.get(1) {
            traits.class_options = options
                .as_str()
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            traits.font_size = traits
                .class_options
                .iter()
                .find(|opt| {
                    opt.ends_with("pt") && opt[..opt.len() - 2].chars().all(|c| c.is_ascii_digit())
                })
                .cloned();
        }
        traits.document_class = Some(caps[2].trim().to_string());
    }

    let mut seen_packages = Vec::new();
    for caps in RE_USEPACKAGE.captures_iter(content) {
        let options = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let names = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        if names.split(',').any(|n| n.trim() == "biblatex") {
            traits.uses_biblatex = true;
            if options.split(',').any(|o| o.trim() == "style=abnt") {
                traits.biblatex_style_abnt = true;
            }
        }
        for name in names.split(',') {
            let name = name.trim();
            if !name.is_empty() && !seen_packages.iter().any(|p| p == name) {
                seen_packages.push(name.to_string());
            }
        }
    }
    traits.packages = seen_packages;
    traits.uses_biblatex_abnt = traits.uses_biblatex
        && traits.biblatex_style_abnt
        && content.contains("\\printbibliography");

    if let Some(caps) = RE_MAINFONT.captures(content) {
        traits.main_font = Some(caps[1].trim().to_string());
    }

    // parskip: ignora linhas de tightlist (que terminam com `%`).
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.ends_with('%') {
            continue;
        }
        if traits.parskip.is_none() {
            if let Some(caps) = RE_PARSKIP.captures(line) {
                traits.parskip = Some(caps[1].trim().to_string());
            }
        }
    }
    if let Some(caps) = RE_PARINDENT.captures(content) {
        traits.parindent = Some(caps[1].trim().to_string());
    }

    traits.has_capa = content.contains("\\begin{capa}");
    traits.has_folha_rosto = content.contains("\\begin{folhaderosto}");
    traits.has_sumario = content.contains("\\tableofcontents");

    let mut includes = Vec::new();
    for caps in RE_INPUT.captures_iter(content) {
        let name = caps[1].trim().to_string();
        if !includes.iter().any(|i| i == &name) {
            includes.push(name);
        }
    }
    traits.includes = includes;

    traits
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn templates_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("templetes")
    }

    #[test]
    fn extrai_tracos_do_template_base() {
        let content = std::fs::read_to_string(templates_dir().join("template.tex")).unwrap();
        let traits = extract_traits(&content);
        assert_eq!(traits.document_class.as_deref(), Some("abntex2"));
        assert_eq!(traits.font_size.as_deref(), Some("12pt"));
        assert_eq!(traits.main_font.as_deref(), Some("Times New Roman"));
        assert_eq!(traits.parskip.as_deref(), Some("0pt"));
        assert_eq!(traits.parindent.as_deref(), Some("1.25cm"));
        assert!(traits.has_capa);
        assert!(traits.has_folha_rosto);
        assert!(traits.has_sumario);
        assert!(traits.uses_biblatex);
        assert!(traits.biblatex_style_abnt);
        assert!(
            traits
                .includes
                .iter()
                .any(|i| i == "components/abnt-header")
        );
        assert!(traits.packages.iter().any(|p| p == "biblatex"));
        assert!(traits.packages.iter().any(|p| p == "fancyhdr"));
    }

    #[test]
    fn variante_canello_tem_parskip_6pt() {
        let content =
            std::fs::read_to_string(templates_dir().join("template-canello-marques.tex")).unwrap();
        let traits = extract_traits(&content);
        assert_eq!(traits.parskip.as_deref(), Some("6pt"));
        assert_eq!(traits.document_class.as_deref(), Some("abntex2"));
    }
}
