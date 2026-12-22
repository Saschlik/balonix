//! Closed grammatical classes (ADR-0015 R2): question mood, negation polarity,
//! conditional/subjunctive/soft-refusal guards, and social chitchat.
//! Extracted from `layer4_intent.rs` (R-01).

/// Language-agnostic-ish question detection for the degraded path & fast-path guards.
///
/// Punctuation (`?`) is universal; the prefix/auxiliary tables cover closed grammatical
/// classes in DE/EN/RU.
pub fn looks_like_question(q_lower: &str) -> bool {
    let q = q_lower.trim();
    if q.ends_with('?') {
        return true;
    }
    const PREFIXES: &[&str] = &[
        // DE
        "warum ",
        "wieso ",
        "weshalb ",
        "wie ",
        "was ",
        "wer ",
        "wen ",
        "wem ",
        "wessen ",
        "wann ",
        "welche ",
        "welcher ",
        "welches ",
        "welchen ",
        "welchem ",
        "wo ",
        "woher ",
        "wohin ",
        "kannst du ",
        "kann man ",
        "ist es ",
        // EN
        "why ",
        "how ",
        "what ",
        "who ",
        "which ",
        "where ",
        "when ",
        "can you ",
        "is it ",
        // RU
        "почему ",
        "зачем ",
        "как ",
        "что ",
        "кто ",
        "какие ",
        "какой ",
        "какая ",
        "какое ",
        "какую ",
        "где ",
        "когда ",
        "сколько ",
        "можно ли ",
        "можешь ли ",
        "есть ли ",
    ];
    if PREFIXES.iter().any(|p| q.starts_with(p)) {
        return true;
    }
    const POLAR_AUX: &[&str] = &[
        "ist",
        "sind",
        "war",
        "waren",
        "hat",
        "haben",
        "läuft",
        "laufen",
        "gibt",
        "bleibt",
        "kann",
        "können",
        "darf",
        "dürfen",
        "muss",
        "müssen",
        "soll",
        "sollen",
        "wird",
        "werden",
        "is",
        "are",
        "was",
        "were",
        "has",
        "have",
        "does",
        "did",
        "do",
        "can",
        "could",
        "would",
        "should",
        "will",
        "можно",
        "есть",
    ];
    let words: Vec<&str> = q
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''))
        .filter(|w| !w.is_empty())
        .collect();
    if words.len() >= 2 && POLAR_AUX.contains(&words[0]) {
        return true;
    }
    // Russian yes/no interrogative clitic "ли" after the focused word.
    words.len() >= 2 && words[1..].contains(&"ли")
}

/// Closed grammatical class (ADR-0015 R2): detects conditional/subjunctive/hypothetical
/// clauses, uncertain deferral, and polite soft-refusals ("leave it alone / as is").
/// Such utterances must escalate to reasoning rather than triggering immediate OS mutations.
pub fn contains_conditional_or_soft_refusal(query: &str) -> bool {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|raw| {
            raw.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
                .to_lowercase()
        })
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return false;
    }
    const CONDITIONAL_OR_HEDGE: &[&str] = &[
        // DE
        "wenn",
        "falls",
        "sofern",
        "würde",
        "wuerde",
        "würden",
        "wuerden",
        "könnte",
        "koennte",
        "könnten",
        "koennten",
        "sollte",
        "sollten",
        "vielleicht",
        "eventuell",
        "irgendwann",
        "später",
        "spaeter",
        "unverändert",
        "unveraendert",
        "aber",
        "jedoch",
        // EN
        "if",
        "unless",
        "whenever",
        "would",
        "could",
        "might",
        "maybe",
        "perhaps",
        "possibly",
        "later",
        "suppose",
        "unchanged",
        "but",
        "however",
        // RU
        "если",
        "бы",
        "может",
        "возможно",
        "позже",
        "вдруг",
        "но",
        "однако",
    ];
    if tokens
        .iter()
        .any(|t| CONDITIONAL_OR_HEDGE.contains(&t.as_str()))
    {
        return true;
    }
    let has = |w: &str| tokens.iter().any(|t| t == w);
    // Closed soft-refusal constructions ("lass ... in ruhe / bleiben / so wie es ist",
    // "leave ... alone / as is", "keep ... as is", "оставь ... в покое / как есть").
    let de_refusal = (has("lass") || has("lasse") || has("lassen"))
        && (has("ruhe") || has("bleiben") || (has("so") && has("wie") && has("ist")));
    let en_refusal = (has("leave") && (has("alone") || (has("as") && has("is"))))
        || (has("keep") && has("as") && has("is"));
    let ru_refusal = has("оставь") && (has("покое") || (has("как") && has("есть")));
    de_refusal || en_refusal || ru_refusal
}

/// Closed grammatical polarity class (ADR-0015 R2): detects negation/prohibition
/// tokens on word boundaries so negated commands are never auto-executed in Stage 1.
pub fn contains_negation_polarity(query: &str) -> bool {
    const POLARITY_TOKENS: &[&str] = &[
        "nicht", "kein", "keine", "keinen", "keiner", "keines", "keinem", "ohne", "niemals", "nie",
        "not", "dont", "don't", "never", "without", "no", "не", "нет", "без",
    ];
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|raw| {
            raw.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
                .to_lowercase()
        })
        .collect();
    // Feste Modus-Eigennamen ("nicht stören", "do not disturb") enthalten das Token
    // "nicht"/"not" lexikalisch als Teil des Namens, nicht als Satzverneinung.
    // Nur diese exakten aufeinanderfolgenden Sequenzen überspringen; jedes weitere
    // Negationswort (z. B. "mach nicht stören nicht an") greift weiterhin als Verneinung.
    let mut filtered: Vec<&str> = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        let t0 = tokens[i].as_str();
        let t1 = tokens.get(i + 1).map(String::as_str);
        let t2 = tokens.get(i + 2).map(String::as_str);
        if t0 == "nicht" && matches!(t1, Some("stören" | "stoeren")) {
            i += 2;
            continue;
        }
        if t0 == "do" && t1 == Some("not") && t2 == Some("disturb") {
            i += 3;
            continue;
        }
        filtered.push(t0);
        i += 1;
    }
    if filtered.iter().any(|t| POLARITY_TOKENS.contains(t)) {
        return true;
    }
    // Geschlossene Wendung "lass ... sein" (z. B. "lass den secret scan sein").
    // Ein bloßes Token "sein" wäre zu breit: "ich will, dass die Lautstärke 50 sein soll".
    filtered.contains(&"lass") && filtered.contains(&"sein")
}

pub fn is_chitchat(q_lower: &str) -> bool {
    const WORDS: &[&str] = &[
        "danke",
        "dankeschön",
        "ok",
        "okay",
        "hallo",
        "hi",
        "hey",
        "guten morgen",
        "moin",
        "tschüss",
        "bye",
        "thanks",
        "thank you",
        "hello",
        "good morning",
        "good night",
        "спасибо",
        "привет",
        "пока",
        "доброе утро",
    ];
    let trimmed = q_lower.trim_matches(|c: char| !c.is_alphanumeric());
    WORDS.contains(&trimmed)
}

/// Deterministic zero-LLM response for pure social greetings/acknowledgements.
pub fn chitchat_reply(query: &str) -> String {
    let low = query.trim().to_lowercase();
    let trimmed = low.trim_matches(|c: char| !c.is_alphanumeric());
    if trimmed
        .chars()
        .any(|c| matches!(c, '\u{0400}'..='\u{04FF}'))
    {
        if trimmed == "спасибо" {
            return "Пожалуйста! Если что-то понадобится — я здесь.".to_string();
        }
        return "Привет! Чем помочь с системой или файлами?".to_string();
    }
    if matches!(trimmed, "thanks" | "thank you") {
        return "You're welcome! Let me know anytime you need something.".to_string();
    }
    if matches!(trimmed, "hello" | "hi" | "hey" | "good morning") {
        return "Hey! What can I help you with on BalonixOS?".to_string();
    }
    if matches!(trimmed, "bye" | "good night") {
        return "See you later!".to_string();
    }
    if matches!(trimmed, "danke" | "dankeschön") {
        return "Gern geschehen! Sag jederzeit Bescheid, wenn du etwas brauchst.".to_string();
    }
    if matches!(trimmed, "ok" | "okay") {
        return "Alles klar, ich bin bereit.".to_string();
    }
    if matches!(trimmed, "tschüss") {
        return "Bis gleich!".to_string();
    }
    "Hallo! Wobei kann ich dir auf BalonixOS helfen?".to_string()
}
