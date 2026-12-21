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
//! - Nur `green`-Rezepte laufen ohne Bestätigung; `yellow`/`red`/`black` werden
//!   ehrlich abgelehnt statt heimlich ausgeführt.
//! - Jedes Programm muss auflösbar sein (absoluter Pfad oder bekannte Bin-Dirs).

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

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
    pub titles: std::collections::BTreeMap<String, String>,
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

const MAX_ARGS: usize = 16;
const MAX_OUTPUT: usize = 4000;

const BIN_DIRS: &[&str] = &[
    "/run/current-system/sw/bin",
    "/run/wrappers/bin",
    "/usr/local/bin",
    "/usr/bin",
    "/bin",
];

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
    if recipe.program.trim().is_empty() {
        return Err(format!("Rezept '{id}': program fehlt"));
    }
    if recipe.program.contains([';', '|', '&', '$', '`', '\n']) {
        return Err(format!("Rezept '{id}': program enthält Shell-Metazeichen"));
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

const CONFIRM_TTL_SECS: u64 = 60;

fn confirm_path(home_dir: &str) -> PathBuf {
    Path::new(home_dir).join(".local/share/balonix/state/pending_recipe_confirm.json")
}

fn epoch_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Merkt sich eine offene Bestätigung für genau ein Rezept (60 s).
fn issue_confirm(home_dir: &str, recipe_id: &str) {
    let path = confirm_path(home_dir);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let payload = serde_json::json!({
        "recipe_id": recipe_id,
        "expires_epoch": epoch_now() + CONFIRM_TTL_SECS,
    });
    let _ = fs::write(path, payload.to_string());
}

/// Prüft und verbraucht die Bestätigung atomar (einmalig, auch bei Ablauf).
fn take_confirm(home_dir: &str, recipe_id: &str) -> bool {
    let path = confirm_path(home_dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return false;
    };
    let _ = fs::remove_file(&path);
    serde_json::from_str::<serde_json::Value>(&raw).is_ok_and(|v| {
        v.get("recipe_id").and_then(|x| x.as_str()) == Some(recipe_id)
            && v.get("expires_epoch")
                .and_then(|x| x.as_u64())
                .is_some_and(|exp| epoch_now() <= exp)
    })
}

/// Deterministischer Rezept-Reflex: `NoMatch` = kein Rezept passt, dann entscheidet
/// die nächste Stufe. Grüne Zonen laufen sofort; gelbe Zonen erst nach Bestätigung
/// durch Wiederholung (60 s, Einmal-Token) - `red`/`black` werden hier nie ausgeführt.
/// `allow_side_effects = false` (Read-Only-Modus) lässt nur reine Lese-Talente zu.
pub fn try_execute(
    home_dir: &str,
    query: &str,
    is_question: bool,
    allow_side_effects: bool,
) -> RecipeAttempt {
    let recipes = match load_runtime_recipes(home_dir) {
        Ok(recipes) => recipes,
        Err(e) => {
            // Ein defektes Rezept darf den Agenten nicht blockieren, aber auch
            // nicht still verschwinden: Diagnose ins Journal, Routing läuft weiter.
            eprintln!("talents.d: {e}");
            return RecipeAttempt::NoMatch;
        }
    };
    for recipe in &recipes {
        let zone = match parse_zone(&recipe.zone) {
            Ok(zone) => zone,
            Err(_) => continue,
        };
        if !matches!(
            zone,
            SafetyZone::GreenInstant | SafetyZone::YellowBundledDiff
        ) {
            continue;
        }
        if !allow_side_effects && !recipe.read_only {
            continue;
        }
        // Fragen erreichen ausschließlich reine Lese-Talente - ein Schreib-Talent
        // mit allow_question wäre eine stille Seiteneffekt-Falle.
        if is_question && (!recipe.allow_question || !recipe.read_only) {
            continue;
        }
        let Some(m) = match_recipe(std::slice::from_ref(recipe), query) else {
            continue;
        };
        let title = recipe.title(&crate::i18n::locale_language());
        let outcome = |output| RecipeOutcome {
            recipe_id: recipe.id.clone(),
            title: title.clone(),
            output,
        };
        if zone == SafetyZone::YellowBundledDiff {
            if take_confirm(home_dir, &recipe.id) {
                crate::harness::stage::report(home_dir, 2, "TALENT-RECIPE RUNNING…");
                return RecipeAttempt::Done(
                    execute_recipe_inner(recipe, m.value.as_deref(), true).map(outcome),
                );
            }
            issue_confirm(home_dir, &recipe.id);
            return RecipeAttempt::NeedsConfirmation {
                recipe_id: recipe.id.clone(),
                title,
            };
        }
        crate::harness::stage::report(home_dir, 2, "TALENT-RECIPE RUNNING…");
        return RecipeAttempt::Done(execute_recipe(recipe, m.value.as_deref()).map(outcome));
    }
    RecipeAttempt::NoMatch
}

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
        &rest[..end]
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
                if let Some(m) = match_pattern_rest(recipe, pattern, &q[rest_start..]) {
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
fn sanitize_value(value: &str) -> Result<String, String> {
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

/// Löst das Programm auf: absoluter Pfad, bekannte Bin-Verzeichnisse oder PATH.
pub fn resolve_program(program: &str) -> Option<PathBuf> {
    let p = Path::new(program);
    if p.is_absolute() {
        return p.exists().then(|| p.to_path_buf());
    }
    if let Some(found) = BIN_DIRS
        .iter()
        .map(|dir| Path::new(dir).join(program))
        .find(|candidate| candidate.exists())
    {
        return Some(found);
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

/// Führt ein Rezept aus - mit Zone, Wert-Whitelist und Timeout.
pub fn execute_recipe(recipe: &TalentRecipe, value: Option<&str>) -> Result<String, String> {
    execute_recipe_inner(recipe, value, false)
}

/// Wie [`execute_recipe`], aber mit bereits erteilter Bestätigung für Zone Gelb.
/// Rot und Schwarz bleiben auch bestätigt verboten.
fn execute_recipe_inner(
    recipe: &TalentRecipe,
    value: Option<&str>,
    confirmed: bool,
) -> Result<String, String> {
    validate_recipe(recipe)?;
    let zone = parse_zone(&recipe.zone)?;
    let allowed = matches!(zone, SafetyZone::GreenInstant)
        || (confirmed && matches!(zone, SafetyZone::YellowBundledDiff));
    if !allowed {
        return Err(format!(
            "Rezept '{}' ist Zone {}: das braucht deine Bestätigung, ich führe es nicht heimlich aus.",
            recipe.id,
            recipe.zone
        ));
    }

    let needs_value = recipe.args.iter().any(|a| a.contains("{value}"));
    let value = match (needs_value, value) {
        (true, Some(v)) => Some(sanitize_value(v)?),
        (true, None) => return Err(format!("Rezept '{}' braucht einen Wert", recipe.id)),
        (false, _) => None,
    };

    let program = resolve_program(&recipe.program)
        .ok_or_else(|| format!("Programm '{}' nicht gefunden", recipe.program))?;
    let args: Vec<String> = recipe
        .args
        .iter()
        .map(|a| match &value {
            Some(v) => a.replace("{value}", v),
            None => a.clone(),
        })
        .collect();

    let mut child = Command::new(&program)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {e}", program.display()))?;

    // Ausgabe parallel leeren: sonst blockiert ein voller Pipe-Puffer (64 KB)
    // den Prozess, und das Zeitlimit würde einen gesunden Prozess fälschlich töten.
    fn read_stream<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<Vec<u8>> {
        thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut buf);
            }
            buf
        })
    }
    let stdout_reader = read_stream(child.stdout.take());
    let stderr_reader = read_stream(child.stderr.take());

    let deadline = Instant::now() + Duration::from_millis(recipe.timeout_ms);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "Rezept '{}' hat das Zeitlimit überschritten",
                        recipe.id
                    ));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(format!("Prozess-Fehler: {e}")),
        }
    }

    let status = child.wait().map_err(|e| format!("Prozess-Fehler: {e}"))?;
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    let stdout = String::from_utf8_lossy(&stdout);
    let stderr = String::from_utf8_lossy(&stderr);
    if !status.success() {
        return Err(format!(
            "Rezept '{}' fehlgeschlagen ({}): {}",
            recipe.id,
            status,
            stderr.trim()
        ));
    }
    let text = if stdout.trim().is_empty() {
        stderr
    } else {
        stdout
    };
    let mut result = text.trim().to_string();
    if result.len() > MAX_OUTPUT {
        result.truncate(MAX_OUTPUT);
        result.push('…');
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(zone: &str) -> TalentRecipe {
        TalentRecipe {
            id: "test.echo".to_string(),
            title_de: "Test Echo".to_string(),
            titles: std::collections::BTreeMap::new(),
            anchor: "gibt einen Wert zurück".to_string(),
            zone: zone.to_string(),
            read_only: true,
            allow_question: false,
            program: "printf".to_string(),
            args: vec!["%s".to_string(), "{value}".to_string()],
            patterns: vec![RecipePattern {
                before: "echo ".to_string(),
                after: String::new(),
                lang: None,
            }],
            timeout_ms: 2000,
        }
    }

    #[test]
    fn validates_ids_zones_and_duplicates() {
        let mut r = recipe("green");
        assert!(validate_recipe(&r).is_ok());

        r.id = "Test Echo!".to_string();
        assert!(validate_recipe(&r).is_err());

        r.id = "test.echo".to_string();
        r.zone = "lila".to_string();
        assert!(validate_recipe(&r).is_err());
    }

    #[test]
    fn loads_recipes_from_dir_and_rejects_duplicates() {
        let dir = std::env::temp_dir().join(format!("talents-d-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("a.json"),
            serde_json::to_string(&recipe("green")).unwrap(),
        )
        .unwrap();
        let loaded = load_recipes(&dir).unwrap();
        assert_eq!(loaded.len(), 1);

        fs::write(
            dir.join("b.json"),
            serde_json::to_string(&recipe("green")).unwrap(),
        )
        .unwrap();
        let err = load_recipes(&dir).unwrap_err();
        assert!(err.contains("Doppelte Rezept-ID"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn matches_structured_patterns_only() {
        let r = recipe("green");
        let m = match_recipe(std::slice::from_ref(&r), "echo hallo").unwrap();
        assert_eq!(m.value.as_deref(), Some("hallo"));
        assert!(match_recipe(&[r], "ganz anderer satz").is_none());
    }

    #[test]
    fn refuses_non_green_zones_instead_of_running() {
        let err = execute_recipe(&recipe("red"), Some("x")).unwrap_err();
        assert!(err.contains("Bestätigung"), "{err}");
    }

    #[test]
    fn rejects_dangerous_values() {
        let r = recipe("green");
        for bad in ["a; rm -rf /", "a|b", "$(whoami)", "-rf", "a`b`"] {
            let err = execute_recipe(&r, Some(bad)).unwrap_err();
            assert!(
                err.contains("unerlaubte") || err.contains("'-'"),
                "{bad}: {err}"
            );
        }
    }

    #[test]
    fn executes_a_green_recipe() {
        let r = recipe("green");
        if resolve_program("printf").is_none() {
            return; // Umgebung ohne printf: Test überspringen statt falsch fehlschlagen
        }
        let out = execute_recipe(&r, Some("hallo welt")).unwrap();
        assert_eq!(out, "hallo welt");
    }

    #[test]
    fn shipped_recipes_are_valid() {
        // Die echte Talent-Bibliothek im Repo muss jederzeit ladbar und auflösbar sein.
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let recipes =
            load_recipes(&recipes_dir(&repo)).expect("talents.d enthält ungültige Rezepte");
        assert!(
            recipes.len() >= 6,
            "erwartet mind. 6 Rezepte, gefunden {}",
            recipes.len()
        );
        for r in &recipes {
            assert!(
                resolve_program(&r.program).is_some(),
                "{}: Programm '{}' nicht auflösbar",
                r.id,
                r.program
            );
        }

        // Mehrsprachigkeit ist Daten, nicht Code: dieselbe Fähigkeit in beliebigen Sprachen.
        let wifi = recipes.iter().find(|r| r.id == "net.wifi_off").unwrap();
        for lang in ["de", "en", "ru", "fr", "es"] {
            assert!(
                wifi.patterns
                    .iter()
                    .any(|p| p.lang.as_deref() == Some(lang)),
                "net.wifi_off hat kein Muster für {lang}"
            );
        }
        for q in [
            "turn off wifi",
            "wlan aus",
            "выключи wifi",
            "coupe le wifi",
            "apaga el wifi",
        ] {
            assert_eq!(
                match_recipe(&recipes, q).unwrap().recipe_id,
                "net.wifi_off",
                "{q}"
            );
        }
    }

    #[test]
    fn shipped_patterns_are_unambiguous() {
        // Die Bibliothek wächst als Daten - gleiche Muster in zwei Rezepten
        // würden still das erste gewinnen lassen. Das ist ein Fehler, kein Zufall.
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let recipes = load_recipes(&recipes_dir(&repo)).unwrap();
        let mut seen: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        for r in &recipes {
            for p in &r.patterns {
                let key = p.before.to_lowercase();
                if let Some(prev) = seen.insert(key.clone(), r.id.clone()) {
                    assert_eq!(prev, r.id, "Muster '{key}' doppelt: {prev} vs {}", r.id);
                }
            }
        }
    }

    fn action_recipe(zone: &str) -> TalentRecipe {
        let mut r = recipe(zone);
        r.args = vec!["next".to_string()];
        r.patterns = vec![RecipePattern {
            before: "wlan aus".to_string(),
            after: String::new(),
            lang: None,
        }];
        r
    }

    #[test]
    fn action_patterns_require_word_boundaries() {
        let r = action_recipe("green");
        assert!(match_recipe(std::slice::from_ref(&r), "wlan aus").is_some());
        assert!(match_recipe(std::slice::from_ref(&r), "schalte wlan aus bitte").is_some());
        // "wlan aus" darf nicht in "wlan ausgang" oder "wlan auslassen" treffen.
        assert!(match_recipe(std::slice::from_ref(&r), "wlan ausgang").is_none());
        assert!(match_recipe(std::slice::from_ref(&r), "wlan auslassen").is_none());
        // Aber eine spätere echte Fundstelle im selben Satz zählt.
        assert!(match_recipe(std::slice::from_ref(&r), "wlan ausgang dann wlan aus").is_some());
    }

    #[test]
    fn user_recipes_override_system_recipes() {
        let base = std::env::temp_dir().join(format!("talents-prio-{}", std::process::id()));
        let sys = base.join("system");
        let user = base.join("user");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&sys).unwrap();
        fs::create_dir_all(&user).unwrap();
        fs::write(
            sys.join("a.json"),
            serde_json::to_string(&recipe("green")).unwrap(),
        )
        .unwrap();
        let mut custom = recipe("green");
        custom.title_de = "Nutzer-Version".to_string();
        fs::write(user.join("a.json"), serde_json::to_string(&custom).unwrap()).unwrap();

        let loaded = load_recipes_from_dirs(&[user, sys]).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].title_de, "Nutzer-Version");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn questions_only_reach_question_capable_recipes() {
        let home = std::env::temp_dir().join(format!("talents-q-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let dir = home.join(".config/balonix/talents.d");
        fs::create_dir_all(&dir).unwrap();
        let mut side_effect = recipe("green");
        side_effect.read_only = false;
        fs::write(
            dir.join("a.json"),
            serde_json::to_string(&side_effect).unwrap(),
        )
        .unwrap();

        let home = home.to_str().unwrap();
        // Frage -> Schreib-Talent schweigt; Auftrag -> Talent läuft.
        assert!(matches!(
            try_execute(home, "echo hallo?", true, true),
            RecipeAttempt::NoMatch
        ));
        assert!(matches!(
            try_execute(home, "echo hallo", false, true),
            RecipeAttempt::Done(_)
        ));

        let mut answering = recipe("green");
        answering.id = "test.echo2".to_string();
        answering.allow_question = true;
        answering.patterns[0].before = "echo2 ".to_string();
        fs::write(
            dir.join("b.json"),
            serde_json::to_string(&answering).unwrap(),
        )
        .unwrap();
        assert!(matches!(
            try_execute(home, "echo2 hallo?", true, true),
            RecipeAttempt::Done(_)
        ));

        // Read-Only-Modus: Lese-Talent antwortet weiter, Schreib-Talent nicht.
        assert!(matches!(
            try_execute(home, "echo hallo", false, false),
            RecipeAttempt::NoMatch
        ));
        assert!(matches!(
            try_execute(home, "echo2 hallo", false, false),
            RecipeAttempt::Done(_)
        ));
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn yellow_needs_repetition_and_red_never_runs() {
        let home = std::env::temp_dir().join(format!("talents-y-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let dir = home.join(".config/balonix/talents.d");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("a.json"),
            serde_json::to_string(&recipe("yellow")).unwrap(),
        )
        .unwrap();
        let mut red = recipe("red");
        red.id = "test.red".to_string();
        red.patterns[0].before = "mach rot ".to_string();
        fs::write(dir.join("b.json"), serde_json::to_string(&red).unwrap()).unwrap();

        let home = home.to_str().unwrap();
        // Erster Auftrag: nur Bestätigungs-Hinweis, keine Ausführung.
        assert!(matches!(
            try_execute(home, "echo hallo", false, true),
            RecipeAttempt::NeedsConfirmation { .. }
        ));
        // Zweiter identischer Auftrag innerhalb von 60 s: ausgeführt.
        assert!(matches!(
            try_execute(home, "echo hallo", false, true),
            RecipeAttempt::Done(Ok(_))
        ));
        // Einmal-Token: der dritte Auftrag braucht wieder Bestätigung.
        assert!(matches!(
            try_execute(home, "echo hallo", false, true),
            RecipeAttempt::NeedsConfirmation { .. }
        ));
        // Abgelaufenes Token zählt nicht.
        let state = Path::new(home).join(".local/share/balonix/state");
        fs::create_dir_all(&state).unwrap();
        fs::write(
            state.join("pending_recipe_confirm.json"),
            r#"{"recipe_id":"test.echo","expires_epoch":1}"#,
        )
        .unwrap();
        assert!(matches!(
            try_execute(home, "echo hallo", false, true),
            RecipeAttempt::NeedsConfirmation { .. }
        ));
        // Rot wird nie ausgeführt - auch nicht mit Token.
        assert!(matches!(
            try_execute(home, "mach rot hallo", false, true),
            RecipeAttempt::NoMatch
        ));
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn titles_are_localized_with_german_fallback() {
        let mut r = recipe("green");
        r.titles
            .insert("en".to_string(), "Test Echo (EN)".to_string());
        assert_eq!(r.title("en"), "Test Echo (EN)");
        assert_eq!(r.title("de"), "Test Echo");
        // Unbekannte Sprache -> Deutsch, nie ein leerer Titel.
        assert_eq!(r.title("xx"), "Test Echo");
        assert_eq!(r.title(""), "Test Echo");
    }

    #[test]
    fn questions_never_reach_side_effect_recipes_even_with_allow_question() {
        let home = std::env::temp_dir().join(format!("talents-q2-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let dir = home.join(".config/balonix/talents.d");
        fs::create_dir_all(&dir).unwrap();
        let mut r = recipe("green");
        r.read_only = false;
        r.allow_question = true;
        fs::write(dir.join("a.json"), serde_json::to_string(&r).unwrap()).unwrap();
        assert!(matches!(
            try_execute(home.to_str().unwrap(), "echo hallo?", true, true),
            RecipeAttempt::NoMatch
        ));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn catalog_lists_runtime_recipes_with_zones() {
        let home = std::env::temp_dir().join(format!("talents-cat-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let dir = home.join(".config/balonix/talents.d");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("a.json"),
            serde_json::to_string(&recipe("green")).unwrap(),
        )
        .unwrap();
        let cat = catalog_descriptors(home.to_str().unwrap());
        // Die System-Bibliothek (/etc/balonix) kann weitere Rezepte liefern -
        // geprüft wird deshalb gezielt der eigene Eintrag, nicht die Gesamtzahl.
        let entry = cat
            .iter()
            .find(|d| d.id == "recipe:test.echo")
            .expect("eigenes Rezept fehlt im Katalog");
        assert_eq!(entry.safety_zone, SafetyZone::GreenInstant);
        assert!(entry.tool_signatures.is_empty());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn drains_large_output_without_false_timeout() {
        if resolve_program("head").is_none() {
            return; // Umgebung ohne head: Test überspringen statt falsch fehlschlagen
        }
        let mut r = recipe("green");
        r.program = "head".to_string();
        r.args = vec![
            "-c".to_string(),
            "200000".to_string(),
            "/dev/zero".to_string(),
        ];
        r.patterns = vec![RecipePattern {
            before: "viel ausgabe".to_string(),
            after: String::new(),
            lang: None,
        }];
        let out = execute_recipe(&r, None).unwrap();
        assert!(out.len() <= MAX_OUTPUT + '…'.len_utf8());
    }

    #[test]
    fn kills_runaway_recipe_on_timeout() {
        if resolve_program("sleep").is_none() {
            return; // Umgebung ohne sleep: Test überspringen statt falsch fehlschlagen
        }
        let mut r = recipe("green");
        r.program = "sleep".to_string();
        r.args = vec!["5".to_string()];
        r.timeout_ms = 100;
        let err = execute_recipe(&r, None).unwrap_err();
        assert!(err.contains("Zeitlimit"), "{err}");
    }
}
