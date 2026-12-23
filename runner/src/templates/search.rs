// search.rs
// Responsabilidade: busca full-text + metadados sobre o registro em memória.
// Usa o índice invertido para tokens exatos e faz um passe de substring nos
// metadados (para prefixos) e no conteúdo dobrado (para pontuação).

use super::registry::Registry;
use super::text::{fold, normalize_key, tokens, truncate_chars};

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub id: String,
    pub score: f64,
    pub snippet: Option<String>,
}

pub fn search_registry(registry: &Registry, query: &str) -> Vec<SearchHit> {
    let raw_query = query.trim();
    let folded_query = fold(raw_query);
    let query_tokens = tokens(raw_query);
    let empty = query_tokens.is_empty();

    let mut hits: Vec<SearchHit> = Vec::new();

    for id in &registry.order {
        let Some(resolved) = registry.entries.get(id) else {
            continue;
        };
        let entry = &resolved.entry;

        let meta_fields = [
            entry.id.as_str(),
            entry.name.as_str(),
            entry.institution.as_str(),
            entry.description.as_str(),
            &entry.tags.join(" "),
            &entry.aliases.join(" "),
        ]
        .join(" ");
        let meta_folded = fold(&meta_fields);
        let meta_tokens = tokens(&meta_fields);
        let content_folded = fold(&entry.content);

        let mut score = 0.0;

        if !empty {
            for token in &query_tokens {
                if normalize_key(&entry.id) == *token
                    || entry
                        .aliases
                        .iter()
                        .any(|alias| normalize_key(alias) == *token)
                {
                    score += 120.0;
                }

                if meta_tokens.iter().any(|t| t == token) {
                    score += 40.0;
                } else if meta_folded.contains(token.as_str()) {
                    score += 15.0;
                }

                let in_inverted = registry
                    .inverted
                    .get(token)
                    .map(|ids| ids.iter().any(|x| x == id))
                    .unwrap_or(false);
                if in_inverted {
                    score += 10.0;
                }

                let count = content_folded.matches(token.as_str()).count();
                if count > 0 {
                    score += (count.min(5) as f64) * 1.0;
                }
            }

            if folded_query.chars().count() >= 3 {
                if meta_folded.contains(&folded_query) {
                    score += 25.0;
                }
                if content_folded.contains(&folded_query) {
                    score += 5.0;
                }
            }

            if score <= 0.0 {
                continue;
            }
        }

        let snippet = if empty {
            None
        } else {
            find_snippet(&entry.content, &query_tokens, &folded_query)
        };

        hits.push(SearchHit {
            id: id.clone(),
            score,
            snippet,
        });
    }

    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
    hits
}

fn find_snippet(content: &str, query_tokens: &[String], folded_query: &str) -> Option<String> {
    let first_token = query_tokens.first().map(String::as_str)?;
    for line in content.lines() {
        let folded_line = fold(line);
        if folded_line.contains(first_token)
            || (!folded_query.is_empty() && folded_line.contains(folded_query))
        {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                return Some(truncate_chars(trimmed, 120));
            }
        }
    }
    None
}
