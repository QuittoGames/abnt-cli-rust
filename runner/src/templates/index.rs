// index.rs
// Responsabilidade: carregar/salvar os índices JSON, calcular sha256 e
// atualizar (reindexar) o conteúdo indexado quando o arquivo muda.

use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use super::model::{IndexFile, TemplateEntry};

/// sha256 em hexadecimal minúsculo do conteúdo UTF-8.
pub fn sha256_hex(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Lê um índice. Arquivo inexistente ou vazio vira `IndexFile::default()`.
pub fn load_index(path: &Path) -> Result<IndexFile, String> {
    if !path.exists() {
        return Ok(IndexFile::default());
    }
    let text = fs::read_to_string(path)
        .map_err(|e| format!("falha ao ler índice '{}': {e}", path.display()))?;
    if text.trim().is_empty() {
        return Ok(IndexFile::default());
    }
    serde_json::from_str(&text)
        .map_err(|e| format!("índice JSON inválido '{}': {e}", path.display()))
}

/// Salva o índice com JSON pretty + newline final (escrita via arquivo temporário).
pub fn save_index(path: &Path, index: &IndexFile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("falha ao criar '{}': {e}", parent.display()))?;
    }
    let mut json = serde_json::to_string_pretty(index)
        .map_err(|e| format!("falha ao serializar índice '{}': {e}", path.display()))?;
    json.push('\n');

    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json.as_bytes())
        .map_err(|e| format!("falha ao escrever '{}': {e}", tmp.display()))?;
    if path.exists() {
        // No Windows rename não sobrescreve de forma confiável; remove antes.
        let _ = fs::remove_file(path);
    }
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Fallback: escrita direta.
            let _ = fs::remove_file(&tmp);
            fs::write(path, json.as_bytes())
                .map_err(|e| format!("falha ao escrever '{}': {e}", path.display()))
        }
    }
}

/// Reindexa todas as entradas: relê o `.tex`, compara sha256 e atualiza
/// `sha256` + `content` quando divergirem.
///
/// Retorna `(mudou, warnings)`.
pub fn refresh_entries(index: &mut IndexFile, index_dir: &Path) -> (bool, Vec<String>) {
    let mut changed = false;
    let mut warnings = Vec::new();
    for entry in &mut index.templates {
        let path = index_dir.join(&entry.file);
        match fs::read_to_string(&path) {
            Ok(content) => {
                let hash = sha256_hex(&content);
                if entry.sha256 != hash || entry.content != content {
                    entry.sha256 = hash;
                    entry.content = content;
                    changed = true;
                }
            }
            Err(e) => {
                warnings.push(format!(
                    "template '{}': arquivo '{}' não pôde ser lido ({e})",
                    entry.id,
                    path.display()
                ));
            }
        }
    }
    (changed, warnings)
}

/// Índice padrão do repositório (builtins), usado quando `templetes/index.json`
/// ainda não existe.
pub fn seed_repo_index(templates_dir: &Path) -> IndexFile {
    let mut index = IndexFile::default();

    if templates_dir.join("template.tex").is_file() {
        let mut entry = TemplateEntry::new("abnt", "ABNT NBR 14724:2011 (base)", "template.tex");
        entry.institution = "ABNT".to_string();
        entry.description =
            "Template base do ABNT Engine (NBR 14724:2011), sem identidade institucional fixa."
                .to_string();
        entry.tags = vec!["abnt".into(), "nbr-14724".into(), "base".into()];
        entry.aliases = vec!["base".into(), "default".into(), "padrao".into()];
        index.templates.push(entry);
    }

    if templates_dir.join("template-canello-marques.tex").is_file() {
        let mut entry = TemplateEntry::new(
            "canello-marques",
            "Colégio Canello Marques (escolar)",
            "template-canello-marques.tex",
        );
        entry.institution = "Colégio Canello Marques".to_string();
        entry.description =
            "Variante escolar do template base: capa do colégio e parskip de 6pt.".to_string();
        entry.tags = vec!["escolar".into(), "colegio".into(), "canello-marques".into()];
        entry.aliases = vec!["canello".into(), "colegio-canello-marques".into()];
        index.templates.push(entry);
    }

    index
}
