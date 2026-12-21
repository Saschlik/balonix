//! Werkzeug-Schleife: das Modell entscheidet, welche Belege es braucht.
//!
//! Die Kaskade gab dem Modell genau einen Schuss. Danach entschied Code, ob der
//! Auszug passt (Wortüberlappung), ob die Frage mehrere Gegenstände nennt
//! (Konjunktionsliste) und ab welcher Länge eine Antwort zählt (40 Zeichen).
//! Drei Gitter für drei Fragen, die das Modell selbst beantworten kann, weil es
//! den Text vor sich hat: *Wen nennt diese Frage? Habe ich den schon? Reicht
//! das?*
//!
//! Drei Schritte, jeder mit genau einer Aufgabe:
//!
//! 1. **Planen** — welche Gegenstände nennt die Frage? (`PLAN_TASK`)
//! 2. **Holen** — für jeden Gegenstand ein Auszug, wiederholen bis nichts fehlt
//! 3. **Antworten** — aus den Auszügen formulieren (`ANSWER_TASK`)
//!
//! Die Trennung ist der Punkt: Prüfen und Antworten in einem Aufruf überfordert
//! ein 2B-Modell. Es antwortet dann, statt die Lücke zu benennen — gemessen bei
//! „Karsten und Carsten": der zweite wurde nicht angefordert, sondern als
//! „nicht vorhanden" behauptet.
//!
//! **Nur Lese-Werkzeuge.** Eine Aktion mit Nebenwirkung (Audio, Fenster,
//! Installieren) darf nicht in einer Schleife stehen: Sie würde bei jeder Runde
//! erneut ausgeführt. Solche Aktionen bleiben beim einmaligen Dispatch.

use crate::harness::layer2_runtime::ComputeRuntimeManager;
use crate::harness::layer4_scheduler::helpers::parse_action_tags;
use crate::harness::layer4_scheduler::types::SourceRef;
use crate::harness::layer6_talents::TalentRegistry;
use crate::harness::layer7_memory::MemoryStore;

/// Wie viele Auszüge eine Frage belegen dürfen.
///
/// Ein Vergleich über zwei Rechtsgebiete braucht drei (GmbH, Grundrechte,
/// juristische Person). Mehr als vier Gegenstände nennt keine Frage, die noch
/// eine Antwort erwartet.
const MAX_SOURCES: usize = 4;

/// Wie oft nachgefordert werden darf, wenn der Plan weitere Gegenstände ergibt.
const MAX_ROUNDS: usize = 3;

/// Aufgabe 1: Wen nennt die Frage?
///
/// Die Beispiele zeigen die Grenze zwischen Gegenstand und Kategorie, ohne ein
/// Substantiv zu nennen, das als Suchbegriff zurückkommen könnte (ADR-0015 R1:
/// keine Wortlisten — hier eine Aufgabe, die das Modell interpretiert).
const PLAN_TASK: &str = "\
Aus der Frage werden die Gegenstände bestimmt, die eine Enzyklopädie erklären kann.

Für jeden Gegenstand eine Zeile: [ACTION:wiki <gegenstand>]
Nur Personen, Unternehmen, Orte, Werke und Ereignisse — keine Kategorien, keine Fragewörter.
Nennt die Frage mehrere, steht jede in einer eigenen Zeile.
Nennt sie keinen, antworte mit: KEINER
";

/// Aufgabe 3: Antworten, ohne zu erfinden.
const ANSWER_TASK: &str = "\
Beantworte die Frage mit den Auszügen als Faktenquelle.

- Fakten aus den Auszügen gelten.
- Reicht ein Auszug nicht, ergänze aus deinem Wissen — ohne zu erwähnen, was fehlt.
- Erfinde keine Fakten. Höchstens 120 Wörter. Antworte in der Sprache der Frage.
";

/// Ergebnis einer Schleife: Antwort, Belege und wie viele Runden nötig waren.
pub struct LoopAnswer {
    pub text: String,
    pub sources: Vec<SourceRef>,
    pub rounds: usize,
}

/// Beantwortet `query`, indem es selbst plant, welche Auszüge nötig sind.
///
/// `hint` ist der Gegenstand, den die Werkzeugwahl des Routers vorschlug. Er
/// wird mitgeplant, aber nicht blind übernommen: Bei „Vergleiche GmbH mit dem
/// Grundgesetz" wählte der Router „RB Leipzig" — ein Auszug, der die Frage nicht
/// berührt. Deshalb plant das Modell selbst und der Hinweis ist nur ein Start-
/// punkt, den der Plan verwerfen darf.
///
/// `None`, wenn kein Auszug belegt werden kann — dann war der Aufruf geraten.
pub fn encyclopedia_loop(home_dir: &str, query: &str, hint: &str) -> Option<LoopAnswer> {
    let store = MemoryStore::new(home_dir);
    let cfg = store.load_config();
    let runtime = ComputeRuntimeManager::new(cfg.compute_endpoint.clone());
    let (host, port) = runtime.resolve_worker_target();
    if !ComputeRuntimeManager::is_tcp_reachable(&host, port, 150) {
        return None;
    }

    let mut blocks: Vec<String> = Vec::new();
    let mut sources: Vec<SourceRef> = Vec::new();
    let mut fetched: Vec<String> = Vec::new();
    let mut rounds = 0usize;

    let mut queue = plan_subjects(&runtime, home_dir, query, hint);
    if queue.is_empty() {
        return None;
    }

    while !queue.is_empty() && sources.len() < MAX_SOURCES && rounds < MAX_ROUNDS {
        rounds += 1;

        for term in queue.drain(..) {
            if sources.len() >= MAX_SOURCES {
                break;
            }
            // Ein Begriff, der schon geholt wurde, wird nicht erneut geholt.
            // Ohne diese Sperre fordert der Plan denselben Artikel in jeder
            // Runde an und die Schleife dreht sich leer.
            if term.is_empty() || fetched.iter().any(|t| t.eq_ignore_ascii_case(&term)) {
                continue;
            }
            fetched.push(term.clone());

            let Ok(answer) = TalentRegistry::execute_wikipedia_knowledge(home_dir, &term) else {
                continue;
            };
            let Some(source) = answer.source else {
                continue;
            };
            blocks.push(answer.text);
            sources.push(source);
        }

        // Kein einziger Auszug: Weitere Runden würden nur weitere geratene
        // Begriffe nachladen.
        if blocks.is_empty() {
            return None;
        }

        // Nachfragen, ob der Plan noch Gegenstände offen hat. Die Frage nennt
        // die schon belegten, damit das Modell nicht denselben erneut anfordert.
        let prompt = format!(
            "Frage: {}\n\nBereits belegt: {}\n\nFehlt ein Gegenstand aus der Frage?",
            query.trim(),
            fetched.join(", ")
        );
        let Ok(raw) = runtime.invoke_on_demand_llm(home_dir, PLAN_TASK, &prompt, 120) else {
            break;
        };
        let next_queue: Vec<String> = parse_action_tags(&raw)
            .iter()
            .filter_map(|(cmd, _)| wiki_term(cmd))
            .collect();
        if next_queue.is_empty() {
            break;
        }
        queue = next_queue;
    }

    if blocks.is_empty() {
        return None;
    }

    // Antwort aus allen Auszügen. Schlägt der Aufruf fehl, bleiben die Auszüge
    // stehen — sie sind belegt und besser als nichts, nur nicht formuliert.
    let prompt = format!(
        "Frage: {}\n\nAuszüge:\n{}",
        query.trim(),
        blocks.join("\n\n---\n\n")
    );
    let text = match runtime.invoke_on_demand_llm(home_dir, ANSWER_TASK, &prompt, 600) {
        Ok(answer) if answer.trim().chars().count() > 20 => answer.trim().to_string(),
        _ => blocks.join("\n\n"),
    };

    Some(LoopAnswer {
        text,
        sources,
        rounds,
    })
}

/// Schritt 1: Welche Gegenstände nennt die Frage?
///
/// Der Hinweis der Werkzeugwahl steht am Anfang, damit er nicht verloren geht,
/// wenn das Modell ihn für richtig hält. Er darf ihn aber verwerfen — und das
/// ist der Grund, warum er nicht einfach geholt wird.
fn plan_subjects(
    runtime: &ComputeRuntimeManager,
    home_dir: &str,
    query: &str,
    hint: &str,
) -> Vec<String> {
    // Der Hinweis steht **nicht** im Prompt. Sonst übernimmt das Modell den
    // Fehler der Werkzeugwahl und plant ihn mit — gemessen bei „Vergleiche GmbH
    // mit dem Grundgesetz": der Router schlug „RB Leipzig" vor, und der Plan
    // holte RB Leipzig plus Grundgesetz, aber keine GmbH. Der Hinweis ist nur
    // Rückfall, wenn der Plan gar nichts findet.
    let prompt = format!("Frage: {}", query.trim());

    let Ok(raw) = runtime.invoke_on_demand_llm(home_dir, PLAN_TASK, &prompt, 120) else {
        return if hint.trim().is_empty() {
            Vec::new()
        } else {
            vec![hint.trim().to_string()]
        };
    };

    let planned: Vec<String> = parse_action_tags(&raw)
        .iter()
        .filter_map(|(cmd, _)| wiki_term(cmd))
        .collect();

    if planned.is_empty() && !hint.trim().is_empty() {
        return vec![hint.trim().to_string()];
    }
    planned
}

/// `[ACTION:wiki X]` → `X`. Nur Wikipedia ist hier ein Lese-Werkzeug.
fn wiki_term(cmd: &str) -> Option<String> {
    let c = cmd.trim();
    c.strip_prefix("wiki ")
        .or_else(|| c.strip_prefix("wikipedia "))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}
