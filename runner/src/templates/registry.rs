// registry.rs
// Responsabilidade: registro híbrido em memória (HashMap id/alias -> entrada),
// índice invertido para busca full-text e template ativo.
//
// O HashMap garante resolução O(1) na troca; o índice invertido é apenas um
// auxiliar para a busca textual (não substitui o HashMap).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use super::config::Context;
use super::index::{load_index, refresh_entries, save_index, seed_repo_index};
use super::model::{IndexFile, ResolvedEntry, Source};
use super::search::{SearchHit, search_registry};
use super::text::{normalize_key, slugify, tokens};

pub struct Registry {
    /// id normalizado -> entrada resolvida.
    pub entries: HashMap<String, ResolvedEntry>,
    /// alias normalizado -> id normalizado.
    pub aliases: HashMap<String, String>,
    /// token -> ids que o contêm (índice invertido).
    pub inverted: HashMap<String, Vec<String>>,
    /// Ordem de inserção (builtins primeiro, depois usuário).
    pub order: Vec<String>,
    /// Template ativo bruto (id/alias) vindo do índice do usuário.
    pub active: Option<String>,
    pub repo_index: Option<IndexFile>,
    pub user_index: IndexFile,
    pub user_index_path: PathBuf,
    pub repo_dir: Option<PathBuf>,
    pub user_dir: PathBuf,
    pub warnings: Vec<String>,
}

impl Registry {
    /// Carrega os índices (repo + usuário), reindexa o que mudou no disco e
    /// monta o HashMap em memória.
    pub fn load(ctx: &Context) -> Result<Self, String> {
        let mut warnings = Vec::new();

        // --- índice do repositório (builtins) ---
        let repo_dir = ctx.repo_dir.clone();
        let repo_templates_dir = ctx.repo_templates_dir();
        let repo_index_path = ctx.repo_index_path();
        let mut repo_index: Option<IndexFile> = None;

        if let (Some(dir), Some(path)) = (&repo_templates_dir, &repo_index_path) {
            let existed = path.exists();
            let mut idx = if existed {
                load_index(path)?
            } else {
                seed_repo_index(dir)
            };
            let (changed, w) = refresh_entries(&mut idx, dir);
            warnings.extend(w);
            if changed || !existed {
                if let Err(e) = save_index(path, &idx) {
                    warnings.push(format!(
                        "não foi possível atualizar o índice do repo '{}': {e}",
                        path.display()
                    ));
                }
            }
            repo_index = Some(idx);
        }

        // --- índice do usuário ---
        let user_dir = ctx.user_dir.clone();
        let user_index_path = ctx.user_index_path();
        let mut user_index = load_index(&user_index_path)?;
        let (changed, w) = refresh_entries(&mut user_index, &user_dir);
        warnings.extend(w);
        if changed {
            if let Err(e) = save_index(&user_index_path, &user_index) {
                warnings.push(format!(
                    "não foi possível atualizar o índice do usuário '{}': {e}",
                    user_index_path.display()
                ));
            }
        }

        let active = user_index.active.clone();
        let mut registry = Self {
            entries: HashMap::new(),
            aliases: HashMap::new(),
            inverted: HashMap::new(),
            order: Vec::new(),
            active,
            repo_index,
            user_index,
            user_index_path,
            repo_dir,
            user_dir,
            warnings,
        };
        registry.rebuild_maps();
        Ok(registry)
    }

    /// Registro mínimo sem tocar nos índices, usado quando o JSON está
    /// corrompido e o render ainda deve funcionar com o template base.
    pub fn fallback(ctx: &Context) -> Self {
        let repo_index = ctx
            .repo_templates_dir()
            .map(|dir| seed_repo_index(&dir))
            .filter(|idx| !idx.templates.is_empty());
        let mut registry = Self {
            entries: HashMap::new(),
            aliases: HashMap::new(),
            inverted: HashMap::new(),
            order: Vec::new(),
            active: None,
            repo_index,
            user_index: IndexFile::default(),
            user_index_path: ctx.user_index_path(),
            repo_dir: ctx.repo_dir.clone(),
            user_dir: ctx.user_dir.clone(),
            warnings: Vec::new(),
        };
        registry.rebuild_maps();
        registry
    }

    fn repo_templates_dir(&self) -> Option<PathBuf> {
        self.repo_dir.as_ref().map(|r| r.join("templetes"))
    }

    fn rebuild_maps(&mut self) {
        self.entries.clear();
        self.aliases.clear();
        self.inverted.clear();
        self.order.clear();

        let repo_dir = self.repo_templates_dir();
        let mut resolved: Vec<ResolvedEntry> = Vec::new();
        let mut builtin_ids: HashSet<String> = HashSet::new();

        if let (Some(idx), Some(dir)) = (&self.repo_index, &repo_dir) {
            for entry in &idx.templates {
                let path = dir.join(&entry.file);
                builtin_ids.insert(normalize_key(&entry.id));
                resolved.push(ResolvedEntry {
                    missing: !path.is_file(),
                    entry: entry.clone(),
                    source: Source::Builtin,
                    path,
                    shadows: false,
                });
            }
        }

        for entry in &self.user_index.templates {
            let id = normalize_key(&entry.id);
            let path = self.user_dir.join(&entry.file);
            let shadows = builtin_ids.contains(&id);
            resolved.push(ResolvedEntry {
                missing: !path.is_file(),
                entry: entry.clone(),
                source: Source::User,
                path,
                shadows,
            });
        }

        for item in resolved {
            let id = normalize_key(&item.entry.id);
            self.insert_resolved(id, item);
        }

        if let Some(active) = self.active.clone() {
            if self.get(&active).is_none() {
                self.warnings.push(format!(
                    "template ativo '{active}' não existe mais no registro; usando fallback"
                ));
                self.active = None;
            }
        }
    }

    fn insert_resolved(&mut self, id: String, resolved: ResolvedEntry) {
        let existed = self.entries.contains_key(&id);

        // aliases implícitos (nome/slug) e explícitos
        let implicit = [
            normalize_key(&resolved.entry.name),
            slugify(&resolved.entry.name),
        ];
        for alias in implicit {
            if !alias.is_empty() && alias != id {
                self.aliases.insert(alias, id.clone());
            }
        }
        for alias in &resolved.entry.aliases {
            let key = normalize_key(alias);
            if !key.is_empty() {
                self.aliases.insert(key, id.clone());
            }
        }

        // índice invertido: metadados + conteúdo
        let mut seen: HashSet<String> = HashSet::new();
        let push_tokens = |text: &str,
                           seen: &mut HashSet<String>,
                           inverted: &mut HashMap<String, Vec<String>>| {
            for token in tokens(text) {
                if seen.insert(token.clone()) {
                    let ids = inverted.entry(token).or_default();
                    if ids.last().map(|last| last != &id).unwrap_or(true) {
                        ids.push(id.clone());
                    }
                }
            }
        };

        let entry = &resolved.entry;
        push_tokens(&entry.id, &mut seen, &mut self.inverted);
        push_tokens(&entry.name, &mut seen, &mut self.inverted);
        push_tokens(&entry.institution, &mut seen, &mut self.inverted);
        push_tokens(&entry.description, &mut seen, &mut self.inverted);
        push_tokens(&entry.tags.join(" "), &mut seen, &mut self.inverted);
        push_tokens(&entry.aliases.join(" "), &mut seen, &mut self.inverted);
        push_tokens(&entry.content, &mut seen, &mut self.inverted);

        if !existed {
            self.order.push(id.clone());
        }
        self.entries.insert(id, resolved);
    }

    /// Lookup O(1) por id ou alias (case-insensitive).
    pub fn get(&self, key: &str) -> Option<&ResolvedEntry> {
        let key = normalize_key(key);
        if let Some(entry) = self.entries.get(&key) {
            return Some(entry);
        }
        if let Some(id) = self.aliases.get(&key) {
            return self.entries.get(id);
        }
        None
    }

    /// Lista ordenada: builtins, depois usuário, depois missing; por id.
    pub fn list_sorted(&self) -> Vec<ResolvedEntry> {
        let mut list: Vec<ResolvedEntry> = self
            .order
            .iter()
            .filter_map(|id| self.entries.get(id).cloned())
            .collect();
        list.sort_by(|a, b| {
            (
                a.missing,
                a.source == Source::User,
                a.entry.id.to_lowercase(),
            )
                .cmp(&(
                    b.missing,
                    b.source == Source::User,
                    b.entry.id.to_lowercase(),
                ))
        });
        list
    }

    /// Id resolvido do template ativo; fallback para o builtin base `abnt`.
    pub fn active_id(&self) -> Option<String> {
        if let Some(active) = &self.active {
            if let Some(entry) = self.get(active) {
                return Some(normalize_key(&entry.entry.id));
            }
        }
        if self.entries.contains_key("abnt") {
            return Some("abnt".to_string());
        }
        None
    }

    /// Define e persiste o template ativo no índice do usuário.
    pub fn set_active(&mut self, key: &str) -> Result<String, String> {
        let id = match self.get(key) {
            Some(entry) if !entry.missing => normalize_key(&entry.entry.id),
            Some(_) => return Err(format!("template '{key}' está com arquivo ausente")),
            None => {
                return Err(format!(
                    "template '{key}' não encontrado (veja 'abnt template list')"
                ));
            }
        };
        self.user_index.active = Some(id.clone());
        save_index(&self.user_index_path, &self.user_index)?;
        self.active = Some(id.clone());
        Ok(id)
    }

    pub fn search(&self, query: &str) -> Vec<SearchHit> {
        search_registry(self, query)
    }
}
