//! Pluggable Zero-Dependency Pure-Rust Vector-Head (`MODULAR_VECTOR_HEAD_PLAN.md` §2–§3).
//!
//! Runs directly behind any embedding worker vector `x ∈ ℝ^(in_dim)` in `< 0.25 ms` on CPU
//! with zero external ML crates:
//!   1. SHA-256 verification of `head.bin` against `head.manifest.json`.
//!   2. Dynamic `in_dim` / `proj_dim` loading (works with any embedding model dimension).
//!   3. Semantic `probe_text` compatibility handshake (`cosine >= probe_cosine_min`, default `0.985`).
//!   4. Isotropy projection `z = L2Norm(W_proj · (x − mean) + b_proj) ∈ ℝ^(proj_dim)`.
//!   5. Optional Head A 2-layer MLP (`Action`, `Question`, `Chitchat`, `Escalate`) with
//!      temperature scaling `softmax(logits / T)` and asymmetric Reject-Gate calibration.
//!
//! Safety invariant (ADR-0015 / Rule 6): a Vector-Head only emits a routing *signal*, never
//! an OS mutation, and never overrides deterministic negation polarity or safety gates.

use super::{cosine, IntentKind};
use crate::harness::{resolve_balonix_root, sha256_hex};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

pub const DEFAULT_PROBE_COSINE_MIN: f32 = 0.985;
pub const HEAD_SCHEMA_VERSION: u32 = 1;
const SYSTEM_HEAD_DIR: &str = "/etc/balonixos/vector-head";

/// Runtime rollout mode controlled by `BALONIX_VECTOR_HEAD` (`off` | `shadow` | `on`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorHeadMode {
    Off,
    Shadow,
    On,
}

impl VectorHeadMode {
    pub fn from_env() -> Self {
        match std::env::var("BALONIX_VECTOR_HEAD")
            .ok()
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("off" | "0" | "false" | "disabled") => Self::Off,
            Some("shadow") => Self::Shadow,
            _ => Self::On,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HeadManifest {
    pub schema_version: u32,
    pub head_id: String,
    #[serde(default)]
    pub created_at: String,
    pub compatibility: HeadCompatibility,
    pub weights: HeadWeightsSpec,
    #[serde(default)]
    pub calibration: HeadCalibration,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HeadCompatibility {
    #[serde(default)]
    pub embedding_model_id: String,
    #[serde(default)]
    pub embedding_quant: String,
    #[serde(default)]
    pub prompt_prefix_query: String,
    #[serde(default)]
    pub prompt_prefix_doc: String,
    pub in_dim: usize,
    pub proj_dim: usize,
    #[serde(default)]
    pub kind_hidden_dim: Option<usize>,
    #[serde(default)]
    pub kind_activation: Option<String>,
    #[serde(default)]
    pub kind_classes: Vec<String>,
    pub probe_text: String,
    #[serde(default = "default_probe_cosine_min")]
    pub probe_cosine_min: f32,
    #[serde(default)]
    pub probe_vec_sha256: Option<String>,
    #[serde(default)]
    pub probe_vec_file: Option<String>,
    #[serde(default, alias = "probe_vec")]
    pub probe_vector: Option<Vec<f32>>,
}

fn default_probe_cosine_min() -> f32 {
    DEFAULT_PROBE_COSINE_MIN
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HeadWeightsSpec {
    #[serde(default = "default_weights_file")]
    pub file: String,
    #[serde(default = "default_dtype")]
    pub dtype: String,
    pub sha256: String,
    pub tensors: Vec<TensorSpec>,
}

fn default_weights_file() -> String {
    "head.bin".to_string()
}

fn default_dtype() -> String {
    "f32_le".to_string()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TensorSpec {
    pub name: String,
    pub shape: Vec<usize>,
    pub offset_bytes: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HeadCalibration {
    #[serde(default = "default_temp")]
    pub kind_temperature: f32,
    #[serde(default = "default_action_min")]
    pub kind_action_min_prob: f32,
    #[serde(default = "default_escalate_max")]
    pub kind_escalate_max_prob: f32,
    #[serde(default = "default_metric_direct_floor")]
    pub metric_direct_floor: f32,
    #[serde(default = "default_metric_ambiguity_floor")]
    pub metric_ambiguity_floor: f32,
    #[serde(default = "default_metric_min_margin")]
    pub metric_min_margin: f32,
    #[serde(default = "default_kind_activation")]
    pub kind_activation: String,
    #[serde(default)]
    pub kind_classes: Vec<String>,
}

fn default_temp() -> f32 {
    1.0
}
fn default_action_min() -> f32 {
    0.72
}
fn default_escalate_max() -> f32 {
    0.25
}
fn default_metric_direct_floor() -> f32 {
    0.68
}
fn default_metric_ambiguity_floor() -> f32 {
    0.55
}
fn default_metric_min_margin() -> f32 {
    0.08
}
fn default_kind_activation() -> String {
    "relu".to_string()
}

impl Default for HeadCalibration {
    fn default() -> Self {
        Self {
            kind_temperature: default_temp(),
            kind_action_min_prob: default_action_min(),
            kind_escalate_max_prob: default_escalate_max(),
            metric_direct_floor: default_metric_direct_floor(),
            metric_ambiguity_floor: default_metric_ambiguity_floor(),
            metric_min_margin: default_metric_min_margin(),
            kind_activation: default_kind_activation(),
            kind_classes: Vec::new(),
        }
    }
}

/// Calibrated probabilities emitted by Head A (`Action`, `Question`, `Chitchat`, `Escalate`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KindProbs {
    pub action: f32,
    pub question: f32,
    pub chitchat: f32,
    pub escalate: f32,
}

#[derive(Debug, Clone)]
struct KindMlp {
    hidden_dim: usize,
    use_gelu: bool,
    w1: Vec<f32>,
    b1: Vec<f32>,
    w2: Vec<f32>,
    b2: Vec<f32>,
}

#[derive(Debug, Clone)]
enum ProbeReference {
    Vector(Vec<f32>),
    Sha256Only(String),
}

/// Verified, immutable in-memory Vector-Head ready for `< 0.25 ms` CPU inference.
#[derive(Debug, Clone)]
pub struct VectorHead {
    pub head_id: String,
    pub weights_sha256: String,
    pub in_dim: usize,
    pub proj_dim: usize,
    pub probe_text: String,
    pub probe_cosine_min: f32,
    pub calibration: HeadCalibration,
    mean: Vec<f32>,
    proj_w: Vec<f32>,
    proj_b: Vec<f32>,
    kind_mlp: Option<KindMlp>,
    probe_ref: Option<ProbeReference>,
}

#[derive(Debug, Clone, Deserialize)]
struct ProbeReferenceFile {
    #[serde(default)]
    probe_text: String,
    #[serde(default)]
    vector_sha256: Option<String>,
    vector: Vec<f32>,
}

fn is_safe_relative_filename(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let path = Path::new(name);
    let mut parts = path.components();
    matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none()
}

fn f32_slice_to_le_bytes(vals: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vals.len() * 4);
    for &v in vals {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn parse_tensor(
    bytes: &[u8],
    spec: &TensorSpec,
    expected_shape: &[usize],
) -> Result<Vec<f32>, String> {
    if spec.shape != expected_shape {
        return Err(format!(
            "Tensor '{}' shape {:?} != erwartet {:?}",
            spec.name, spec.shape, expected_shape
        ));
    }
    let count = spec
        .shape
        .iter()
        .try_fold(1usize, |acc, &d| acc.checked_mul(d))
        .filter(|&n| n > 0)
        .ok_or_else(|| format!("Tensor '{}' hat ungültige Form {:?}", spec.name, spec.shape))?;
    let byte_len = count
        .checked_mul(4)
        .ok_or_else(|| format!("Tensor '{}' zu groß", spec.name))?;
    if !spec.offset_bytes.is_multiple_of(4) {
        return Err(format!(
            "Tensor '{}' offset {} nicht 4-Byte-ausgerichtet",
            spec.name, spec.offset_bytes
        ));
    }
    let end = spec
        .offset_bytes
        .checked_add(byte_len)
        .ok_or_else(|| format!("Tensor '{}' Offset-Überlauf", spec.name))?;
    let slice = bytes
        .get(spec.offset_bytes..end)
        .ok_or_else(|| format!("Tensor '{}' außerhalb von head.bin", spec.name))?;

    let mut out = Vec::with_capacity(count);
    for &chunk in slice.as_chunks::<4>().0 {
        let val = f32::from_le_bytes(chunk);
        if !val.is_finite() {
            return Err(format!("Tensor '{}' enthält NaN/Inf", spec.name));
        }
        out.push(val);
    }
    Ok(out)
}

fn load_probe_ref(
    dir: &Path,
    compat: &HeadCompatibility,
) -> Result<Option<ProbeReference>, String> {
    let expected_sha = compat
        .probe_vec_sha256
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('<'));

    if let Some(inline) = compat.probe_vector.as_ref() {
        if inline.len() != compat.in_dim || inline.iter().any(|v| !v.is_finite()) {
            return Err("Inline probe_vector hat falsche Dimension oder NaN/Inf".to_string());
        }
        return Ok(Some(ProbeReference::Vector(inline.clone())));
    }

    if let Some(file_name) = compat.probe_vec_file.as_deref() {
        if !is_safe_relative_filename(file_name) {
            return Err("probe_vec_file enthält ungültigen Pfad".to_string());
        }
        let path = dir.join(file_name);
        let raw = fs::read(&path).map_err(|e| format!("probe_vec_file nicht lesbar: {}", e))?;
        if let Some(sha) = expected_sha {
            if sha256_hex(&raw) != sha {
                return Err("probe_vec_file SHA-256 stimmt nicht überein".to_string());
            }
        }
        let expected_bytes = compat
            .in_dim
            .checked_mul(4)
            .ok_or_else(|| "in_dim Überlauf".to_string())?;
        if raw.len() != expected_bytes {
            return Err("probe_vec_file Byte-Länge passt nicht zu in_dim".to_string());
        }
        let mut vec = Vec::with_capacity(compat.in_dim);
        for &chunk in raw.as_chunks::<4>().0 {
            let v = f32::from_le_bytes(chunk);
            if !v.is_finite() {
                return Err("probe_vec_file enthält NaN/Inf".to_string());
            }
            vec.push(v);
        }
        return Ok(Some(ProbeReference::Vector(vec)));
    }

    let ref_json_path = dir.join("probe_reference.json");
    if ref_json_path.is_file() {
        let raw = fs::read_to_string(&ref_json_path)
            .map_err(|e| format!("probe_reference.json nicht lesbar: {}", e))?;
        let parsed: ProbeReferenceFile = serde_json::from_str(&raw)
            .map_err(|e| format!("probe_reference.json ungültig: {}", e))?;
        if !parsed.probe_text.is_empty() && parsed.probe_text != compat.probe_text {
            return Err("probe_reference.json probe_text weicht ab".to_string());
        }
        if parsed.vector.len() != compat.in_dim || parsed.vector.iter().any(|v| !v.is_finite()) {
            return Err("probe_reference.json Vektor ungültig".to_string());
        }
        let sha_check = expected_sha.or(parsed.vector_sha256.as_deref());
        if let Some(sha) = sha_check {
            if sha256_hex(&f32_slice_to_le_bytes(&parsed.vector)) != sha {
                return Err("probe_reference.json SHA-256 stimmt nicht überein".to_string());
            }
        }
        return Ok(Some(ProbeReference::Vector(parsed.vector)));
    }

    let default_probe_bin = dir.join("probe.f32");
    if default_probe_bin.is_file() {
        let raw =
            fs::read(&default_probe_bin).map_err(|e| format!("probe.f32 nicht lesbar: {}", e))?;
        if let Some(sha) = expected_sha {
            if sha256_hex(&raw) != sha {
                return Err("probe.f32 SHA-256 stimmt nicht überein".to_string());
            }
        }
        let expected_bytes = compat
            .in_dim
            .checked_mul(4)
            .ok_or_else(|| "in_dim Überlauf".to_string())?;
        if raw.len() == expected_bytes {
            let vec: Vec<f32> = raw
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&c| f32::from_le_bytes(c))
                .collect();
            if vec.iter().all(|v| v.is_finite()) {
                return Ok(Some(ProbeReference::Vector(vec)));
            }
        }
        return Err("probe.f32 hat ungültige Größe oder NaN/Inf".to_string());
    }

    Ok(expected_sha.map(|sha| ProbeReference::Sha256Only(sha.to_string())))
}

impl VectorHead {
    /// Loads and cryptographically verifies a Vector-Head pack from `dir`.
    /// Pure (no global state mutation, no network calls).
    pub fn load_from_dir(dir: &Path) -> Result<Self, String> {
        let manifest_path = dir.join("head.manifest.json");
        let manifest_raw = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("head.manifest.json nicht lesbar: {}", e))?;
        let manifest: HeadManifest = serde_json::from_str(&manifest_raw)
            .map_err(|e| format!("head.manifest.json ungültig: {}", e))?;

        if manifest.schema_version != HEAD_SCHEMA_VERSION {
            return Err(format!(
                "Unbekanntes head schema_version: {}",
                manifest.schema_version
            ));
        }
        if manifest.weights.dtype != "f32_le" {
            return Err(format!(
                "Nicht unterstützter dtype: {}",
                manifest.weights.dtype
            ));
        }
        if !is_safe_relative_filename(&manifest.weights.file) {
            return Err("Gewichtsdateiname enthält ungültigen Pfad".to_string());
        }
        let in_dim = manifest.compatibility.in_dim;
        let proj_dim = manifest.compatibility.proj_dim;
        if in_dim == 0 || proj_dim == 0 {
            return Err("in_dim und proj_dim müssen > 0 sein".to_string());
        }
        let temp = manifest.calibration.kind_temperature;
        if !temp.is_finite() || temp <= 0.0 {
            return Err("kind_temperature muss endlich und > 0 sein".to_string());
        }

        let weights_path = dir.join(&manifest.weights.file);
        let bytes = fs::read(&weights_path).map_err(|e| format!("head.bin nicht lesbar: {}", e))?;
        let actual_sha = sha256_hex(&bytes);
        if actual_sha != manifest.weights.sha256 {
            return Err(format!(
                "SHA-256-Abweichung für {}: erwartet {}, erhalten {}",
                manifest.weights.file, manifest.weights.sha256, actual_sha
            ));
        }

        let find = |name: &str| -> Option<&TensorSpec> {
            manifest.weights.tensors.iter().find(|t| t.name == name)
        };

        let mean = parse_tensor(
            &bytes,
            find("mean").ok_or_else(|| "Tensor 'mean' fehlt".to_string())?,
            &[in_dim],
        )?;
        let proj_w = parse_tensor(
            &bytes,
            find("proj_w").ok_or_else(|| "Tensor 'proj_w' fehlt".to_string())?,
            &[proj_dim, in_dim],
        )?;
        let proj_b = parse_tensor(
            &bytes,
            find("proj_b").ok_or_else(|| "Tensor 'proj_b' fehlt".to_string())?,
            &[proj_dim],
        )?;

        let kind_mlp = match (
            find("kind_w1"),
            find("kind_b1"),
            find("kind_w2"),
            find("kind_b2"),
        ) {
            (Some(w1_s), Some(b1_s), Some(w2_s), Some(b2_s)) => {
                let hidden_dim = w1_s
                    .shape
                    .first()
                    .copied()
                    .filter(|&h| h > 0)
                    .ok_or_else(|| "kind_w1 hat ungültige Form".to_string())?;
                let w1 = parse_tensor(&bytes, w1_s, &[hidden_dim, proj_dim])?;
                let b1 = parse_tensor(&bytes, b1_s, &[hidden_dim])?;
                let w2 = parse_tensor(&bytes, w2_s, &[4, hidden_dim])?;
                let b2 = parse_tensor(&bytes, b2_s, &[4])?;
                let activation = manifest
                    .compatibility
                    .kind_activation
                    .as_deref()
                    .unwrap_or(&manifest.calibration.kind_activation);
                let use_gelu = activation.eq_ignore_ascii_case("gelu");
                let classes = if !manifest.compatibility.kind_classes.is_empty() {
                    &manifest.compatibility.kind_classes
                } else {
                    &manifest.calibration.kind_classes
                };
                if !classes.is_empty()
                    && classes.as_slice() != ["action", "question", "chitchat", "escalate"]
                {
                    return Err(format!(
                        "Unerwartete kind_classes Reihenfolge: {:?}",
                        classes
                    ));
                }
                if let Some(expected_h) = manifest.compatibility.kind_hidden_dim {
                    if expected_h != hidden_dim {
                        return Err(format!(
                            "kind_hidden_dim {} != kind_w1 shape[0] {}",
                            expected_h, hidden_dim
                        ));
                    }
                }
                Some(KindMlp {
                    hidden_dim,
                    use_gelu,
                    w1,
                    b1,
                    w2,
                    b2,
                })
            }
            (None, None, None, None) => None,
            _ => {
                return Err("Unvollständige Head-A-Tensoren (kind_w1/b1/w2/b2)".to_string());
            }
        };

        let probe_ref = load_probe_ref(dir, &manifest.compatibility)?;
        let probe_cosine_min = manifest.compatibility.probe_cosine_min;
        if !probe_cosine_min.is_finite() || probe_cosine_min <= 0.0 || probe_cosine_min > 1.0 {
            return Err("probe_cosine_min außerhalb (0, 1]".to_string());
        }

        Ok(Self {
            head_id: manifest.head_id,
            weights_sha256: actual_sha,
            in_dim,
            proj_dim,
            probe_text: manifest.compatibility.probe_text,
            probe_cosine_min,
            calibration: manifest.calibration,
            mean,
            proj_w,
            proj_b,
            kind_mlp,
            probe_ref,
        })
    }

    /// Semantic compatibility handshake (`MODULAR_VECTOR_HEAD_PLAN.md` §3.2):
    /// checks embedding dimension AND cosine similarity (or SHA-256) against the saved probe.
    /// Fails closed (`false`) if no probe reference was configured.
    pub fn verify_probe(&self, probe_embedding: &[f32]) -> bool {
        if probe_embedding.len() != self.in_dim || probe_embedding.iter().any(|v| !v.is_finite()) {
            return false;
        }
        match &self.probe_ref {
            Some(ProbeReference::Vector(reference)) => {
                cosine(probe_embedding, reference) >= self.probe_cosine_min
            }
            Some(ProbeReference::Sha256Only(expected_sha)) => {
                sha256_hex(&f32_slice_to_le_bytes(probe_embedding)) == *expected_sha
            }
            None => false,
        }
    }

    /// Projects raw embedding `x ∈ ℝ^(in_dim)` into the isotropic space `z ∈ ℝ^(proj_dim)`:
    /// `z = L2Norm(proj_w · (x − mean) + proj_b)`.
    pub fn project(&self, x: &[f32]) -> Option<Vec<f32>> {
        if x.len() != self.in_dim || x.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let centered: Vec<f32> = x.iter().zip(&self.mean).map(|(xi, mi)| xi - mi).collect();
        let mut out = Vec::with_capacity(self.proj_dim);
        let mut norm_sq = 0.0f32;
        for row in 0..self.proj_dim {
            let offset = row * self.in_dim;
            let mut acc = self.proj_b[row];
            for (w, c) in self.proj_w[offset..offset + self.in_dim]
                .iter()
                .zip(&centered)
            {
                acc += w * c;
            }
            norm_sq += acc * acc;
            out.push(acc);
        }
        let norm = norm_sq.sqrt();
        if norm == 0.0 || !norm.is_finite() {
            return None;
        }
        for v in &mut out {
            *v /= norm;
        }
        Some(out)
    }

    /// Runs optional Head A (2-layer MLP + temperature-scaled softmax).
    pub fn classify_kind(&self, z: &[f32]) -> Option<KindProbs> {
        let mlp = self.kind_mlp.as_ref()?;
        if z.len() != self.proj_dim || z.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let mut hidden = Vec::with_capacity(mlp.hidden_dim);
        for h in 0..mlp.hidden_dim {
            let offset = h * self.proj_dim;
            let mut acc = mlp.b1[h];
            for (w, zi) in mlp.w1[offset..offset + self.proj_dim].iter().zip(z) {
                acc += w * zi;
            }
            let act = if mlp.use_gelu {
                gelu_approx(acc)
            } else {
                acc.max(0.0)
            };
            hidden.push(act);
        }

        let temp = self.calibration.kind_temperature;
        let mut logits = [0.0f32; 4];
        let mut max_logit = f32::NEG_INFINITY;
        for (c, slot) in logits.iter_mut().enumerate() {
            let offset = c * mlp.hidden_dim;
            let mut acc = mlp.b2[c];
            for (w, hi) in mlp.w2[offset..offset + mlp.hidden_dim].iter().zip(&hidden) {
                acc += w * hi;
            }
            let scaled = acc / temp;
            if scaled > max_logit {
                max_logit = scaled;
            }
            *slot = scaled;
        }
        let exps = logits.map(|l| (l - max_logit).exp());
        let sum: f32 = exps.iter().sum();
        if sum == 0.0 || !sum.is_finite() {
            return None;
        }
        Some(KindProbs {
            action: exps[0] / sum,
            question: exps[1] / sum,
            chitchat: exps[2] / sum,
            escalate: exps[3] / sum,
        })
    }

    /// Maps calibrated [`KindProbs`] into `(IntentKind, confidence)` while enforcing
    /// the asymmetric Reject-Gate (`Escalate` / `requires = "interpretation"`).
    pub fn apply_reject_gate(&self, probs: KindProbs) -> (IntentKind, f32) {
        if probs.escalate > self.calibration.kind_escalate_max_prob {
            return (IntentKind::Escalate, probs.escalate);
        }
        let ranked = [
            (IntentKind::Action, probs.action),
            (IntentKind::Question, probs.question),
            (IntentKind::Chitchat, probs.chitchat),
            (IntentKind::Escalate, probs.escalate),
        ];
        let (best_kind, best_prob) = ranked
            .into_iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or((IntentKind::Escalate, 0.0));
        if best_kind == IntentKind::Action && best_prob < self.calibration.kind_action_min_prob {
            return (IntentKind::Escalate, best_prob);
        }
        (best_kind, best_prob)
    }

    pub fn has_kind_head(&self) -> bool {
        self.kind_mlp.is_some()
    }
}

fn gelu_approx(x: f32) -> f32 {
    // Tanh approximation of GELU (no external crates).
    let c = (2.0f32 / std::f32::consts::PI).sqrt();
    0.5 * x * (1.0 + (c * (x + 0.044_715 * x * x * x)).tanh())
}

/// Ordered candidate directories for the external Vector-Head pack (immutable system first).
pub fn candidate_head_dirs(home_dir: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::with_capacity(4);
    if let Ok(explicit) = std::env::var("BALONIX_VECTOR_HEAD_DIR") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            dirs.push(PathBuf::from(trimmed));
        }
    }
    dirs.push(PathBuf::from(SYSTEM_HEAD_DIR));
    let root = resolve_balonix_root(home_dir);
    dirs.push(root.join("assets/vector-head"));
    dirs.push(root.join("state/generated/vector-head"));
    dirs
}

struct CachedHead {
    dir: PathBuf,
    manifest_mtime: SystemTime,
    head: Option<std::sync::Arc<VectorHead>>,
    probe_verified: Option<bool>,
}

fn head_cache() -> &'static Mutex<Option<CachedHead>> {
    static CACHE: OnceLock<Mutex<Option<CachedHead>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// Loads the first available verified Vector-Head from [`candidate_head_dirs`] and checks
/// the semantic `probe_text` compatibility handshake once per loaded pack.
/// Returns `None` cleanly whenever no pack exists, verification fails, or `BALONIX_VECTOR_HEAD=off`.
pub fn load_verified_active_head<F>(
    home_dir: &str,
    mut embed_probe: F,
) -> Option<std::sync::Arc<VectorHead>>
where
    F: FnMut(&str) -> Option<Vec<f32>>,
{
    if VectorHeadMode::from_env() == VectorHeadMode::Off {
        return None;
    }

    let dirs = candidate_head_dirs(home_dir);
    let mut found_dir: Option<(PathBuf, SystemTime)> = None;
    for dir in dirs {
        let manifest_path = dir.join("head.manifest.json");
        if let Ok(meta) = fs::metadata(&manifest_path) {
            if let Ok(mtime) = meta.modified() {
                found_dir = Some((dir, mtime));
                break;
            }
        }
    }
    let (dir, manifest_mtime) = found_dir?;

    if let Ok(guard) = head_cache().lock() {
        if let Some(cached) = guard.as_ref() {
            if cached.dir == dir && cached.manifest_mtime == manifest_mtime {
                return cached
                    .probe_verified
                    .filter(|&ok| ok)
                    .and_then(|_| cached.head.clone());
            }
        }
    }

    let loaded = match VectorHead::load_from_dir(&dir) {
        Ok(h) => Some(std::sync::Arc::new(h)),
        Err(err) => {
            eprintln!(
                "[vector-head] Pack in {} verworfen — Zero-Shot-Fallback aktiv: {}",
                dir.display(),
                err
            );
            None
        }
    };

    let probe_verified = match loaded.as_ref() {
        Some(head) => match embed_probe(&head.probe_text) {
            Some(probe_vec) => {
                let ok = head.verify_probe(&probe_vec);
                if !ok {
                    eprintln!(
                        "[vector-head] Aktives Embedding-Modell weicht vom Head-Pack '{}' ab — Zero-Shot-Fallback aktiv.",
                        head.head_id
                    );
                }
                Some(ok)
            }
            None => None,
        },
        None => Some(false),
    };

    let result = probe_verified.filter(|&ok| ok).and_then(|_| loaded.clone());
    if let Ok(mut guard) = head_cache().lock() {
        *guard = Some(CachedHead {
            dir,
            manifest_mtime,
            head: loaded,
            probe_verified,
        });
    }
    result
}

/// Returns the already-verified active head from cache (no disk I/O or embedding call).
pub fn active_verified_head() -> Option<std::sync::Arc<VectorHead>> {
    if VectorHeadMode::from_env() == VectorHeadMode::Off {
        return None;
    }
    head_cache().lock().ok().and_then(|guard| {
        guard.as_ref().and_then(|c| {
            c.probe_verified
                .filter(|&ok| ok)
                .and_then(|_| c.head.clone())
        })
    })
}

/// Subtracts `mean` from `vec` and L2-normalizes the result. Returns `None` on dim mismatch or zero norm.
pub fn center_and_normalize(vec: &[f32], mean: &[f32]) -> Option<Vec<f32>> {
    if vec.is_empty()
        || vec.len() != mean.len()
        || vec.iter().any(|v| !v.is_finite())
        || mean.iter().any(|v| !v.is_finite())
    {
        return None;
    }
    let mut out = Vec::with_capacity(vec.len());
    let mut norm_sq = 0.0f32;
    for (x, m) in vec.iter().zip(mean) {
        let c = x - m;
        norm_sq += c * c;
        out.push(c);
    }
    let norm = norm_sq.sqrt();
    if norm == 0.0 || !norm.is_finite() {
        return None;
    }
    for v in &mut out {
        *v /= norm;
    }
    Some(out)
}

#[cfg(test)]
mod tests;
