//! Sichere Ausführung, Bestätigungs-Tokens & Programmauflösung für `TalentRecipe`.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::parse::{match_recipe, sanitize_value};
use super::{
    load_runtime_recipes, parse_zone, validate_recipe, RecipeAttempt, RecipeOutcome, TalentRecipe,
    MAX_OUTPUT,
};
use crate::harness::layer5_safety::SafetyZone;

const BIN_DIRS: &[&str] = &[
    "/run/current-system/sw/bin",
    "/run/wrappers/bin",
    "/usr/local/bin",
    "/usr/bin",
    "/bin",
];

const CONFIRM_TTL_SECS: u64 = 60;
static CONFIRM_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn confirm_path(home_dir: &str) -> PathBuf {
    Path::new(home_dir).join(".local/share/balonix/state/pending_recipe_confirm.json")
}

fn epoch_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Merkt sich eine offene Bestätigung für genau ein Rezept (60 s), atomar & `0600`.
fn issue_confirm(home_dir: &str, recipe_id: &str) {
    let path = confirm_path(home_dir);
    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let payload = serde_json::json!({
        "recipe_id": recipe_id,
        "expires_epoch": epoch_now() + CONFIRM_TTL_SECS,
    });
    let seq = CONFIRM_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(
        ".pending_recipe_confirm.{}.{}.tmp",
        std::process::id(),
        seq
    ));
    let Ok(mut file) = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
    else {
        return;
    };
    if file.write_all(payload.to_string().as_bytes()).is_ok() && file.sync_all().is_ok() {
        drop(file);
        if fs::rename(&tmp, &path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    } else {
        drop(file);
        let _ = fs::remove_file(&tmp);
    }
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

/// Kürzt UTF-8-Text ohne Panic an einer gültigen Zeichen-Grenze.
pub(super) fn truncate_utf8_with_ellipsis(text: &str, max_bytes: usize) -> String {
    let trimmed = text.trim();
    if trimmed.len() <= max_bytes {
        return trimmed.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = trimmed[..end].to_string();
    out.push('…');
    out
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
    Ok(truncate_utf8_with_ellipsis(&text, MAX_OUTPUT))
}
