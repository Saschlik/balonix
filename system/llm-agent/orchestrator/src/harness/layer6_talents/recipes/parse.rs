//! Strukturelles Muster-Matching & Wert-Validierung für `TalentRecipe`.

use super::{RecipeMatch, RecipePattern, TalentRecipe};

/// Prüft ein Muster an einer konkreten Fundstelle (`rest` = Text nach `before`).
fn match_pattern_rest(
    recipe: &TalentRecipe,
    pattern: &RecipePattern,
    rest: &str,
) -> Option<RecipeMatch> {
    let needs_value = recipe.args.iter().any(|a| a.contains("{value}"));
    let after = pattern.after.to_lowercase();
    let raw = if after.is_empty() {
        // Wortgrenze: "wlan aus" darf nicht in "wlan ausgang" treffen.
        // Rezepte mit Wert dürfen direkt angrenzenden Text einfangen.
        if !needs_value && rest.chars().next().is_some_and(char::is_alphanumeric) {
            return None;
        }
        rest.split_whitespace().next().unwrap_or("")
    } else {
        let end = rest.find(&after)?;
        rest.get(..end)?
    };
    let value = raw.trim();
    if !value.is_empty() {
        return Some(RecipeMatch {
            recipe_id: recipe.id.clone(),
            value: Some(value.to_string()),
        });
    }
    if needs_value {
        // Muster ohne Wert taugt nicht für ein Rezept, das einen Wert braucht.
        return None;
    }
    // Muster ohne einzufangenden Wert (reine Aktion) darf ebenfalls treffen.
    if pattern.after.is_empty() {
        return Some(RecipeMatch {
            recipe_id: recipe.id.clone(),
            value: None,
        });
    }
    None
}

/// Findet das erste Rezept, dessen Muster in der Anfrage passt.
/// Reihenfolge = Rezeptliste (stabil, deterministisch); alle Fundstellen eines
/// Ankers werden geprüft, nicht nur die erste.
pub fn match_recipe(recipes: &[TalentRecipe], query: &str) -> Option<RecipeMatch> {
    let q = query.trim().to_lowercase();
    for recipe in recipes {
        for pattern in &recipe.patterns {
            let before = pattern.before.to_lowercase();
            // Alle Fundstellen in Reihenfolge; `match_indices` ist auch für ein
            // (ungültiges) leeres Muster endlich - eine Schleife kann nie hängen.
            for (pos, _) in q.match_indices(&before) {
                let rest_start = pos + before.len();
                let Some(rest) = q.get(rest_start..) else {
                    continue;
                };
                if let Some(m) = match_pattern_rest(recipe, pattern, rest) {
                    return Some(m);
                }
            }
        }
        // Rezepte ohne Muster (z. B. einfache Aktionen) matchen nur über die Semantik,
        // nicht über dieses deterministische Matching.
    }
    None
}

/// Eingefangene Werte: nur ein striktes Alphabet, sonst Ablehnung.
pub(super) fn sanitize_value(value: &str) -> Result<String, String> {
    let v = value.trim();
    if v.is_empty() || v.len() > 200 {
        return Err("Wert ist leer oder zu lang".to_string());
    }
    if v.starts_with('-') {
        return Err(format!("Wert '{v}' darf nicht mit '-' beginnen"));
    }
    if !v
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '%' | '+' | '/' | ':' | ','))
    {
        return Err(format!("Wert '{v}' enthält unerlaubte Zeichen"));
    }
    Ok(v.to_string())
}
