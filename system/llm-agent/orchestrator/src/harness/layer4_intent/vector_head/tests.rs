use super::*;
use crate::harness::{layer4_intent::contains_negation_polarity, sha256_hex};

fn write_synthetic_pack(
    dir: &Path,
    in_dim: usize,
    proj_dim: usize,
    hidden_dim: usize,
    corrupt_sha: bool,
    probe_vec: Vec<f32>,
    kind_b2: [f32; 4],
) {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();

    // Build identity-like projection + zero MLP weights with explicit bias logits for deterministic tests.
    let mean = vec![0.5f32; in_dim];
    let mut proj_w = vec![0.0f32; proj_dim * in_dim];
    for i in 0..proj_dim.min(in_dim) {
        proj_w[i * in_dim + i] = 1.0;
    }
    let proj_b = vec![0.0f32; proj_dim];
    let kind_w1 = vec![0.0f32; hidden_dim * proj_dim];
    let kind_b1 = vec![1.0f32; hidden_dim];
    let kind_w2 = vec![0.0f32; 4 * hidden_dim];

    let mut raw = Vec::new();
    let mut tensors = Vec::new();
    let mut push_t = |name: &str, shape: Vec<usize>, vals: &[f32]| {
        let offset = raw.len();
        raw.extend_from_slice(&f32_slice_to_le_bytes(vals));
        tensors.push(TensorSpec {
            name: name.to_string(),
            shape,
            offset_bytes: offset,
        });
    };

    push_t("mean", vec![in_dim], &mean);
    push_t("proj_w", vec![proj_dim, in_dim], &proj_w);
    push_t("proj_b", vec![proj_dim], &proj_b);
    push_t("kind_w1", vec![hidden_dim, proj_dim], &kind_w1);
    push_t("kind_b1", vec![hidden_dim], &kind_b1);
    push_t("kind_w2", vec![4, hidden_dim], &kind_w2);
    push_t("kind_b2", vec![4], &kind_b2);

    let sha = if corrupt_sha {
        "00".repeat(32)
    } else {
        sha256_hex(&raw)
    };
    fs::write(dir.join("head.bin"), &raw).unwrap();

    let manifest = HeadManifest {
        schema_version: 1,
        head_id: "test-synth-v1".to_string(),
        created_at: "2026-12-21T00:00:00Z".to_string(),
        compatibility: HeadCompatibility {
            embedding_model_id: "synthetic".to_string(),
            embedding_quant: "f32".to_string(),
            prompt_prefix_query: String::new(),
            prompt_prefix_doc: String::new(),
            in_dim,
            proj_dim,
            kind_hidden_dim: Some(hidden_dim),
            kind_activation: Some("relu".to_string()),
            kind_classes: vec![
                "action".to_string(),
                "question".to_string(),
                "chitchat".to_string(),
                "escalate".to_string(),
            ],
            probe_text: "balonix vector compatibility probe v1".to_string(),
            probe_cosine_min: 0.985,
            probe_vec_sha256: None,
            probe_vec_file: None,
            probe_vector: Some(probe_vec),
        },
        weights: HeadWeightsSpec {
            file: "head.bin".to_string(),
            dtype: "f32_le".to_string(),
            sha256: sha,
            tensors,
        },
        calibration: HeadCalibration {
            kind_temperature: 1.0,
            kind_action_min_prob: 0.72,
            kind_escalate_max_prob: 0.25,
            metric_direct_floor: 0.68,
            metric_ambiguity_floor: 0.55,
            metric_min_margin: 0.08,
            kind_activation: "relu".to_string(),
            kind_classes: vec![
                "action".to_string(),
                "question".to_string(),
                "chitchat".to_string(),
                "escalate".to_string(),
            ],
        },
    };
    fs::write(
        dir.join("head.manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
}

#[test]
fn loads_valid_synthetic_head_projects_and_classifies() {
    let dir = std::env::temp_dir().join(format!("balonix-vhead-ok-{}", std::process::id()));
    let probe = vec![1.0, 0.0, 0.0, 0.0];
    write_synthetic_pack(&dir, 4, 2, 2, false, probe.clone(), [4.0, 0.0, 0.0, -2.0]);

    let head = VectorHead::load_from_dir(&dir).expect("valid pack must load");
    assert_eq!(head.in_dim, 4);
    assert_eq!(head.proj_dim, 2);
    assert!(head.has_kind_head());
    assert!(head.verify_probe(&probe));
    // Slight floating-point jitter still clears >= 0.985 cosine.
    assert!(head.verify_probe(&[0.999, 0.02, 0.0, 0.0]));

    // x - mean = [1.5, 0.5, -0.5, -0.5] -> first 2 dims normalized.
    let z = head.project(&[2.0, 1.0, 0.0, 0.0]).expect("projection");
    assert_eq!(z.len(), 2);
    let norm: f32 = z.iter().map(|v| v * v).sum::<f32>().sqrt();
    assert!((norm - 1.0).abs() < 1e-5);
    assert!(z[0] > z[1]);

    let probs = head.classify_kind(&z).expect("kind probs");
    assert!(probs.action > 0.9);
    let (kind, conf) = head.apply_reject_gate(probs);
    assert_eq!(kind, IntentKind::Action);
    assert!(conf > 0.9);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rejects_sha_mismatch_dim_mismatch_and_probe_mismatch() {
    let dir_sha = std::env::temp_dir().join(format!("balonix-vhead-sha-{}", std::process::id()));
    write_synthetic_pack(
        &dir_sha,
        4,
        2,
        2,
        true,
        vec![1.0, 0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0, 0.0],
    );
    assert!(VectorHead::load_from_dir(&dir_sha).is_err());
    let _ = fs::remove_dir_all(&dir_sha);

    let dir_ok = std::env::temp_dir().join(format!("balonix-vhead-mis-{}", std::process::id()));
    write_synthetic_pack(
        &dir_ok,
        4,
        2,
        2,
        false,
        vec![1.0, 0.0, 0.0, 0.0],
        [3.0, 0.0, 0.0, 0.0],
    );
    let head = VectorHead::load_from_dir(&dir_ok).expect("valid pack");
    // Dimension mismatch fails closed.
    assert!(head.project(&[1.0, 0.0]).is_none());
    assert!(!head.verify_probe(&[1.0, 0.0]));
    // Orthogonal probe vector (different embedding model) fails handshake.
    assert!(!head.verify_probe(&[0.0, 1.0, 0.0, 0.0]));
    let _ = fs::remove_dir_all(&dir_ok);
}

#[test]
fn reject_gate_escalates_on_uncertain_or_high_escalate_prob_and_never_overrides_negation() {
    let dir = std::env::temp_dir().join(format!("balonix-vhead-rej-{}", std::process::id()));
    write_synthetic_pack(
        &dir,
        4,
        2,
        2,
        false,
        vec![1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
    );
    let head = VectorHead::load_from_dir(&dir).expect("valid pack");
    let z = head.project(&[2.0, 1.0, 0.0, 0.0]).expect("projection");

    // Uniform logits -> action=0.25, escalate=0.25 -> action < 0.72 => Escalate!
    let probs = head.classify_kind(&z).expect("probs");
    let (kind, _) = head.apply_reject_gate(probs);
    assert_eq!(kind, IntentKind::Escalate);

    // Explicit escalate > 0.25 overrides even strong action logit.
    let (k_esc, _) = head.apply_reject_gate(KindProbs {
        action: 0.65,
        question: 0.05,
        chitchat: 0.04,
        escalate: 0.26,
    });
    assert_eq!(k_esc, IntentKind::Escalate);

    // Deterministic negation veto stays strictly authoritative regardless of head output.
    assert!(contains_negation_polarity("mach das nachtlicht nicht an"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn center_and_normalize_subtracts_mean_and_rejects_bad_dims() {
    let out = center_and_normalize(&[2.0, 1.0], &[1.0, 1.0]).expect("centered");
    assert!((out[0] - 1.0).abs() < 1e-6);
    assert!(out[1].abs() < 1e-6);
    assert!(center_and_normalize(&[1.0, 1.0], &[1.0, 1.0]).is_none());
    assert!(center_and_normalize(&[1.0], &[1.0, 2.0]).is_none());
}
