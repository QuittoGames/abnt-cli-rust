// text.rs
// Responsabilidade: normalização de texto usada por busca, ids e aliases.
// Tudo aqui é puro (sem I/O) para ser testável isoladamente.

/// Dobra acentos comuns do português/latim e passa para minúsculas.
/// Usado para busca e geração de slugs ("Colégio" -> "colegio").
pub fn fold(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        for lower in ch.to_lowercase() {
            let mapped = match lower {
                'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
                'ú' | 'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                'ñ' => 'n',
                'ý' | 'ÿ' => 'y',
                other => other,
            };
            out.push(mapped);
        }
    }
    out
}

/// Tokeniza texto dobrado em palavras alfanuméricas ASCII.
pub fn tokens(input: &str) -> Vec<String> {
    fold(input)
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// Chave canônica de lookup (id/alias): trim + minúsculas.
pub fn normalize_key(input: &str) -> String {
    input.trim().to_lowercase()
}

/// Converte um texto livre em slug de id: "Colégio Canello Marques" -> "colegio-canello-marques".
pub fn slugify(input: &str) -> String {
    let folded = fold(input);
    let mut out = String::new();
    let mut pending_dash = false;
    for ch in folded.chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(ch);
        } else {
            pending_dash = true;
        }
    }
    out
}

/// Valida um id de template: minúsculas, dígitos, `-`, `_`, `.`; começa alfanumérico.
pub fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("id vazio".to_string());
    }
    let first = id.chars().next().unwrap();
    if !first.is_ascii_alphanumeric() {
        return Err(format!(
            "id inválido '{id}': deve começar com letra ou dígito"
        ));
    }
    for ch in id.chars() {
        let ok =
            ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_' || ch == '.';
        if !ok {
            return Err(format!(
                "id inválido '{id}': use apenas minúsculas, dígitos, '-', '_' ou '.'"
            ));
        }
    }
    Ok(())
}

/// Trunca por quantidade de caracteres (não bytes), adicionando "…" quando corta.
pub fn truncate_chars(input: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    let count = input.chars().count();
    if count <= max {
        return input.to_string();
    }
    let mut out: String = input.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Escapa uma string para uso em argumento YAML com aspas duplas.
pub fn yaml_quote(input: &str) -> String {
    let escaped = input.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_remove_acentos() {
        assert_eq!(fold("Colégio Canello Marques"), "colegio canello marques");
        assert_eq!(
            fold("ABNT NBR 14724 — Introdução"),
            "abnt nbr 14724 — introducao"
        );
    }

    #[test]
    fn slugify_gera_id() {
        assert_eq!(
            slugify("Colégio Canello Marques"),
            "colegio-canello-marques"
        );
        assert_eq!(slugify("  Template USP 2026 "), "template-usp-2026");
    }

    #[test]
    fn validate_id_aceita_e_rejeita() {
        assert!(validate_id("abnt").is_ok());
        assert!(validate_id("meu-template.v2").is_ok());
        assert!(validate_id("").is_err());
        assert!(validate_id("Template").is_err());
        assert!(validate_id("com espaço").is_err());
        assert!(validate_id("-inicio").is_err());
    }

    #[test]
    fn truncate_respeita_chars() {
        assert_eq!(truncate_chars("abc", 5), "abc");
        assert_eq!(truncate_chars("abcdef", 4), "abc…");
    }
}
