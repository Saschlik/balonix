//! Enzyklopädie-Kaskade: Frage → Suchbegriff → belegter Artikel.
//!
//! Mehrere Stellen im Router brauchen denselben Ablauf (semantische Vorwahl,
//! Lese-Talent ohne Beleg, Ankündigung ohne Handlung). Einmal hier statt
//! mehrfach in `route.rs` — sonst wächst die größte Datei mit jedem neuen Fall
//! (R-01/R-11 in `docs/engineering-rules.md`).
//!
//! **Keine Wortlisten** (ADR-0015 R1). Tippfehler, Füllwörter und Mischsprache
//! sind eine offene Klasse: Bei einem vierbuchstabigen Wort gibt es 26⁴
//! Schreibweisen, in einem Satz potenziert sich das. Aufzählen ist keine
//! Lösung, sondern eine Illusion. Die Grenze zwischen „Frage nach einem
//! Gegenstand" und einer Äußerung ohne Gegenstand zeigen Beispiele — Grammatik,
//! nicht Vokabular.

use std::time::Instant;

use crate::harness::layer2_runtime::ComputeRuntimeManager;
use crate::harness::layer4_scheduler::helpers::finalize_response;
use crate::harness::layer4_scheduler::types::HarnessRouteResponse;
use crate::harness::layer6_talents::TalentRegistry;

/// Aufgabenstellung für die Extraktion.
///
/// Die Beispiele enthalten bewusst **kein** Substantiv, das als Suchbegriff
/// zurückkommen könnte. Nennt die Aufgabe eine Kategorie, wiederholt das Modell
/// gern deren Namen — und findet dann einen Artikel über die Kategorie statt
/// über den Gegenstand. Die Beispiele zeigen die Grenze, statt sie zu benennen.
const EXTRACT_TASK: &str = "\
Aus der Frage wird der Name des Gegenstands bestimmt, über den eine Enzyklopädie Auskunft geben könnte.

Beispiele:
Frage: wer war ada lovelace → ada lovelace
Frage: wem gehört paypal → paypal
Frage: wann wurde rom gegründet → rom
Frage: wem gehört die marke mit dem apfel → apple
Frage: danke dir → KEINER
Frage: wie geht es dir → KEINER
Frage: suche meine rechnung → KEINER
Frage: wie funktioniert ein verbrennungsmotor → KEINER

Antworte mit genau einer Zeile: dem Namen (Person, Unternehmen, Ort, Werk, Ereignis) oder KEINER.
Keine Fragewörter, keine Anführungszeichen, keine Erklärung.

Frage: ";

/// Grenze, ab der ein Modellbegriff nicht mehr als Suchbegriff taugt.
const MAX_SUBJECT_CHARS: usize = 80;

/// Bestimmt den Suchbegriff für `query`. `None`, wenn kein Gegenstand genannt
/// ist — dann wird **nicht** geraten (ADR-0015 R3: unbekannt ⇒ eskalieren).
fn subject_of(runtime: &ComputeRuntimeManager, home_dir: &str, query: &str) -> Option<String> {
    let prompt = format!("{}{}", EXTRACT_TASK, query);
    let raw = runtime
        .invoke_on_demand_llm(home_dir, "", &prompt, 32)
        .ok()?;

    let subject = raw
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(|c: char| {
            matches!(
                c,
                '"' | '\'' | '«' | '»' | '„' | '“' | '.' | ':' | '*' | '-'
            )
        })
        .trim();

    if subject.is_empty()
        || subject.to_uppercase().contains("KEIN")
        || subject.chars().count() > MAX_SUBJECT_CHARS
    {
        return None;
    }

    // Selbstkonsistenz statt Schreibweisen-Filter: Stammt der Begriff
    // vollständig aus der Aufgabenstellung, hat das Modell die Aufgabe
    // wiederholt statt die Frage gelesen. Geprüft wird gegen den **eigenen
    // Prompt**, nicht gegen eine Liste von Nutzer-Schreibweisen — die Prüfung
    // wächst deshalb nicht mit dem Fehlerraum und verwirft keine Tippfehler.
    let instruction = EXTRACT_TASK.to_lowercase();
    let from_instruction = subject
        .split_whitespace()
        .filter(|w| w.chars().count() >= 4)
        .map(|w| w.to_lowercase())
        .all(|w| instruction.contains(&w));
    let has_anchor_word = subject.split_whitespace().any(|w| w.chars().count() >= 4);
    if has_anchor_word && from_instruction {
        return None;
    }

    Some(subject.to_string())
}

/// Sucht einen **belegten** Artikel. `None`, wenn kein Gegenstand genannt ist
/// oder Wikipedia nichts findet — dann bleibt die ursprüngliche Antwort stehen.
///
/// Der Artikel-Treffer ist die eigentliche Prüfung: Ein Modellbegriff, der ins
/// Leere führt, ersetzt nichts.
pub fn lookup(
    runtime: &ComputeRuntimeManager,
    home_dir: &str,
    query: &str,
) -> Option<(String, crate::harness::layer4_scheduler::types::SourceRef)> {
    let subject = subject_of(runtime, home_dir, query)?;
    let answer = TalentRegistry::execute_wikipedia_knowledge(home_dir, &subject).ok()?;
    let source = answer.source?;
    Some((answer.text, source))
}

/// Baut eine fertige Antwort aus einem Artikel — für Stellen, die `return`en.
/// `None`, wenn nichts belegt ist.
#[allow(clippy::too_many_arguments)]
pub fn answer(
    runtime: &ComputeRuntimeManager,
    home_dir: &str,
    query: &str,
    t0: Instant,
    stage: u8,
    stage_name: &str,
    show_telemetry: bool,
    has_undo: bool,
    focused_app_id: Option<String>,
) -> Option<HarnessRouteResponse> {
    let (text, source) = lookup(runtime, home_dir, query)?;
    // Handelt der Artikel nicht von der Frage, ersetzt er keine Antwort: Sonst
    // steht „IA-32" unter der Frage, wie virtueller Speicher funktioniert.
    if !is_source_relevant(query, &text) {
        return None;
    }
    let mut resp = finalize_response(
        t0,
        stage,
        stage_name,
        show_telemetry,
        "agent_response",
        text,
        Vec::new(),
        Vec::new(),
        None,
        None,
        has_undo,
        focused_app_id,
    );
    resp.sources = vec![source];
    Some(resp)
}

/// Prüft, ob der Auszug überhaupt von der Frage handelt.
///
/// Ein Wikipedia-Treffer ist nicht automatisch eine Antwort: „how does virtual
/// memory paging work" landet über die Volltextsuche bei „IA-32". Gibt `answer`
/// diesen Auszug aus, steht ein Thema unter einer Frage, die er nicht behandelt
/// — dann bleibt die Antwort lieber offen.
///
/// Die Prüfung ist eine Überlappung, keine Wortliste: Mindestens ein
/// Inhaltswort der Frage (ab vier Zeichen, damit „how/does/the" herausfallen)
/// muss im Auszug vorkommen.
pub fn is_source_relevant(query: &str, source_text: &str) -> bool {
    let src_low = source_text.to_lowercase();
    query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 4)
        .any(|w| src_low.contains(&w.to_lowercase()))
}
