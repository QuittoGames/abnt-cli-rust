// store.rs
// Responsabilidade: operações que mutam o registro do usuário — add, create,
// remove — sempre copiando os arquivos para o diretório gerenciado.

use std::fs;
use std::path::{Path, PathBuf};

use super::config::{Context, absolute};
use super::index::{load_index, save_index, sha256_hex};
use super::model::{Source, TemplateEntry};
use super::registry::Registry;
use super::text::{normalize_key, slugify, validate_id};

#[derive(Debug, Clone, Default)]
pub struct AddOptions {
    pub path: PathBuf,
    pub id: Option<String>,
    pub name: Option<String>,
    pub institution: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub force: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CreateOptions {
    pub id: String,
    pub from: Option<String>,
    pub name: Option<String>,
    pub institution: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub force: bool,
}

fn check_collision(registry: &Registry, id: &str, force: bool) -> Result<(), String> {
    if let Some(existing) = registry.entries.get(id) {
        if !force {
            return Err(match existing.source {
                Source::Builtin => format!(
                    "id '{id}' já existe como template builtin; use --force para sombreá-lo com um template do usuário"
                ),
                Source::User => format!(
                    "id '{id}' já existe no registro do usuário; use --force para sobrescrever"
                ),
            });
        }
    } else if let Some(target) = registry.aliases.get(id) {
        if !force {
            return Err(format!(
                "id '{id}' já é alias do template '{target}'; use --force para sobrescrever ou escolha outro id"
            ));
        }
    }
    Ok(())
}

/// Registra um `.tex` existente: copia o arquivo (e a pasta `components/`
/// irmã, se existir) para `user_dir/templates/<id>/`.
pub fn add_template(ctx: &Context, opts: AddOptions) -> Result<TemplateEntry, String> {
    let source_path = absolute(opts.path.clone());
    if !source_path.is_file() {
        return Err(format!(
            "arquivo de template não encontrado: '{}'",
            source_path.display()
        ));
    }
    let is_tex = source_path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("tex"))
        .unwrap_or(false);
    if !is_tex {
        return Err(format!(
            "o arquivo '{}' não tem extensão .tex",
            source_path.display()
        ));
    }

    let file_name = source_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "nome de arquivo inválido".to_string())?;
    let stem = source_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "template".to_string());

    let id = match opts.id {
        Some(id) => normalize_key(&id),
        None => slugify(&stem),
    };
    validate_id(&id)?;

    let registry = Registry::load(ctx)?;
    check_collision(&registry, &id, opts.force)?;

    let dest_dir = ctx.user_templates_dir().join(&id);
    if dest_dir.exists() {
        fs::remove_dir_all(&dest_dir)
            .map_err(|e| format!("falha ao limpar '{}': {e}", dest_dir.display()))?;
    }
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("falha ao criar '{}': {e}", dest_dir.display()))?;

    let dest_file = dest_dir.join(&file_name);
    fs::copy(&source_path, &dest_file).map_err(|e| format!("falha ao copiar template: {e}"))?;

    let source_components = source_path.parent().map(|p| p.join("components"));
    if let Some(components) = source_components {
        if components.is_dir() {
            copy_dir_all(&components, &dest_dir.join("components"))?;
        }
    }

    let content = fs::read_to_string(&dest_file)
        .map_err(|e| format!("falha ao ler template copiado: {e}"))?;
    let hash = sha256_hex(&content);

    let mut entry = TemplateEntry::new(
        &id,
        opts.name.unwrap_or(stem),
        format!("templates/{id}/{file_name}"),
    );
    entry.institution = opts.institution.unwrap_or_default();
    entry.description = opts.description.unwrap_or_default();
    entry.tags = opts.tags;
    entry.aliases = opts.aliases;
    entry.sha256 = hash;
    entry.content = content;

    upsert_user_entry(ctx, entry.clone())?;
    Ok(entry)
}

/// Cria um template próprio copiando um template existente (por padrão o base
/// `abnt`) para `user_dir/templates/<id>/`, pronto para edição.
pub fn create_template(ctx: &Context, opts: CreateOptions) -> Result<TemplateEntry, String> {
    let id = normalize_key(&opts.id);
    validate_id(&id)?;

    let registry = Registry::load(ctx)?;
    check_collision(&registry, &id, opts.force)?;

    // Origem: --from ou builtin base `abnt` ou template.tex do repo.
    let (source_path, source_id) = if let Some(from) = &opts.from {
        match registry.get(from) {
            Some(entry) if !entry.missing => (entry.path.clone(), normalize_key(&entry.entry.id)),
            Some(_) => {
                return Err(format!(
                    "template de origem '{from}' está com arquivo ausente"
                ));
            }
            None => return Err(format!("template de origem '{from}' não encontrado")),
        }
    } else if let Some(entry) = registry.get("abnt") {
        if entry.missing {
            return Err("template base 'abnt' está com arquivo ausente".to_string());
        }
        (entry.path.clone(), "abnt".to_string())
    } else if let Some(repo_templates) = ctx.repo_templates_dir() {
        let base = repo_templates.join("template.tex");
        if !base.is_file() {
            return Err("template base 'template.tex' não encontrado no repositório".to_string());
        }
        (base, "abnt".to_string())
    } else {
        return Err("não foi possível localizar o template base 'abnt'".to_string());
    };

    let dest_dir = ctx.user_templates_dir().join(&id);
    if source_path.starts_with(&dest_dir) {
        return Err(format!(
            "o template de origem '{source_id}' está no mesmo diretório de destino; use outro id ou --from de outro template"
        ));
    }
    if dest_dir.exists() {
        fs::remove_dir_all(&dest_dir)
            .map_err(|e| format!("falha ao limpar '{}': {e}", dest_dir.display()))?;
    }
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("falha ao criar '{}': {e}", dest_dir.display()))?;

    let dest_file = dest_dir.join("template.tex");
    fs::copy(&source_path, &dest_file)
        .map_err(|e| format!("falha ao copiar template base: {e}"))?;

    if let Some(parent) = source_path.parent() {
        let components = parent.join("components");
        if components.is_dir() {
            copy_dir_all(&components, &dest_dir.join("components"))?;
        }
    }

    let content =
        fs::read_to_string(&dest_file).map_err(|e| format!("falha ao ler template criado: {e}"))?;
    let hash = sha256_hex(&content);

    let mut entry = TemplateEntry::new(
        &id,
        opts.name.unwrap_or_else(|| id.clone()),
        format!("templates/{id}/template.tex"),
    );
    entry.institution = opts.institution.unwrap_or_default();
    entry.description = opts
        .description
        .unwrap_or_else(|| format!("Template criado a partir de '{source_id}'."));
    entry.tags = opts.tags;
    entry.aliases = opts.aliases;
    entry.sha256 = hash;
    entry.content = content;

    upsert_user_entry(ctx, entry.clone())?;
    Ok(entry)
}

/// Remove um template do índice do usuário e apaga sua pasta gerenciada.
pub fn remove_template(ctx: &Context, key: &str) -> Result<String, String> {
    let id = normalize_key(key);
    let registry = Registry::load(ctx)?;
    let mut user_index = load_index(&ctx.user_index_path())?;

    let pos = user_index
        .templates
        .iter()
        .position(|e| normalize_key(&e.id) == id);
    let Some(pos) = pos else {
        if registry
            .entries
            .get(&id)
            .map(|e| e.source == Source::Builtin)
            .unwrap_or(false)
        {
            return Err(format!(
                "o template '{id}' é builtin e não pode ser removido (use --force ao adicionar para sombreá-lo)"
            ));
        }
        return Err(format!(
            "template '{id}' não encontrado no registro do usuário"
        ));
    };

    let removed = user_index.templates.remove(pos);

    let active_is_removed = user_index
        .active
        .as_ref()
        .map(|a| {
            normalize_key(a) == id
                || registry
                    .get(a)
                    .map(|e| normalize_key(&e.entry.id) == id)
                    .unwrap_or(false)
        })
        .unwrap_or(false);
    if active_is_removed {
        user_index.active = None;
    }

    save_index(&ctx.user_index_path(), &user_index)?;

    // Apaga a pasta gerenciada apenas se estiver dentro de user_dir/templates/<id>.
    let entry_path = absolute(ctx.user_dir.join(&removed.file));
    let templates_root = ctx.user_templates_dir();
    if let Some(dir) = entry_path.parent() {
        if dir.starts_with(&templates_root) && dir != templates_root {
            let _ = fs::remove_dir_all(dir);
        }
    }

    Ok(removed.id)
}

fn upsert_user_entry(ctx: &Context, entry: TemplateEntry) -> Result<(), String> {
    let mut user_index = load_index(&ctx.user_index_path())?;
    let id = normalize_key(&entry.id);
    user_index.templates.retain(|e| normalize_key(&e.id) != id);
    user_index.templates.push(entry);
    save_index(&ctx.user_index_path(), &user_index)
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("falha ao criar '{}': {e}", dst.display()))?;
    let read = fs::read_dir(src).map_err(|e| format!("falha ao ler '{}': {e}", src.display()))?;
    for item in read {
        let item = item.map_err(|e| format!("falha ao iterar '{}': {e}", src.display()))?;
        let file_type = item
            .file_type()
            .map_err(|e| format!("falha ao inspecionar '{}': {e}", item.path().display()))?;
        let target = dst.join(item.file_name());
        if file_type.is_dir() {
            copy_dir_all(&item.path(), &target)?;
        } else {
            fs::copy(item.path(), &target).map_err(|e| {
                format!(
                    "falha ao copiar '{}' para '{}': {e}",
                    item.path().display(),
                    target.display()
                )
            })?;
        }
    }
    Ok(())
}
