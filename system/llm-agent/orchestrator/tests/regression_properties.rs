//! Property-based regression suite.
//!
//! Every property in this file is the *general law* behind a bug that was once
//! fixed with a single example (see `docs/audits/property-test-coverage.md` for
//! the mapping). Instead of asserting one input, we assert the invariant over
//! generated inputs, so the same class of bug cannot come back through a
//! different door.
//!
//! Run with: `cargo test --test regression_properties`

use balonixos_orchestrator::engine::shm::{compute_crc32, SharedMemoryRing, ShmSlotHeader};
use balonixos_orchestrator::engine::tools::SecureFileHarness;
use balonixos_orchestrator::harness::layer6_talents::apps::{
    is_protected_app_id_in, is_protected_comm_in,
};
use balonixos_orchestrator::harness::layer6_talents::schedule::parse::{
    compute_next_clock_epoch, parse_schedule_time, LocalClock,
};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static CASE: AtomicU64 = AtomicU64::new(0);

/// Self-cleaning unique directory (tests run in parallel, so every case needs
/// its own name).
struct TempHome(PathBuf);

impl TempHome {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "balonix_prop_{}_{}_{}",
            tag,
            std::process::id(),
            CASE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("create temp home");
        Self(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn current_umask() -> u32 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Umask:"))
                .and_then(|l| u32::from_str_radix(l.split_whitespace().nth(1)?, 8).ok())
        })
        .unwrap_or(0o022)
}

// ─────────────────────────────────────────────────────────────────────────────
// Engine / SHM: "payload CRC32 integrity" (fix 94fa80fb, F-101)
// ─────────────────────────────────────────────────────────────────────────────

/// Independent bit-by-bit reference implementation of IEEE 802.3 CRC32.
fn reference_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// The table-driven CRC must agree with the mathematical definition for
    /// *every* byte sequence, not just the ones we happened to test.
    #[test]
    fn prop_crc32_matches_bitwise_reference(data in prop::collection::vec(any::<u8>(), 0..4096)) {
        prop_assert_eq!(compute_crc32(&data), reference_crc32(&data));
    }

    /// A CRC32 detects every single-bit error. Fixing a corrupted slot must
    /// therefore never be able to masquerade as a valid payload.
    #[test]
    fn prop_crc32_detects_every_single_bit_flip(
        data in prop::collection::vec(any::<u8>(), 1..1024),
        idx in any::<prop::sample::Index>(),
        bit in 0u8..8,
    ) {
        let mut corrupted = data.clone();
        let i = idx.index(data.len());
        corrupted[i] ^= 1 << bit;
        prop_assert_ne!(compute_crc32(&data), compute_crc32(&corrupted),
            "CRC32 failed to detect flip of bit {} in byte {}", bit, i);
    }

    /// Write/read roundtrip: the ring must return exactly the bytes that were
    /// written, with a matching length and checksum in the slot header.
    #[test]
    fn prop_shm_roundtrip_preserves_payload(data in prop::collection::vec(any::<u8>(), 0..4096)) {
        let capacity = 64 * 1024;
        let name = format!("/balonix_prop_rt_{}_{}", std::process::id(), CASE.fetch_add(1, Ordering::Relaxed));
        let shm = SharedMemoryRing::create_or_open(&name, capacity, true).expect("create shm");
        let offset = shm.write_slot(7, &data).expect("write slot");
        let (hdr, payload) = shm.read_slot(offset).expect("read slot");
        prop_assert_eq!(hdr.slot_magic, 0x534C_4F54);
        prop_assert_eq!(hdr.slot_type, 7);
        prop_assert_eq!(hdr.payload_len as usize, data.len());
        prop_assert_eq!(hdr.crc32, compute_crc32(&data));
        prop_assert_eq!(payload, data);
    }

    /// Any corruption of a committed payload must be rejected on read
    /// (F-101: CRC mismatch), never silently returned to the caller.
    #[test]
    fn prop_shm_corrupted_payload_is_rejected(
        data in prop::collection::vec(any::<u8>(), 1..4096),
        idx in any::<prop::sample::Index>(),
    ) {
        let capacity = 64 * 1024;
        let name = format!("/balonix_prop_crc_{}_{}", std::process::id(), CASE.fetch_add(1, Ordering::Relaxed));
        let shm = SharedMemoryRing::create_or_open(&name, capacity, true).expect("create shm");
        let offset = shm.write_slot(3, &data).expect("write slot");

        let ring_offset = (offset as usize) % capacity;
        let payload_start = (ring_offset + std::mem::size_of::<ShmSlotHeader>()) % capacity;
        let i = idx.index(data.len());
        unsafe { *shm.data_ptr().add((payload_start + i) % capacity) ^= 0xFF; }

        let err = shm.read_slot(offset).unwrap_err();
        prop_assert!(format!("{}", err).contains("CRC32"), "unexpected error: {}", err);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Secure file I/O: O_NOFOLLOW + umask-correct atomic replace (fix 94fa80fb,
// 7e2206d5, F-64/F-83/F-90/F-104/F-107)
// ─────────────────────────────────────────────────────────────────────────────

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// Whatever text we write must come back unchanged, and the created file
    /// mode must be exactly base_mode & !umask (no global umask mutation).
    #[test]
    fn prop_secure_write_read_roundtrip(
        content in ".{0,300}",
        name in "[A-Za-z][A-Za-z0-9_]{0,12}",
    ) {
        let dir = TempHome::new("secure");
        let path = dir.path().join(format!("{}.txt", name));
        SecureFileHarness::secure_write(&path, &content).expect("secure write");
        let back = SecureFileHarness::secure_read(&path).expect("secure read");
        prop_assert_eq!(back, content.clone());

        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let base = if content.starts_with("#!") { 0o777 } else { 0o666 };
        prop_assert_eq!(mode, base & !current_umask());
    }

    /// A symlink is never followed, no matter its name: both read and write
    /// must fail and the real target must stay untouched.
    #[test]
    fn prop_secure_io_never_follows_symlinks(
        name in "[A-Za-z][A-Za-z0-9_]{0,12}",
        content in ".{0,100}",
    ) {
        let dir = TempHome::new("nofollow");
        let real = dir.path().join(format!("{}_real.txt", name));
        let link = dir.path().join(format!("{}_link.txt", name));
        std::fs::write(&real, content.as_str()).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        prop_assert!(SecureFileHarness::secure_read(&link).is_err());
        prop_assert!(SecureFileHarness::secure_write(&link, "hijacked").is_err());
        prop_assert_eq!(std::fs::read_to_string(&real).unwrap(), content);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Schedule parsing: timezone slot + calendar add parsing (fix 4b8c4738,
// 76433ae9)
// ─────────────────────────────────────────────────────────────────────────────

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// No input may panic, and every accepted time must land in the future,
    /// at most 30 days out (the documented relative-duration horizon).
    #[test]
    fn prop_schedule_parse_is_total_and_bounded(
        spec in ".{0,120}",
        force_daily in any::<bool>(),
        now_epoch in 0u64..4_000_000_000u64,
        h in 0u8..24, m in 0u8..60, s in 0u8..60,
    ) {
        let clock = LocalClock { hour: h, minute: m, second: s };
        if let Ok(parsed) = parse_schedule_time(&spec, force_daily, now_epoch, clock) {
            prop_assert!(parsed.next_run_epoch > now_epoch);
            prop_assert!(parsed.next_run_epoch <= now_epoch + 30 * 86_400);
        }
    }

    /// `HH:MM` is accepted iff it is a real clock time (h < 24, m < 60).
    #[test]
    fn prop_hh_mm_accepts_exactly_valid_clocks(h in 0u8..=255, m in 0u8..=255, force_daily in any::<bool>()) {
        let spec = format!("{}:{}", h, m);
        let res = parse_schedule_time(
            &spec,
            force_daily,
            1_000_000,
            LocalClock { hour: 12, minute: 0, second: 0 },
        );
        prop_assert_eq!(res.is_ok(), h < 24 && m < 60);
    }

    /// The next clock occurrence is always in (now, now + 24h] – never in the
    /// past and never more than one day away (DST-free invariant of the slot).
    #[test]
    fn prop_next_clock_epoch_is_within_one_day(
        now in 0u64..4_000_000_000u64,
        h in 0u8..24, m in 0u8..60,
        ch in 0u8..24, cm in 0u8..60, cs in 0u8..60,
    ) {
        let next = compute_next_clock_epoch(now, LocalClock { hour: ch, minute: cm, second: cs }, h, m);
        prop_assert!(next > now);
        prop_assert!(next <= now + 86_400);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Protected-apps guard: punctuation/filler hardening (fix e9e72d35, 2b5cabbd)
// ─────────────────────────────────────────────────────────────────────────────

const PROTECTED: &[&str] = &["ghostty", "herdr", "balonixos-orchestrator"];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// Wrapper suffixes, leading dots and arbitrary casing never weaken the
    /// guard (Nix wrappers and kernel comm truncation are the normal case).
    #[test]
    fn prop_protected_comm_survives_wrapper_and_dots(
        idx in 0usize..PROTECTED.len(),
        suffix in prop::sample::select(vec!["", "-wrapped", "-wrapper", "-wrappe"]),
        dots in 0usize..3,
        upper in any::<bool>(),
    ) {
        let name = PROTECTED[idx];
        let mut comm = format!("{}{}{}", ".".repeat(dots), name, suffix);
        if upper { comm = comm.to_uppercase(); }
        prop_assert!(is_protected_comm_in(&comm, PROTECTED), "comm lost protection: {}", comm);
    }

    /// Surrounding punctuation (app_id separators, quotes, brackets) must not
    /// hide a protected segment inside an app_id.
    #[test]
    fn prop_protected_app_id_survives_punctuation(
        idx in 0usize..PROTECTED.len(),
        prefix in "[.:_/ ()!?\\[\\]-]{0,10}",
        suffix in "[.:_/ ()!?\\[\\]-]{0,10}",
        upper in any::<bool>(),
    ) {
        let name = PROTECTED[idx];
        let n = if upper { name.to_uppercase() } else { name.to_string() };
        let app_id = format!("{}{}{}", prefix, n, suffix);
        prop_assert!(is_protected_app_id_in(&app_id, PROTECTED), "app_id lost protection: {}", app_id);
    }

    /// Short names never prefix-match: a one-letter comm must not "recognize"
    /// every protected app (the guard would then be a lie, not a guard).
    #[test]
    fn prop_short_comm_never_prefix_matches(s in "[a-z]{0,5}") {
        prop_assume!(!PROTECTED.contains(&s.as_str()));
        prop_assert!(!is_protected_comm_in(&s, PROTECTED), "short comm spuriously matched: {:?}", s);
    }
}
