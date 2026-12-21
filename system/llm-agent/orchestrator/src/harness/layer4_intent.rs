//! Layer 4a: Semantic Intent Router — the signal source for Balo's routing decision.
//!
//! The router never executes anything. It answers exactly two questions:
//!   1. What kind of input is this? (`Action` / `Question` / `Chitchat`)
//!   2. Which talents are semantically close? (ranked candidate list)
//!
//! Primary path: cosine similarity over EmbeddingGemma 2 vectors obtained from a
//! dedicated embedding worker (`/v1/embeddings`).
//!
//! Degraded path: a deterministic lexical fallback, used only when no embedding
//! worker is reachable. Every signal carries its [`IntentSource`], so callers can
//! always tell whether a decision was semantic or lexical. This keeps the fast path
//! honest instead of silently pretending to be semantic.
//!
//! Design rule: the router produces a *signal*, Balo (the Rust harness) produces the *decision*. The
//! router must never mutate system state and must never call the reasoning LLM.

use crate::harness::layer2_runtime::ComputeRuntimeManager;
use crate::harness::layer6_talents::TalentRegistry;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Minimum cosine similarity for a talent to be considered relevant.
///
/// Calibration note: this value is a starting point, not a law. It must be
/// validated against real prompts (DE/EN/RU) before it is trusted in production.
pub const TALENT_FLOOR: f32 = 0.55;

/// Minimum margin between rank 1 and rank 2 to treat a talent choice as unambiguous.
pub const AMBIGUITY_MARGIN: f32 = 0.04;

/// Minimum kind-confidence before a semantic signal may override the lexical path.
pub const KIND_OVERRIDE_CONFIDENCE: f32 = 0.65;

/// Minimum margin by which `Question` must beat `Action` before overriding a
/// lexical imperative into a read-only question.
pub const QUESTION_OVERRIDE_MARGIN: f32 = 0.03;

/// Minimum margin by which `Chitchat` must beat `Action`/`Question` before
/// treating an utterance as pure social filler (short commands can sit within ~0.05
/// of short greetings in dense embedding space, whereas real greetings lead by >0.15).
pub const CHITCHAT_OVERRIDE_MARGIN: f32 = 0.10;

/// What the user is trying to do, independent of which talent is involved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntentKind {
    /// Imperative: something should happen on the system.
    Action,
    /// Interrogative: an explanation or a system-state read.
    Question,
    /// Social filler: no task, no information need.
    Chitchat,
}

/// Where the signal came from. Never hide this from the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntentSource {
    /// Cosine similarity over real embedding vectors.
    Embedding,
    /// Deterministic fallback when no embedding worker is reachable.
    LexicalFallback,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TalentCandidate {
    pub talent_id: String,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntentSignal {
    pub kind: IntentKind,
    pub kind_confidence: f32,
    pub candidates: Vec<TalentCandidate>,
    pub source: IntentSource,
    #[serde(skip)]
    pub query_vec: Option<Vec<f32>>,
}

impl IntentSignal {
    /// True when the signal is semantic enough to drive a routing decision.
    pub fn is_semantic(&self) -> bool {
        self.source == IntentSource::Embedding
    }

    /// Top candidate, if any talent crossed [`TALENT_FLOOR`].
    pub fn top_candidate(&self) -> Option<&TalentCandidate> {
        self.candidates.first()
    }

    /// True when the top two candidates are too close to decide without asking.
    pub fn is_ambiguous(&self, margin: f32) -> bool {
        match (self.candidates.first(), self.candidates.get(1)) {
            (Some(a), Some(b)) => (a.score - b.score).abs() < margin,
            _ => false,
        }
    }
}

/// Calibration examples for the three intent kinds.
///
/// Topic-matched contrastive pairs between `ACTION_ANCHORS` and `QUESTION_ANCHORS`
/// prevent dense retrieval embeddings from confusing domain vocabulary (e.g.
/// "wayland", "audio", "system") with grammatical mood (imperative vs. question).
/// Deliberately written in a single language because `embeddinggemma-2` is multilingual.
const ACTION_ANCHORS: &[&str] = &[
    "schalte das nachtlicht ein",
    "stelle die helligkeit auf zwanzig prozent",
    "mach das fenster schwebend",
    "verschiebe die spalte auf den anderen monitor",
    "schalte das mikrofon stumm",
    "wechsle das audio ausgabegerät",
    "pausiere die musikwiedergabe",
    "öffne den browser",
    "installiere ein paket",
    "mache einen screenshot vom bildschirm",
];

const QUESTION_ANCHORS: &[&str] = &[
    "wie schalte ich das nachtlicht ein?",
    "wie stelle ich die helligkeit ein?",
    "wie mache ich ein fenster schwebend?",
    "wie verschiebe ich eine spalte auf einen anderen monitor?",
    "wie schalte ich das mikrofon stumm?",
    "wie wechsle ich das audio ausgabegerät?",
    "wie pausiere ich die musikwiedergabe?",
    "wie öffne ich den browser?",
    "welche pakete sind installiert?",
    "wie mache ich einen screenshot vom bildschirm?",
];

const CHITCHAT_ANCHORS: &[&str] = &["danke", "ok", "hallo", "guten morgen"];

pub struct SemanticRouter;

impl SemanticRouter {
    /// Classify a finished prompt (called on Enter, never during live typing).
    ///
    /// Tries the embedding path first. If no embedding worker is reachable, the
    /// lexical fallback answers instead and the signal is marked as such.
    pub fn classify(home_dir: &str, query: &str) -> IntentSignal {
        let runtime = ComputeRuntimeManager::new(Default::default());
        if let Some(signal) = Self::classify_with_embeddings(&runtime, home_dir, query) {
            return signal;
        }
        Self::classify_lexical(query)
    }

    fn classify_with_embeddings(
        runtime: &ComputeRuntimeManager,
        home_dir: &str,
        query: &str,
    ) -> Option<IntentSignal> {
        let query_vec = runtime.embed_text(home_dir, query).ok()?;
        // Batch-warm all static kind + talent anchors in one shot on cold cache.
        let talents = TalentRegistry::core_talents();
        let talent_anchors: Vec<String> = talents
            .iter()
            .map(|t| format!("{} {}", t.name_de, t.description))
            .collect();
        let mut all_static: Vec<&str> = Vec::with_capacity(
            ACTION_ANCHORS.len()
                + QUESTION_ANCHORS.len()
                + CHITCHAT_ANCHORS.len()
                + talent_anchors.len(),
        );
        all_static.extend_from_slice(ACTION_ANCHORS);
        all_static.extend_from_slice(QUESTION_ANCHORS);
        all_static.extend_from_slice(CHITCHAT_ANCHORS);
        for a in &talent_anchors {
            all_static.push(a.as_str());
        }
        Self::warm_anchor_cache(runtime, home_dir, &all_static);

        let (kind, kind_confidence) = Self::best_kind(&query_vec, runtime, home_dir)?;
        let candidates = Self::rank_talents(&query_vec, runtime, home_dir);
        Some(IntentSignal {
            kind,
            kind_confidence,
            candidates,
            source: IntentSource::Embedding,
            query_vec: Some(query_vec),
        })
    }

    /// Batch-embeds any uncached anchor strings in one chunked HTTP call and writes the disk cache once.
    fn warm_anchor_cache(runtime: &ComputeRuntimeManager, home_dir: &str, texts: &[&str]) {
        if texts.is_empty() {
            return;
        }
        let disk_enabled =
            std::env::var_os("BALONIX_EMBEDDING_PORT").is_none() && !home_dir.is_empty();
        let mut missing_keys = Vec::new();
        let mut missing_texts = Vec::new();
        let mut seen = std::collections::HashSet::new();

        if let Ok(mut cache) = embedding_cache().lock() {
            if cache.is_empty() && disk_enabled {
                if let Some(loaded) = load_anchor_cache_from_disk(home_dir) {
                    *cache = loaded;
                }
            }
            for &text in texts {
                let key = text.trim().to_lowercase();
                if !cache.contains_key(&key) && seen.insert(key.clone()) {
                    missing_keys.push(key);
                    missing_texts.push(text.to_string());
                }
            }
        }
        if missing_texts.is_empty() {
            return;
        }
        if let Ok(vectors) = runtime.embed_texts(home_dir, &missing_texts) {
            if vectors.len() == missing_keys.len() {
                if let Ok(mut cache) = embedding_cache().lock() {
                    for (key, vec) in missing_keys.into_iter().zip(vectors) {
                        cache.insert(key, vec);
                    }
                    if disk_enabled {
                        save_anchor_cache_to_disk(home_dir, &cache);
                    }
                }
            }
        }
    }

    /// Mean cosine similarity of the query against each kind's anchor set.
    fn best_kind(
        query_vec: &[f32],
        runtime: &ComputeRuntimeManager,
        home_dir: &str,
    ) -> Option<(IntentKind, f32)> {
        let mean_for = |anchors: &[&str]| -> Option<f32> {
            let mut sum = 0.0f32;
            let mut count = 0usize;
            for anchor in anchors {
                if let Some(vec) = Self::embed_cached(runtime, home_dir, anchor) {
                    sum += cosine(query_vec, &vec);
                    count += 1;
                }
            }
            (count > 0).then(|| sum / count as f32)
        };
        resolve_best_kind_scores(
            mean_for(ACTION_ANCHORS),
            mean_for(QUESTION_ANCHORS),
            mean_for(CHITCHAT_ANCHORS),
        )
    }

    /// Rank all core talents by semantic closeness to the query.
    fn rank_talents(
        query_vec: &[f32],
        runtime: &ComputeRuntimeManager,
        home_dir: &str,
    ) -> Vec<TalentCandidate> {
        let mut out = Vec::new();
        for talent in TalentRegistry::core_talents() {
            let anchor = format!("{} {}", talent.name_de, talent.description);
            if let Some(vec) = Self::embed_cached(runtime, home_dir, &anchor) {
                let score = cosine(query_vec, &vec);
                if score >= TALENT_FLOOR {
                    out.push(TalentCandidate {
                        talent_id: talent.id,
                        score,
                    });
                }
            }
        }
        out.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out
    }

    /// Embedding with process-wide + disk cache for constant anchors.
    /// Anchors are constant, so caching them on disk turns subsequent CLI calls
    /// into a single query embedding instead of ~28 sequential requests.
    fn embed_cached(
        runtime: &ComputeRuntimeManager,
        home_dir: &str,
        text: &str,
    ) -> Option<Vec<f32>> {
        let key = text.trim().to_lowercase();
        let disk_enabled =
            std::env::var_os("BALONIX_EMBEDDING_PORT").is_none() && !home_dir.is_empty();
        if let Ok(mut cache) = embedding_cache().lock() {
            if cache.is_empty() && disk_enabled {
                if let Some(loaded) = load_anchor_cache_from_disk(home_dir) {
                    *cache = loaded;
                }
            }
            if let Some(vec) = cache.get(&key) {
                return Some(vec.clone());
            }
        }
        let vec = runtime.embed_text(home_dir, text).ok()?;
        if let Ok(mut cache) = embedding_cache().lock() {
            cache.insert(key, vec.clone());
            if disk_enabled {
                save_anchor_cache_to_disk(home_dir, &cache);
            }
        }
        Some(vec)
    }

    /// Batch-embeds any uncached anchor texts in one call (saving once to disk),
    /// then ranks all anchors by cosine similarity against `query_vec`.
    pub fn score_cached_anchors(
        home_dir: &str,
        query_vec: &[f32],
        anchors: &[(&'static str, &'static str)],
    ) -> Vec<(&'static str, f32)> {
        if query_vec.is_empty() || anchors.is_empty() {
            return Vec::new();
        }
        let disk_enabled =
            std::env::var_os("BALONIX_EMBEDDING_PORT").is_none() && !home_dir.is_empty();

        let mut missing_keys: Vec<String> = Vec::new();
        let mut missing_texts: Vec<String> = Vec::new();
        let mut missing_seen = std::collections::HashSet::new();

        if let Ok(mut cache) = embedding_cache().lock() {
            if cache.is_empty() && disk_enabled {
                if let Some(loaded) = load_anchor_cache_from_disk(home_dir) {
                    *cache = loaded;
                }
            }
            for &(_, text) in anchors {
                let key = text.trim().to_lowercase();
                if !cache.contains_key(&key) && missing_seen.insert(key.clone()) {
                    missing_keys.push(key);
                    missing_texts.push(text.to_string());
                }
            }
        }

        if !missing_texts.is_empty() {
            let runtime = ComputeRuntimeManager::new(Default::default());
            if let Ok(vectors) = runtime.embed_texts(home_dir, &missing_texts) {
                if vectors.len() == missing_keys.len() {
                    if let Ok(mut cache) = embedding_cache().lock() {
                        for (key, vec) in missing_keys.into_iter().zip(vectors) {
                            cache.insert(key, vec);
                        }
                        if disk_enabled {
                            save_anchor_cache_to_disk(home_dir, &cache);
                        }
                    }
                }
            }
        }

        let mut scored: Vec<(&'static str, f32)> = Vec::with_capacity(anchors.len());
        if let Ok(cache) = embedding_cache().lock() {
            for &(id, text) in anchors {
                let key = text.trim().to_lowercase();
                if let Some(vec) = cache.get(&key) {
                    scored.push((id, cosine(query_vec, vec)));
                }
            }
        }
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scored
    }

    /// Ranks the 5 hardware telemetry sub-aspects using `embeddinggemma-2` vectors.
    /// Returns `None` if no sub-aspect clears [`TALENT_FLOOR`] or leads #2 by [`AMBIGUITY_MARGIN`].
    pub fn classify_hardware_aspect(home_dir: &str, query_vec: &[f32]) -> Option<&'static str> {
        const ASPECTS: &[(&str, &str)] = &[
            (
                "display",
                "Monitore Bildschirme Auflösung Bildwiederholrate Hertz Hz Display setup",
            ),
            (
                "ram",
                "Arbeitsspeicher RAM Verbrauch CPU Auslastung top Prozesse",
            ),
            (
                "disk",
                "Festplattenspeicher freier Speicherplatz SSD Disk /home belegt",
            ),
            (
                "gpu",
                "Grafikkarte GPU Auslastung VRAM Temperatur NVIDIA AMD",
            ),
            (
                "audio",
                "PipeWire Audio Latenz Soundkarte Soundchain Ausgang",
            ),
            (
                "brightness",
                "Helligkeit Prozent Monitore Bildschirme DDC hell dunkel Status",
            ),
            (
                "temperature",
                "CPU GPU NVMe Temperatur Grad Celsius Sensoren Wärme Hitze",
            ),
        ];
        let scored = Self::score_cached_anchors(home_dir, query_vec, ASPECTS);
        let top = scored.first()?;
        if top.1 < TALENT_FLOOR {
            return None;
        }
        if let Some(second) = scored.get(1) {
            if (top.1 - second.1).abs() < AMBIGUITY_MARGIN {
                return None;
            }
        }
        Some(top.0)
    }

    /// Deterministic fallback. Used only when no embedding worker answered.
    ///
    /// This is intentionally small: it is a safety net, not the primary path.
    /// It carries `kind_confidence = 0.0`, so it can never override the lexical
    /// routing logic in the scheduler.
    fn classify_lexical(query: &str) -> IntentSignal {
        let q = query.trim().to_lowercase();
        let kind = if looks_like_question(&q) {
            IntentKind::Question
        } else if is_chitchat(&q) {
            IntentKind::Chitchat
        } else {
            IntentKind::Action
        };
        IntentSignal {
            kind,
            kind_confidence: 0.0,
            candidates: Vec::new(),
            source: IntentSource::LexicalFallback,
            query_vec: None,
        }
    }
}

fn anchor_cache_path(home_dir: &str) -> std::path::PathBuf {
    let base = std::env::var("XDG_CACHE_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(home_dir).join(".cache"));
    base.join("balonix/semantic_anchors_v2.json")
}

/// Resolves the winning [`IntentKind`] from per-kind mean similarities.
///
/// A narrow `Question` win over `Action` (`< QUESTION_OVERRIDE_MARGIN`) caps
/// `kind_confidence` below [`KIND_OVERRIDE_CONFIDENCE`] so an ambiguous
/// embedding tie never demotes a lexical imperative into a read-only question.
pub(crate) fn resolve_best_kind_scores(
    action: Option<f32>,
    question: Option<f32>,
    chitchat: Option<f32>,
) -> Option<(IntentKind, f32)> {
    let mut best: Option<(IntentKind, f32)> = None;
    for (kind, score_opt) in [
        (IntentKind::Action, action),
        (IntentKind::Question, question),
        (IntentKind::Chitchat, chitchat),
    ] {
        if let Some(score) = score_opt {
            if best.map(|(_, b)| score > b).unwrap_or(true) {
                best = Some((kind, score));
            }
        }
    }

    let (kind, score) = best?;
    if kind == IntentKind::Question {
        if let Some(action_score) = action {
            if (score - action_score) < QUESTION_OVERRIDE_MARGIN {
                return Some((kind, score.min(KIND_OVERRIDE_CONFIDENCE - 0.01)));
            }
        }
    }
    if kind == IntentKind::Chitchat {
        let runner_up = action
            .into_iter()
            .chain(question)
            .fold(f32::NEG_INFINITY, f32::max);
        if runner_up.is_finite() && (score - runner_up) < CHITCHAT_OVERRIDE_MARGIN {
            return Some((kind, score.min(KIND_OVERRIDE_CONFIDENCE - 0.01)));
        }
    }
    Some((kind, score))
}

fn load_anchor_cache_from_disk(home_dir: &str) -> Option<HashMap<String, Vec<f32>>> {
    let raw = std::fs::read_to_string(anchor_cache_path(home_dir)).ok()?;
    serde_json::from_str::<HashMap<String, Vec<f32>>>(&raw).ok()
}

fn save_anchor_cache_to_disk(home_dir: &str, cache: &HashMap<String, Vec<f32>>) {
    let path = anchor_cache_path(home_dir);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(cache) {
        let _ = std::fs::write(path, json);
    }
}

fn embedding_cache() -> &'static Mutex<HashMap<String, Vec<f32>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Vec<f32>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Cosine similarity. Returns `0.0` for mismatched or empty vectors instead of
/// panicking, because a worker may return a different dimension after a model swap.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut norm_a = 0.0f32;
    let mut norm_b = 0.0f32;
    for (x, y) in a.iter().zip(b.iter()) {
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }
    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }
    dot / (norm_a.sqrt() * norm_b.sqrt())
}

/// Language-agnostic-ish question detection for the degraded path.
///
/// Punctuation (`?`) is universal; the prefix list covers DE/EN/RU. This is
/// deliberately *not* used as the primary signal — it exists so the fallback
/// does not regress to German-only behaviour.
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
        "was ist ",
        "was sind ",
        "wer ist ",
        "welche ",
        "welcher ",
        "welches ",
        "wo ist ",
        "wo sind ",
        "wo liegt ",
        "kannst du ",
        "kann man ",
        "ist es ",
        // EN
        "why ",
        "how ",
        "what is ",
        "what are ",
        "who is ",
        "who are ",
        "which ",
        "where is ",
        "where are ",
        "can you ",
        "is it ",
        // RU
        "почему ",
        "как ",
        "что такое ",
        "кто ",
        "какие ",
        "какой ",
        "где ",
        "можно ли ",
        "можешь ли ",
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
        "is",
        "are",
        "was",
        "were",
        "has",
        "have",
        "does",
        "did",
        "можно",
        "есть",
    ];
    let mut words = q
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''))
        .filter(|w| !w.is_empty());
    if let (Some(first), Some(_second)) = (words.next(), words.next()) {
        if POLAR_AUX.contains(&first) {
            return true;
        }
    }
    false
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosine_identical_is_one() {
        let v = vec![1.0, 2.0, 3.0];
        assert!((cosine(&v, &v) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn cosine_orthogonal_is_zero() {
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
    }

    #[test]
    fn cosine_mismatched_dimensions_is_zero() {
        assert_eq!(cosine(&[1.0, 2.0], &[1.0]), 0.0);
    }

    #[test]
    fn question_detection_is_multilingual() {
        assert!(looks_like_question("wie mache ich den monitor wärmer?"));
        assert!(looks_like_question("how do i make the screen warmer"));
        assert!(looks_like_question("как сделать экран теплее"));
        assert!(!looks_like_question("mach die monitore wärmer"));
        assert!(!looks_like_question("сделай экран теплее"));
    }

    #[test]
    fn lexical_fallback_classifies_action_and_question() {
        let action = SemanticRouter::classify_lexical("mach die monitore wärmer");
        assert_eq!(action.kind, IntentKind::Action);
        assert_eq!(action.source, IntentSource::LexicalFallback);

        let question = SemanticRouter::classify_lexical("wie mache ich den monitor wärmer?");
        assert_eq!(question.kind, IntentKind::Question);
    }

    #[test]
    fn lexical_fallback_never_claims_confidence() {
        // A fallback signal must never be able to override the lexical routing logic.
        let signal = SemanticRouter::classify_lexical("mach die monitore wärmer");
        assert_eq!(signal.kind_confidence, 0.0);
        assert!(!signal.is_semantic());
    }

    #[test]
    fn chitchat_is_recognised() {
        assert_eq!(
            SemanticRouter::classify_lexical("danke").kind,
            IntentKind::Chitchat
        );
        assert_eq!(
            SemanticRouter::classify_lexical("спасибо").kind,
            IntentKind::Chitchat
        );
    }

    #[test]
    fn ambiguity_detection_uses_margin() {
        let signal = IntentSignal {
            kind: IntentKind::Action,
            kind_confidence: 0.9,
            candidates: vec![
                TalentCandidate {
                    talent_id: "a".into(),
                    score: 0.80,
                },
                TalentCandidate {
                    talent_id: "b".into(),
                    score: 0.78,
                },
            ],
            source: IntentSource::Embedding,
            query_vec: None,
        };
        assert!(signal.is_ambiguous(AMBIGUITY_MARGIN));
        assert!(!signal.is_ambiguous(0.01));
    }

    #[test]
    fn resolve_best_kind_scores_enforces_question_override_margin() {
        // Clear question well ahead of action retains full confidence
        let (k1, c1) = resolve_best_kind_scores(Some(0.60), Some(0.76), Some(0.45)).unwrap();
        assert_eq!(k1, IntentKind::Question);
        assert!((c1 - 0.76).abs() < 1e-6);

        // Clear action wins cleanly
        let (k2, c2) = resolve_best_kind_scores(Some(0.75), Some(0.66), Some(0.45)).unwrap();
        assert_eq!(k2, IntentKind::Action);
        assert!((c2 - 0.75).abs() < 1e-6);

        // Narrow question-over-action margin (< 0.03) is capped below KIND_OVERRIDE_CONFIDENCE
        let (k3, c3) = resolve_best_kind_scores(Some(0.71), Some(0.72), Some(0.45)).unwrap();
        assert_eq!(k3, IntentKind::Question);
        assert!(c3 < KIND_OVERRIDE_CONFIDENCE);

        // Narrow chitchat win over short command (< 0.10) is also capped below KIND_OVERRIDE_CONFIDENCE
        let (k4, c4) = resolve_best_kind_scores(Some(0.74), Some(0.71), Some(0.79)).unwrap();
        assert_eq!(k4, IntentKind::Chitchat);
        assert!(c4 < KIND_OVERRIDE_CONFIDENCE);

        // Real greeting well ahead of action retains full confidence
        let (k5, c5) = resolve_best_kind_scores(Some(0.72), Some(0.68), Some(0.90)).unwrap();
        assert_eq!(k5, IntentKind::Chitchat);
        assert!((c5 - 0.90).abs() < 1e-6);
    }

    #[test]
    fn negation_detects_lass_sein_but_not_plain_sein() {
        assert!(contains_negation_polarity("lass den secret scan sein"));
        assert!(!contains_negation_polarity(
            "ich will, dass die lautstärke 50 sein soll"
        ));
        assert!(contains_negation_polarity("mach das licht nicht aus"));
    }

    #[test]
    fn negation_ignores_fixed_dnd_mode_names_but_catches_real_negation() {
        assert!(!contains_negation_polarity("mach nicht stören an"));
        assert!(!contains_negation_polarity("mach nicht stören aus"));
        assert!(!contains_negation_polarity("mach do not disturb aus"));
        assert!(contains_negation_polarity("mach nicht stören nicht an"));
        assert!(contains_negation_polarity("nicht stören nicht einschalten"));
        assert!(contains_negation_polarity("kein nicht stören"));
        assert!(contains_negation_polarity("don't enable do not disturb"));
        assert!(contains_negation_polarity("störe mich nicht"));
    }

    #[test]
    fn looks_like_question_detects_closed_polar_aux() {
        assert!(looks_like_question("ist das nachtlicht an"));
        assert!(looks_like_question("läuft der vpn"));
        assert!(looks_like_question("is bluetooth on"));
        assert!(looks_like_question("можно включить"));
        assert!(!looks_like_question("mach das nachtlicht an"));
        assert!(!looks_like_question("bluetooth an"));
        assert!(!looks_like_question("stumm"));
        assert!(!looks_like_question("ist"));
    }
}
