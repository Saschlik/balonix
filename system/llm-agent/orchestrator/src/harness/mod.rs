//! BalonixOS 8-Layer Hybrid Agent Harness Architecture in Rust.
//!
//! 1. `layer1_weights`: Model Files, `WeightsSource` Trait, Dynamic VRAM Headroom Guard, SHA256 Locks.
//! 2. `layer2_runtime`: Out-of-Process Compute Worker, CUDA/Vulkan Auto-Detect, Home-Server Offload, Finish-to-Standby.
//! 3. `layer3_perception`: 100% Reactive Standby, Niri IPC, Android-Style Privacy Block-Out (`block-out-from`), Pain Memory.
//! 4. `layer4_scheduler`: 4-Stage Routing Cascade, `ConceptPlanner` Trait, Interactive A/B Disambiguation with Learning.
//! 5. `layer5_safety`: Neuro-Symbolic Safety Cage, Transparent AST Check, 4 Zones, Zero-Cost OS `Strg+Z` (Btrfs CoW).
//! 6. `layer6_talents`: Developer-Compiled Talents, Declarative Recipes, Atomic Bundled TL;DR Transactions.
//! 7. `layer7_memory`: Strict `~/.local/share/balonix/state/` Separation, Zero-Ghost Guarantee, A/B Preference Store.
//! 8. `layer8_ipc`: Real-Time Unix Socket, Unified Omni-Bar Protocol, Settings Controller.

pub mod feedback_memory;
pub mod flow_protection;
pub mod layer1_weights;
pub mod layer2_runtime;
pub mod layer3_perception;
pub mod layer4_intent;
pub mod layer4_scheduler;
pub mod layer5_safety;
pub mod layer6_talents;
pub mod layer7_memory;
pub mod layer8_ipc;
pub mod post_verify;
pub mod project_graph;
pub mod stage;

use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

fn is_valid_balonix_root(p: &std::path::Path) -> bool {
    p.exists() && (p.join("flake.nix").exists() || p.join("configs").exists())
}

fn cached_git_toplevel() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    type GitRootCache = Option<(PathBuf, Option<PathBuf>)>;
    static CACHE: OnceLock<Mutex<GitRootCache>> = OnceLock::new();
    let slot = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = slot.lock() {
        if let Some((cached_cwd, cached_root)) = guard.as_ref() {
            if *cached_cwd == cwd {
                return cached_root.clone();
            }
        }
    }
    let probed = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
        .filter(|p| is_valid_balonix_root(p));
    if let Ok(mut guard) = slot.lock() {
        *guard = Some((cwd, probed.clone()));
    }
    probed
}

/// Dynamically resolves the true BalonixOS repository / installation root directory.
/// Never assumes fixed paths like `~/balonixOS`!
pub fn resolve_balonix_root(home_dir: &str) -> PathBuf {
    // 1. Explicit environment variables take top priority (always read dynamically for test isolation)
    if let Ok(val) = std::env::var("BALONIX_ROOT") {
        let p = PathBuf::from(val);
        if is_valid_balonix_root(&p) {
            return p;
        }
    }
    if let Ok(val) = std::env::var("BALONIX_DIR") {
        let p = PathBuf::from(val);
        if is_valid_balonix_root(&p) {
            return p;
        }
    }

    // 2. Query cached git toplevel if we are inside a working tree
    if let Some(p) = cached_git_toplevel() {
        return p;
    }

    // 3. Candidate search paths
    let candidates = [
        PathBuf::from(home_dir).join("balonixOS"),
        PathBuf::from(home_dir).join("Projects/balonixOS"),
        PathBuf::from("/etc/nixos"),
        PathBuf::from(home_dir).join(".config/balonixOS"),
    ];

    for c in candidates {
        if is_valid_balonix_root(&c) {
            return c;
        }
    }

    PathBuf::from(home_dir).join("balonixOS")
}

/// Dynamically resolves the user's runtime directory (`$XDG_RUNTIME_DIR`),
/// falling back to `/run/user/<UID>` dynamically extracted from process metadata.
pub fn get_user_runtime_dir() -> String {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !dir.is_empty() {
            return dir;
        }
    }

    use std::os::unix::fs::MetadataExt;
    let uid = std::fs::metadata("/proc/self")
        .map(|m| m.uid())
        .unwrap_or(1000);
    format!("/run/user/{}", uid)
}

/// Pure-Rust, zero-dependency FIPS 180-4 SHA-256 digest (raw 32-byte array).
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for block in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, &word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut digest = [0u8; 32];
    for (idx, word) in h.into_iter().enumerate() {
        digest[idx * 4..idx * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// Pure-Rust, zero-dependency FIPS 180-4 SHA-256 hex digest (lowercase).
/// Used for bit-exact catalog/index drift detection (`catalog_sha256`, `bin_sha256`)
/// and `.desktop` application inventory fingerprinting across all BalonixOS machines.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for byte in sha256_bytes(data) {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:02x}", byte);
    }
    out
}

/// Pure-Rust, zero-dependency RFC 4648 Base64 encoder (used for multimodal JPEG payloads).
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0usize;
    while i < input.len() {
        let b0 = input[i] as u32;
        let b1 = if i + 1 < input.len() {
            input[i + 1] as u32
        } else {
            0
        };
        let b2 = if i + 2 < input.len() {
            input[i + 2] as u32
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if i + 1 < input.len() {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if i + 2 < input.len() {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
        i += 3;
    }
    out
}

/// Dynamically resolves the full path to a system binary (e.g., bash, python3, systemctl, niri, wpctl).
/// Prefers `/run/current-system/sw/bin/<name>` on NixOS to ensure service execution works even with minimal PATH.
pub fn resolve_system_bin(name: &str) -> String {
    let sw_path = format!("/run/current-system/sw/bin/{}", name);
    if std::path::Path::new(&sw_path).exists() {
        return sw_path;
    }
    if let Ok(user) = std::env::var("USER") {
        let user_profile = format!("/etc/profiles/per-user/{}/bin/{}", user, name);
        if std::path::Path::new(&user_profile).exists() {
            return user_profile;
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let nix_profile = format!("{}/.nix-profile/bin/{}", home, name);
        if std::path::Path::new(&nix_profile).exists() {
            return nix_profile;
        }
    }
    let usr_path = format!("/usr/bin/{}", name);
    if std::path::Path::new(&usr_path).exists() {
        return usr_path;
    }
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::{base64_encode, sha256_hex};

    #[test]
    fn sha256_hex_matches_fips_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn base64_encode_matches_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn resolve_balonix_root_respects_dynamic_env_override() {
        let tmp = std::env::temp_dir().join(format!("balonix-root-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("configs")).unwrap();
        let prev = std::env::var_os("BALONIX_ROOT");
        std::env::set_var("BALONIX_ROOT", &tmp);
        assert_eq!(super::resolve_balonix_root("/nonexistent"), tmp);
        match prev {
            Some(v) => std::env::set_var("BALONIX_ROOT", v),
            None => std::env::remove_var("BALONIX_ROOT"),
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
