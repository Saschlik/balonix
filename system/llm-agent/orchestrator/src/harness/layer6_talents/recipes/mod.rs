//! Datengesteuerte Talente: neue Fähigkeiten als JSON-Rezept statt Rust-Code.
//!
//! Ein Rezept beschreibt EIN Talent vollständig deklarativ:
//! semantischer Anker, Eingabe-Muster, auszuführendes Programm, Sicherheitszone.
//! Damit wächst die Talent-Bibliothek durch Dateien in `talents.d/*.json`,
//! nicht durch neue Match-Arme in Rust.
//!
//! Sicherheitsmodell (ADR-0015-konform, strukturell statt Wortlisten):
//! - Argumente werden NIE durch eine Shell gereicht (`Command` mit Argumentliste).
//! - Eingefangene Werte werden auf ein striktes Zeichenalphabet normalisiert;
//!   alles andere wird abgelehnt, nicht bereinigt.
//! - Nur `green`-Rezepte laufen ohne Bestätigung; `yellow` braucht ein
//!   einmaliges Bestätigungs-Token (Wiederholung innerhalb von 60 s);
//!   `red`/`black` werden ehrlich abgelehnt statt heimlich ausgeführt.
//! - Jedes Programm muss auflösbar sein (absoluter Pfad oder bekannte Bin-Dirs).

mod exec;
mod parse;

pub use exec::{execute_recipe, resolve_program, try_execute};
pub use parse::match_recipe;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::TalentDescriptor;
use crate::harness::layer5_safety::SafetyZone;

/// Ein Rezept beschreibt genau ein Talent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TalentRecipe {
    /// Eindeutige ID, z. B. `player.play_pause`.
    pub id: String,
    /// Menschlicher Titel (Deutsch) - kanonischer Fallback.
    pub title_de: String,
    /// Optionale Übersetzungen des Titels (`{"en": "..."}`); Sprache ist Daten,
    /// nicht Code. Gehört bewusst zum Rezept (auch Nutzer-Rezepte sind
    /// übersetzbar), nicht in den compile-time-orchestrator-Katalog.
    #[serde(default)]
    pub titles: BTreeMap<String, String>,
    /// Semantischer Anker: ein Satz, der beschreibt, wann das Talent gemeint ist.
    pub anchor: String,
    /// `green` | `yellow` | `red` | `black`
    pub zone: String,
    /// Reine Lese-Talente verändern nichts (kein Undo-Punkt nötig).
    #[serde(default)]
    pub read_only: bool,
    /// Darf das Rezept auch auf eine Frage antworten (z. B. Speicherplatz)?
    /// Nur für Lese-Talente sinnvoll - Schreib-Talente bleiben Fragen gegenüber taub.
    #[serde(default)]
    pub allow_question: bool,
    /// Programmname (PATH) oder absoluter Pfad. Niemals eine Shell.
    pub program: String,
    /// Argumente; `{value}` wird durch den eingefangenen Wert ersetzt.
    #[serde(default)]
    pub args: Vec<String>,
    /// Eingabe-Muster (strukturell: Text davor/danach, kein freies Raten).
    #[serde(default)]
    pub patterns: Vec<RecipePattern>,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
}

/// Strukturelles Muster: `before` … Wert … `after`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipePattern {
    /// Text direkt vor dem Wert (klein geschrieben, z. B. "helligkeit auf ").
    pub before: String,
    /// Text direkt nach dem Wert (z. B. "%"). Leer = bis zum nächsten Leerzeichen.
    #[serde(default)]
    pub after: String,
    /// Sprache des Musters ("de", "en", …) - informativ; gematcht wird über alle Sprachen.
    #[serde(default)]
    pub lang: Option<String>,
}

fn default_timeout_ms() -> u64 {
    3000
}

impl TalentRecipe {
    /// Titel in der Wunschsprache; unbekannte Sprache -> Deutsch.
    pub fn title(&self, lang: &str) -> String {
        self.titles
            .get(lang)
            .cloned()
            .unwrap_or_else(|| self.title_de.clone())
    }
}

/// Treffer eines Rezepts auf einer Anfrage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeMatch {
    pub recipe_id: String,
    pub value: Option<String>,
}

/// Ergebnis einer ausgeführten Talent-Rezept-Aktion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeOutcome {
    pub recipe_id: String,
    pub title: String,
    pub output: String,
}

/// Ergebnis des Rezept-Reflexes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipeAttempt {
    /// Kein Rezept passt - die nächste Stufe entscheidet.
    NoMatch,
    /// Ein Rezept wurde ausgeführt (oder ist mit Grund gescheitert).
    Done(Result<RecipeOutcome, String>),
    /// Zone Gelb: Bestätigung fehlt. Derselbe Auftrag innerhalb von 60 s führt aus.
    NeedsConfirmation { recipe_id: String, title: String },
}

pub(super) const MAX_ARGS: usize = 16;
pub(super) const MAX_OUTPUT: usize = 4000;

/// Parst die Zone eines Rezepts - unbekannte Zonen sind ein Fehler, kein Default.
pub fn parse_zone(zone: &str) -> Result<SafetyZone, String> {
    match zone.trim().to_lowercase().as_str() {
        "green" => Ok(SafetyZone::GreenInstant),
        "yellow" => Ok(SafetyZone::YellowBundledDiff),
        "red" => Ok(SafetyZone::RedCriticalGate),
        "black" => Ok(SafetyZone::BlackForbidden),
        other => Err(format!(
            "Unbekannte Zone '{other}' (erlaubt: green, yellow, red, black)"
        )),
    }
}

/// Validiert ein Rezept vollständig - lieber laut ablehnen als halb ausführen.
pub fn validate_recipe(recipe: &TalentRecipe) -> Result<(), String> {
    let id = recipe.id.trim();
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    {
        return Err(format!(
            "Ungültige Rezept-ID '{}' (erlaubt: a-z, 0-9, '.', '_', '-')",
            recipe.id
        ));
    }
    if recipe.title_de.trim().is_empty() || recipe.anchor.trim().is_empty() {
        return Err(format!(
            "Rezept '{id}': title_de und anchor dürfen nicht leer sein"
        ));
    }
    parse_zone(&recipe.zone)?;
    let prog = recipe.program.trim();
    if prog.is_empty() {
        return Err(format!("Rezept '{id}': program fehlt"));
    }
    if prog.contains([';', '|', '&', '$', '`', '\n', '\0'])
        || prog.chars().any(char::is_whitespace)
        || prog.contains("{value}")
    {
        return Err(format!(
            "Rezept '{id}': program enthält Shell-Metazeichen, Leerzeichen oder Platzhalter"
        ));
    }
    if recipe.args.len() > MAX_ARGS {
        return Err(format!("Rezept '{id}': zu viele Argumente"));
    }
    for arg in &recipe.args {
        if arg.contains('\0') {
            return Err(format!("Rezept '{id}': Argument enthält NUL"));
        }
    }
    for pattern in &recipe.patterns {
        if pattern.before.trim().is_empty() {
            return Err(format!(
                "Rezept '{id}': pattern.before darf nicht leer sein"
            ));
        }
        if let Some(lang) = &pattern.lang {
            if lang.len() < 2 || lang.len() > 3 || !lang.chars().all(|c| c.is_ascii_alphabetic()) {
                return Err(format!("Rezept '{id}': ungültige Sprachangabe '{lang}'"));
            }
        }
    }
    if recipe.timeout_ms == 0 || recipe.timeout_ms > 60_000 {
        return Err(format!("Rezept '{id}': timeout_ms muss 1..=60000 sein"));
    }
    Ok(())
}

/// Lädt alle `*.json`-Rezepte aus einem Verzeichnis (fehlendes Verzeichnis = leer).
pub fn load_recipes(dir: &Path) -> Result<Vec<TalentRecipe>, String> {
    load_recipes_from_dirs(&[dir.to_path_buf()])
}

/// Lädt Rezepte aus mehreren Verzeichnissen. Reihenfolge = Priorität:
/// Ein Rezept mit derselben ID in einem früheren Verzeichnis überschreibt
/// das spätere bewusst (Nutzer-Rezept vor System-Rezept).
pub fn load_recipes_from_dirs(dirs: &[PathBuf]) -> Result<Vec<TalentRecipe>, String> {
    let mut merged: Vec<TalentRecipe> = Vec::new();
    for dir in dirs {
        for recipe in load_single_dir(dir)? {
            // Früheres Verzeichnis hat Vorrang: Nutzer-Rezept schlägt System-Rezept.
            if merged.iter().any(|r| r.id == recipe.id) {
                continue;
            }
            merged.push(recipe);
        }
    }
    Ok(merged)
}

fn load_single_dir(dir: &Path) -> Result<Vec<TalentRecipe>, String> {
    // Grenzen statt Vertrauen: das Verzeichnis ist nutzerschreibbar, ein
    // versehentlich riesiges Rezept darf den Agenten nicht ausbremsen.
    const MAX_RECIPES_PER_DIR: usize = 256;
    const MAX_RECIPE_FILE_BYTES: u64 = 64 * 1024;

    let mut recipes: Vec<TalentRecipe> = Vec::new();
    if !dir.exists() {
        return Ok(recipes);
    }
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("Rezept-Verzeichnis nicht lesbar: {e}"))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|e| e == "json").unwrap_or(false))
        .collect();
    paths.sort();
    for path in paths {
        if recipes.len() >= MAX_RECIPES_PER_DIR {
            return Err(crate::i18n::t_args(
                "recipe.load.too_many",
                &[
                    ("dir", &dir.display().to_string()),
                    ("max", &MAX_RECIPES_PER_DIR.to_string()),
                ],
            ));
        }
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if size > MAX_RECIPE_FILE_BYTES {
            return Err(crate::i18n::t_args(
                "recipe.load.too_large",
                &[
                    ("path", &path.display().to_string()),
                    ("kib", &(MAX_RECIPE_FILE_BYTES / 1024).to_string()),
                ],
            ));
        }
        let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let recipe: TalentRecipe = serde_json::from_str(&raw)
            .map_err(|e| format!("{}: kein gültiges Rezept-JSON: {e}", path.display()))?;
        validate_recipe(&recipe)?;
        if recipes.iter().any(|r| r.id == recipe.id) {
            return Err(format!("Doppelte Rezept-ID '{}'", recipe.id));
        }
        recipes.push(recipe);
    }
    Ok(recipes)
}

/// Standard-Ort für Rezepte im Repo: `<repo>/talents.d` (für Tests/Benchmarks).
pub fn recipes_dir(repo_root: &Path) -> PathBuf {
    repo_root.join("talents.d")
}

/// Laufzeit-Verzeichnisse, Priorität: Nutzer zuerst, dann das OS.
/// `/etc/balonix` ist der systemweite Bauplan-Ort (im Entwicklermodus ein
/// Symlink auf `~/balonixOS`, im Endnutzer-Modus der Runtime-Baum).
pub fn recipe_dirs(home_dir: &str) -> Vec<PathBuf> {
    vec![
        Path::new(home_dir).join(".config/balonix/talents.d"),
        PathBuf::from("/etc/balonix/talents.d"),
    ]
}

/// Lädt die aktive Talent-Bibliothek (Nutzer-Rezepte vor System-Rezepten).
pub fn load_runtime_recipes(home_dir: &str) -> Result<Vec<TalentRecipe>, String> {
    load_recipes_from_dirs(&recipe_dirs(home_dir))
}

/// Talent-Deskriptoren der aktiven Rezept-Bibliothek für Status/IPC-Anzeigen.
/// Rein informativ: Rezepte werden deterministisch geroutet, nicht per LLM-Tool-Calling.
pub fn catalog_descriptors(home_dir: &str) -> Vec<TalentDescriptor> {
    let Ok(recipes) = load_runtime_recipes(home_dir) else {
        return Vec::new();
    };
    recipes
        .iter()
        .map(|r| TalentDescriptor {
            id: format!("recipe:{}", r.id),
            name_de: r.title_de.clone(),
            description: r.anchor.clone(),
            tool_signatures: Vec::new(),
            safety_zone: parse_zone(&r.zone).unwrap_or(SafetyZone::BlackForbidden),
            semantic_keywords: Vec::new(),
        })
        .collect()
}

#[cfg(test)]
mod tests;
