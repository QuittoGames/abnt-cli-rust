// config.rs
// Responsabilidade: descoberta de diretórios (repo, usuário) e caminhos dos índices.

use std::env;
use std::path::PathBuf;

/// Contexto de localização do registro híbrido (repo + usuário).
#[derive(Debug, Clone)]
pub struct Context {
    pub repo_dir: Option<PathBuf>,
    pub user_dir: PathBuf,
}

impl Context {
    pub fn discover() -> Self {
        Self {
            repo_dir: discover_repo_root(),
            user_dir: discover_user_dir(),
        }
    }

    #[cfg(test)]
    pub fn with_dirs(repo_dir: Option<PathBuf>, user_dir: PathBuf) -> Self {
        Self {
            repo_dir: repo_dir.map(absolute),
            user_dir: absolute(user_dir),
        }
    }

    pub fn repo_templates_dir(&self) -> Option<PathBuf> {
        self.repo_dir.as_ref().map(|r| r.join("templetes"))
    }

    pub fn repo_index_path(&self) -> Option<PathBuf> {
        self.repo_templates_dir().map(|d| d.join("index.json"))
    }

    pub fn user_index_path(&self) -> PathBuf {
        self.user_dir.join("index.json")
    }

    pub fn user_templates_dir(&self) -> PathBuf {
        self.user_dir.join("templates")
    }
}

/// Descobre a raiz do repositório ABNT:
/// 1. env `ABNT_REPO_DIR`;
/// 2. ancestral do executável que contenha `templetes/`;
/// 3. ancestral do diretório atual que contenha `templetes/template.tex`.
pub fn discover_repo_root() -> Option<PathBuf> {
    if let Ok(p) = env::var("ABNT_REPO_DIR") {
        if !p.trim().is_empty() {
            let pb = PathBuf::from(p);
            if pb.is_dir() {
                return Some(absolute(pb));
            }
        }
    }
    if let Ok(exe) = env::current_exe() {
        for anc in exe.ancestors().skip(1).take(8) {
            if anc.join("templetes").is_dir() {
                return Some(anc.to_path_buf());
            }
        }
    }
    if let Ok(cwd) = env::current_dir() {
        for anc in cwd.ancestors() {
            if anc.join("templetes").join("template.tex").is_file() {
                return Some(anc.to_path_buf());
            }
        }
    }
    None
}

/// Diretório global do usuário para templates próprios e índice ativo.
/// Windows: `%APPDATA%\abnt` (fallback `%USERPROFILE%\.abnt`).
/// Unix: `$XDG_CONFIG_HOME/abnt` (fallback `~/.config/abnt`).
pub fn discover_user_dir() -> PathBuf {
    if let Ok(p) = env::var("ABNT_USER_DIR") {
        if !p.trim().is_empty() {
            return absolute(PathBuf::from(p));
        }
    }
    #[cfg(windows)]
    {
        if let Ok(appdata) = env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("abnt");
            }
        }
        if let Ok(profile) = env::var("USERPROFILE") {
            if !profile.trim().is_empty() {
                return PathBuf::from(profile).join(".abnt");
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("abnt");
            }
        }
        if let Ok(home) = env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join(".config").join("abnt");
            }
        }
    }
    absolute(PathBuf::from(".abnt"))
}

/// Torna um caminho absoluto sem canonicalizar (evita prefixo `\\?\` no Windows).
pub fn absolute(path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        std::path::absolute(&path).unwrap_or(path)
    }
}
