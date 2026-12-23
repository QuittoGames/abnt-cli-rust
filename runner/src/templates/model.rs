// model.rs
// Responsabilidade: tipos serializáveis do índice JSON e do registro em memória.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

/// Entrada persistida no índice JSON (`index.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TemplateEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub institution: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Caminho do `.tex`, relativo ao diretório que contém o `index.json`.
    pub file: String,
    /// sha256 do conteúdo indexado (atualizado automaticamente).
    #[serde(default)]
    pub sha256: String,
    /// Texto completo do template indexado (usado para busca full-text).
    #[serde(default)]
    pub content: String,
}

impl TemplateEntry {
    pub fn new(id: impl Into<String>, name: impl Into<String>, file: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            institution: String::new(),
            description: String::new(),
            tags: Vec::new(),
            aliases: Vec::new(),
            file: file.into(),
            sha256: String::new(),
            content: String::new(),
        }
    }
}

/// Arquivo `index.json` (repo ou usuário).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexFile {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    /// Template ativo (id/alias) definido pelo usuário.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
    #[serde(default)]
    pub templates: Vec<TemplateEntry>,
}

impl Default for IndexFile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            active: None,
            templates: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Builtin,
    User,
}

/// Entrada resolvida em memória (índice + arquivo no disco).
#[derive(Debug, Clone)]
pub struct ResolvedEntry {
    pub entry: TemplateEntry,
    pub source: Source,
    pub path: PathBuf,
    /// `true` quando um template do usuário sombreia um builtin de mesmo id.
    pub shadows: bool,
    /// `true` quando o arquivo referenciado não existe mais no disco.
    pub missing: bool,
}
