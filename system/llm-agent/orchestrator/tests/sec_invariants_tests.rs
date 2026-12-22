//! Pure regression tests reproducing audit counterexamples from
//! `docs/audits/IMPLICIT_INVARIANTS_AUDIT_2026-12-17.md` & `docs/audits/balo-full-review-2026-12.md`.
//! Zero side effects on user state or desktop applications (R-05).

use balonixos_orchestrator::engine::tools::SecureFileHarness;
use balonixos_orchestrator::harness::feedback_memory::{FeedbackKind, FeedbackMemoryStore};
use balonixos_orchestrator::harness::layer5_safety::desktop_undo::DesktopUndoStack;
use balonixos_orchestrator::harness::layer5_safety::landlock::{
    probe_abi_version, LandlockProfile,
};
use balonixos_orchestrator::harness::layer5_safety::{
    state_io, CognitiveMode, SafetyCage, SafetyZone, UndoTransaction, ZeroCostUndoManager,
};
use balonixos_orchestrator::harness::layer7_memory::{FinishedStandbyJob, MemoryStore};
use balonixos_orchestrator::intent::Intent;
use balonixos_orchestrator::plan9::plumber::color::parse_color;
use balonixos_orchestrator::plan9::plumber::{
    execute_verdict, route_message, PlumbMessage, PlumbVerdict,
};
use balonixos_orchestrator::plan9::venti::VentiStore;
use balonixos_orchestrator::validator;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempHome(PathBuf);

impl TempHome {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "balonix_sec_inv_{}_{}_{}",
            tag,
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> &PathBuf {
        &self.0
    }
    fn str(&self) -> String {
        self.0.to_string_lossy().to_string()
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_intent(skill: &str, params: &[(&str, serde_json::Value)]) -> Intent {
    let mut map = HashMap::new();
    for (k, v) in params {
        map.insert((*k).to_string(), v.clone());
    }
    Intent {
        skill: skill.to_string(),
        version: "1".to_string(),
        params: map,
    }
}

#[test]
fn inv_p01_path_zone_uses_case_insensitive_components() {
    assert_eq!(
        SafetyCage::classify_path_zone("~/diskothek/urlaub.jpg"),
        SafetyZone::GreenInstant
    );
    assert_eq!(
        SafetyCage::classify_path_zone("experience/platforms/web"),
        SafetyZone::GreenInstant
    );
    assert_eq!(
        SafetyCage::classify_path_zone("~/Dokumente/luks-guide.md"),
        SafetyZone::GreenInstant
    );
    assert_eq!(
        SafetyCage::classify_path_zone("~/balonixOS/platform"),
        SafetyZone::BlackForbidden
    );
    assert_eq!(
        SafetyCage::classify_path_zone("~/balonixOS/PLATFORM/boot/x.nix"),
        SafetyZone::BlackForbidden
    );
    assert_eq!(
        SafetyCage::classify_path_zone("~/balonixOS/level0-secrets"),
        SafetyZone::BlackForbidden
    );
    assert_eq!(
        SafetyCage::classify_path_zone("~/balonixOS/disko.nix"),
        SafetyZone::BlackForbidden
    );
    assert_eq!(
        SafetyCage::classify_path_zone("~/balonixOS/settings/a.nix"),
        SafetyZone::YellowBundledDiff
    );
}

#[test]
fn inv_p02_resolve_safe_user_path_rejects_dangling_and_missing_home() {
    let home = TempHome::new("p02");
    assert!(SafetyCage::resolve_safe_user_path(
        &home.path().join("does-not-exist").to_string_lossy(),
        "~/foo.txt",
        false
    )
    .is_err());

    let dangling = home.path().join("dangling.txt");
    symlink(home.path().join("nowhere.txt"), &dangling).unwrap();
    assert!(SafetyCage::resolve_safe_user_path(&home.str(), "~/dangling.txt", false).is_err());
}

#[test]
fn inv_p03_g03_firewall_validates_all_pipe_segments() {
    assert!(SafetyCage::gate_post_llm_tool_call(
        "read file",
        "file read /tmp/safe.txt | ~/.ssh/id_ed25519",
        "",
        CognitiveMode::StandardSovereign
    )
    .is_some());
    assert!(SafetyCage::gate_post_llm_tool_call(
        "read web",
        "web read https://nixos.org/manual | http://127.0.0.1:8080/admin",
        "",
        CognitiveMode::StandardSovereign
    )
    .is_some());
    assert!(SafetyCage::gate_post_llm_tool_call(
        "summarize doc",
        "summarize ~/Dokumente/notiz..md | kurz fassen",
        "",
        CognitiveMode::StandardSovereign
    )
    .is_none());
}

#[test]
fn inv_p04_p05_g04_g05_validator_enforces_single_fence_and_types() {
    let abs_secret = make_intent(
        "ModifyDeclarativeConfig",
        &[
            ("file", json!("~/balonixOS/level0-secrets/agenix/x.nix")),
            ("action", json!("set")),
            ("snippet", json!("{}")),
        ],
    );
    assert!(!validator::validate(&abs_secret).valid);

    let flake = make_intent(
        "ModifyDeclarativeConfig",
        &[
            ("file", json!("flake.nix")),
            ("action", json!("set")),
            ("snippet", json!("services.printing.enable = true;")),
        ],
    );
    assert!(!validator::validate(&flake).valid);

    let wrong_type = make_intent("ConfigureAudio", &[("profile", json!(5))]);
    assert!(!validator::validate(&wrong_type).valid);

    let spaced_key = make_intent(
        "ConfigureNiriKdl",
        &[
            ("target", json!("keybinds")),
            ("action", json!("add")),
            ("kdl_snippet", json!("Mod + Return { spawn \"obs\"; }")),
        ],
    );
    assert!(!validator::validate(&spaced_key).valid);

    let rm_spawn = make_intent(
        "ConfigureNiriKdl",
        &[
            ("target", json!("keybinds")),
            ("action", json!("add")),
            (
                "kdl_snippet",
                json!("Mod+X { spawn \"rm\" \"-rf\" \"~/Dokumente\"; }"),
            ),
        ],
    );
    assert!(!validator::validate(&rm_spawn).valid);
}

#[test]
fn inv_p06_p07_private_write_mode_0600_and_write_fence() {
    let home = TempHome::new("p06");
    let h = home.str();
    for forbidden in [
        format!("{}/.bashrc", h),
        format!("{}/.config/autostart/evil.desktop", h),
        format!("{}/.config/systemd/user/evil.service", h),
        format!("{}/.ssh/id_ed25519", h),
    ] {
        assert!(
            SafetyCage::is_forbidden_user_write_target(&h, &forbidden),
            "expected forbidden: {}",
            forbidden
        );
    }

    let ok_file = home.path().join("note.txt");
    SecureFileHarness::secure_write_private(&ok_file, "hello").unwrap();
    let mode = fs::metadata(&ok_file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);

    // Parent symlink must be rejected by secure_write_private (O_NOFOLLOW on parent fd).
    let real_dir = home.path().join("real");
    fs::create_dir_all(&real_dir).unwrap();
    let link_dir = home.path().join("link");
    symlink(&real_dir, &link_dir).unwrap();
    assert!(SafetyCage::has_symlink_ancestor_under(
        &h,
        &link_dir.join("x.txt")
    ));
    assert!(SecureFileHarness::secure_write_private(&link_dir.join("x.txt"), "nope").is_err());
}

#[test]
fn inv_p08_p09_undo_blocks_vaults_and_ancestor_symlinks() {
    let home = TempHome::new("p08_p09");
    let mgr = ZeroCostUndoManager::new(&home.str());

    // INV-P09: create_snapshot refuses vault target.
    fs::create_dir_all(home.path().join(".ssh")).unwrap();
    let fake_key = home.path().join(".ssh/id_dummy");
    fs::write(&fake_key, "dummy").unwrap();
    assert!(mgr
        .create_snapshot("probe", std::slice::from_ref(&fake_key))
        .is_err());

    // INV-P08: create_snapshot AND undo_last refuse ancestor symlink into .config/autostart.
    fs::create_dir_all(home.path().join(".config/autostart")).unwrap();
    fs::create_dir_all(home.path().join("Dokumente")).unwrap();
    let link = home.path().join("Dokumente/proj");
    symlink(home.path().join(".config/autostart"), &link).unwrap();
    let target = link.join("note.md");
    fs::write(&target, "alt").unwrap();
    assert!(mgr
        .create_snapshot("probe", std::slice::from_ref(&target))
        .is_err());

    // Seed poisoned history directly to verify undo_last Phase 1 also rejects it.
    let hist_dir = home.path().join(".local/share/balonix/state/undo_stack");
    let tx_dir = hist_dir.join("tx_evil");
    fs::create_dir_all(&tx_dir).unwrap();
    let bak = tx_dir.join("0_note.md");
    fs::write(&bak, "alt").unwrap();
    let poisoned = json!([{
        "tx_id": "tx_evil",
        "timestamp_epoch": 100,
        "epoch_ms": 100000,
        "summary": "evil",
        "files": [{
            "original_path": target.to_string_lossy(),
            "backup_reflink_path": bak.to_string_lossy(),
            "created": false
        }]
    }]);
    state_io::atomic_write_private(
        &hist_dir.join("undo_history.json"),
        poisoned.to_string().as_bytes(),
    )
    .unwrap();
    fs::write(&target, "neu").unwrap();
    assert!(mgr.undo_last().is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), "neu");
}

#[test]
fn inv_l06_and_inv_p10_plumber_utf8_and_symlink_safety() {
    assert!(parse_color("#aä").is_none());

    let home = TempHome::new("p10");
    fs::create_dir_all(home.path().join(".ssh")).unwrap();
    let secret = home.path().join(".ssh/id_ed25519");
    fs::write(&secret, "dummy").unwrap();
    fs::create_dir_all(home.path().join("Pictures")).unwrap();
    symlink(home.path().join(".ssh"), home.path().join("Pictures/link")).unwrap();

    let msg = PlumbMessage {
        src: "test".into(),
        dst: None,
        wdir: None,
        kind: None,
        data: home
            .path()
            .join("Pictures/link/id_ed25519")
            .to_string_lossy()
            .into(),
        dry_run: true,
    };
    assert!(matches!(
        route_message(&home.str(), &msg, None),
        PlumbVerdict::BlockedForbiddenPath { .. }
    ));

    // execute_verdict re-checks SSRF and canonical path zones even for crafted verdicts.
    let bad_url = PlumbVerdict::Routed {
        tier: 1,
        port_id: "web_open".into(),
        label_de: "web".into(),
        target: "http://127.0.0.1:8080/".into(),
        preview_de: "x".into(),
        color: None,
        line: None,
        column: None,
        score: None,
    };
    assert!(execute_verdict(&home.str(), &bad_url, false).is_err());
}

#[test]
fn inv_ssrf_blocks_obfuscated_and_mapped_ipv6() {
    for bad in [
        "http://2130706433/",
        "http://0x7f000001/",
        "http://0x7f.0.0.1/",
        "http://0177.0.0.1/",
        "http://127.1/",
        "http://[::ffff:127.0.0.1]/",
        "http://[::ffff:7f00:1]/",
        "http://[::127.0.0.1]/",
        "http://[64:ff9b::127.0.0.1]/",
        "http://[fe80::1%25eth0]/",
        "http://evil.com\\@127.0.0.1/",
    ] {
        assert!(
            SafetyCage::validate_public_web_url(bad).is_err(),
            "SSRF bypass allowed: {}",
            bad
        );
    }
    assert!(SafetyCage::validate_public_web_url("https://nixos.org/manual").is_ok());
}

#[test]
fn inv_power_confirm_token_is_scoped_and_single_use() {
    let home = TempHome::new("power");
    SafetyCage::issue_power_confirm_token(&home.str(), "suspend");
    assert!(!SafetyCage::has_valid_power_confirm_token(
        &home.str(),
        "suspend"
    ));

    // Forged token without nonce or with excessive TTL must be rejected.
    let token_path = home
        .path()
        .join(".local/share/balonix/state/pending_power_confirm.json");
    let now = state_io::now_epoch_secs();
    let forged = json!({"action": "reboot", "expires_epoch": now + 99999});
    state_io::atomic_write_private(&token_path, forged.to_string().as_bytes()).unwrap();
    assert!(!SafetyCage::has_valid_power_confirm_token(
        &home.str(),
        "reboot"
    ));

    SafetyCage::issue_power_confirm_token(&home.str(), "reboot");
    assert!(!SafetyCage::has_valid_power_confirm_token(
        &home.str(),
        "poweroff"
    ));
    assert!(SafetyCage::has_valid_power_confirm_token(
        &home.str(),
        "reboot"
    ));

    // Concurrent consume: exactly one caller wins.
    let barrier = Arc::new(Barrier::new(8));
    let wins = Arc::new(AtomicU64::new(0));
    let mut handles = Vec::new();
    for _ in 0..8 {
        let h = home.str();
        let b = Arc::clone(&barrier);
        let w = Arc::clone(&wins);
        handles.push(thread::spawn(move || {
            b.wait();
            if SafetyCage::consume_power_confirm_token(&h, "reboot").is_ok() {
                w.fetch_add(1, Ordering::Relaxed);
            }
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(wins.load(Ordering::Relaxed), 1);
    assert!(!SafetyCage::has_valid_power_confirm_token(
        &home.str(),
        "reboot"
    ));
}

#[test]
fn inv_s01_s02_s03_memory_store_ids_corrupt_and_single_delivery() {
    let home = TempHome::new("mem");
    let store = MemoryStore::new(&home.str());

    let a = store.record_ab_choice("eins", "t1", "L1");
    let b = store.record_ab_choice("zwei", "t2", "L2");
    let c = store.record_ab_choice("drei", "t3", "L3");
    assert_eq!(
        (a.id, b.id, c.id),
        ("ab_1".into(), "ab_2".into(), "ab_3".into())
    );
    assert!(store.delete_ab_preference("ab_2"));
    let d = store.record_ab_choice("vier", "t4", "L4");
    assert_ne!(d.id, "ab_3");
    assert_eq!(d.id, "ab_4");

    // Corrupt state file is preserved, never silently wiped.
    fs::write(store.config_path(), "{broken json").unwrap();
    let _cfg = store.load_config();
    let preserved = fs::read_dir(&store.state_dir).unwrap().flatten().any(|e| {
        e.file_name()
            .to_string_lossy()
            .contains("harness_config.json.corrupt-")
    });
    assert!(preserved, "corrupt harness_config.json must be preserved");

    // Concurrent job claim: exact-once delivery.
    let jobs = vec![FinishedStandbyJob {
        job_id: "j1".into(),
        prompt: "p".into(),
        response_summary: "r".into(),
        timestamp_epoch: state_io::now_epoch_secs(),
        delivered_to_ui: false,
    }];
    state_io::atomic_write_private(
        &store.finished_jobs_path(),
        serde_json::to_string(&jobs).unwrap().as_bytes(),
    )
    .unwrap();
    let barrier = Arc::new(Barrier::new(8));
    let claimed = Arc::new(AtomicU64::new(0));
    let mut handles = Vec::new();
    for _ in 0..8 {
        let h = home.str();
        let b = Arc::clone(&barrier);
        let cl = Arc::clone(&claimed);
        handles.push(thread::spawn(move || {
            let s = MemoryStore::new(&h);
            b.wait();
            if s.pop_undelivered_finished_job().is_some() {
                cl.fetch_add(1, Ordering::Relaxed);
            }
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(claimed.load(Ordering::Relaxed), 1);
}

#[test]
fn inv_s04_s05_concurrent_feedback_and_undo_preserve_all_entries() {
    let home = TempHome::new("concurrent_state");
    let fb = FeedbackMemoryStore::new(&home.str());
    fs::write(fb.memory_path(), "{corrupt").unwrap();
    assert!(fb.load_entries().is_empty());
    let preserved = fs::read_dir(fb.memory_path().parent().unwrap())
        .unwrap()
        .flatten()
        .any(|e| {
            e.file_name()
                .to_string_lossy()
                .contains("feedback_memory.json.corrupt-")
        });
    assert!(preserved);

    let labels = [
        ("alpha klang", "Tonprofil Alpha"),
        ("bravo helligkeit", "Monitor Bravo"),
        ("charlie netzwerk", "WLAN Charlie"),
        ("delta drucker", "Druckjob Delta"),
        ("echo kamera", "Webcam Echo"),
        ("foxtrot fenster", "Layout Foxtrot"),
        ("golf kalender", "Termin Golf"),
        ("hotel musik", "Player Hotel"),
    ];
    let barrier = Arc::new(Barrier::new(8));
    let mut fb_handles = Vec::new();
    for (phrase, summary) in labels {
        let h = home.str();
        let b = Arc::clone(&barrier);
        fb_handles.push(thread::spawn(move || {
            let s = FeedbackMemoryStore::new(&h);
            b.wait();
            s.record_contradiction(FeedbackKind::Undone, phrase, summary, None, None)
                .expect("must persist");
        }));
    }
    for h in fb_handles {
        h.join().unwrap();
    }
    assert_eq!(fb.load_entries().len(), 8);

    // Honest Result: if target path is a directory so atomic rename fails, return None.
    let bad_home = TempHome::new("fb_fail");
    let bad_fb = FeedbackMemoryStore::new(&bad_home.str());
    fs::create_dir_all(bad_fb.memory_path()).unwrap();
    assert!(bad_fb
        .record_contradiction(
            FeedbackKind::Undone,
            "nachtlicht warm",
            "Nachtlicht",
            None,
            None
        )
        .is_none());

    // INV-S05: 8 concurrent undo snapshots must all remain in undo_history.json.
    let barrier2 = Arc::new(Barrier::new(8));
    let mut undo_handles = Vec::new();
    for i in 0..8 {
        let h = home.str();
        let hp = home.path().clone();
        let b = Arc::clone(&barrier2);
        undo_handles.push(thread::spawn(move || {
            let f = hp.join(format!("file_{}.txt", i));
            fs::write(&f, "x").unwrap();
            let mgr = ZeroCostUndoManager::new(&h);
            b.wait();
            mgr.record_created_paths(&format!("snap {}", i), &[f])
                .expect("record created");
        }));
    }
    for h in undo_handles {
        h.join().unwrap();
    }
    let mgr = ZeroCostUndoManager::new(&home.str());
    assert_eq!(mgr.load_history().len(), 8);
}

#[test]
fn inv_f03_s11_venti_non_clobbering_and_concurrent_seals() {
    let home = TempHome::new("venti");
    let store = VentiStore::new(home.path().join("store"));
    let src = home.path().join("src");
    let out = home.path().join("out");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&out).unwrap();
    fs::write(src.join("doc.txt"), "safe content").unwrap();

    // Concurrent seals must reserve distinct snapshot IDs and valid JSON.
    let barrier = Arc::new(Barrier::new(4));
    let mut handles = Vec::new();
    for i in 0..4 {
        let store_dir = home.path().join("store");
        let src_c = src.clone();
        let b = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            let st = VentiStore::new(store_dir);
            b.wait();
            st.seal(&src_c, &format!("seal {}", i), None).unwrap().id
        }));
    }
    let ids: HashSet<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(ids.len(), 4);

    // Dangling symlink at `doc_restored.txt` must NOT be followed or created through.
    let dangling_target = home.path().join("outside_target.txt");
    symlink(&dangling_target, out.join("doc_restored.txt")).unwrap();
    let snap_id = ids.into_iter().next().unwrap();
    let restored = store.restore(&snap_id, "doc.txt", &out).unwrap();
    assert_ne!(restored, out.join("doc_restored.txt"));
    assert!(!dangling_target.exists());
    assert_eq!(fs::read_to_string(&restored).unwrap(), "safe content");
}

#[test]
fn desktop_undo_preserves_corrupt_and_sets_epoch_ms() {
    let home = TempHome::new("du");
    let stack = DesktopUndoStack::new(&home.str());
    let state_dir = home.path().join(".local/share/balonix/state");
    fs::write(state_dir.join("desktop_undo.json"), "{broken").unwrap();
    assert!(stack.load().is_empty());
    let preserved = fs::read_dir(&state_dir).unwrap().flatten().any(|e| {
        e.file_name()
            .to_string_lossy()
            .contains("desktop_undo.json.corrupt-")
    });
    assert!(preserved);

    stack.push("audio", "test", json!({"volume": 0.5})).unwrap();
    let entry = stack.peek().unwrap();
    assert!(entry.epoch_ms.is_some());
    assert_eq!(entry.epoch_millis() / 1000, entry.epoch);

    let legacy_tx = UndoTransaction {
        tx_id: "tx_legacy".into(),
        timestamp_epoch: 1_700_000_000,
        epoch_ms: None,
        summary: "legacy".into(),
        files: Vec::new(),
    };
    assert_eq!(legacy_tx.epoch_millis(), 1_700_000_000_000);
}

#[test]
fn inv_sb01_landlock_refuses_sensitive_workdir() {
    if probe_abi_version().is_none() {
        return;
    }
    let home = TempHome::new("landlock");
    let ssh_dir = home.path().join(".ssh");
    fs::create_dir_all(&ssh_dir).unwrap();
    let prof = LandlockProfile {
        workdir: ssh_dir,
        extra_ro: Vec::new(),
        extra_rw: Vec::new(),
        deny_git_hooks: true,
    };
    assert!(prof.build_ruleset_fd().is_err());
}
