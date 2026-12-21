//! Pure-Rust, 100%-safe cryptographic primitives for Plan 9 daemons.
//!
//! - Re-exports FIPS 180-4 SHA-256 from `crate::harness`.
//! - Implements RFC 2104 HMAC-SHA256.
//! - Implements constant-time slice comparison (`ct_eq`).
//! - Implements `SecretBytes` with zeroize-on-drop and redacted formatting.

pub use crate::harness::{sha256_bytes, sha256_hex};
use std::fmt;
use std::sync::atomic::{compiler_fence, Ordering};

const HMAC_BLOCK_SIZE: usize = 64;

/// Formats a 32-byte digest as lowercase hex.
pub fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:02x}", byte);
    }
    out
}

/// Decodes a lowercase/uppercase hex string into raw bytes.
pub fn hex_to_bytes(hex: &str) -> Result<Vec<u8>, String> {
    let trimmed = hex.trim();
    if !trimmed.len().is_multiple_of(2) {
        return Err("Hex-String muss eine gerade Länge haben.".to_string());
    }
    let mut out = Vec::with_capacity(trimmed.len() / 2);
    let raw = trimmed.as_bytes();
    for pair in raw.as_chunks::<2>().0 {
        let s = std::str::from_utf8(pair).map_err(|_| "Ungültiges UTF-8 im Hex-String.")?;
        let byte =
            u8::from_str_radix(s, 16).map_err(|_| format!("Ungültiges Hex-Byte »{}«.", s))?;
        out.push(byte);
    }
    Ok(out)
}

/// RFC 2104 HMAC-SHA256 returning 32 raw bytes.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut key_block = [0u8; HMAC_BLOCK_SIZE];
    if key.len() > HMAC_BLOCK_SIZE {
        let hashed = sha256_bytes(key);
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut i_pad = [0x36u8; HMAC_BLOCK_SIZE];
    let mut o_pad = [0x5cu8; HMAC_BLOCK_SIZE];
    for i in 0..HMAC_BLOCK_SIZE {
        i_pad[i] ^= key_block[i];
        o_pad[i] ^= key_block[i];
    }

    let mut inner = Vec::with_capacity(HMAC_BLOCK_SIZE + data.len());
    inner.extend_from_slice(&i_pad);
    inner.extend_from_slice(data);
    let inner_hash = sha256_bytes(&inner);

    let mut outer = Vec::with_capacity(HMAC_BLOCK_SIZE + 32);
    outer.extend_from_slice(&o_pad);
    outer.extend_from_slice(&inner_hash);
    let result = sha256_bytes(&outer);

    // Zero local temporary buffers containing key material.
    key_block.fill(0);
    i_pad.fill(0);
    o_pad.fill(0);
    inner.fill(0);
    compiler_fence(Ordering::SeqCst);

    result
}

/// RFC 2104 HMAC-SHA256 formatted as 64-char lowercase hex.
pub fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> String {
    bytes_to_hex(&hmac_sha256(key, data))
}

/// Constant-time equality comparison for equal-length byte slices.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    std::hint::black_box(diff) == 0
}

/// In-memory secret buffer that wipes its backing memory on drop and never prints plaintext.
#[derive(Clone, Default)]
pub struct SecretBytes(Vec<u8>);

impl SecretBytes {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Domain-separated 12-char fingerprint prefix (never exposes raw key or unsalted key hash).
    pub fn fingerprint_prefix(&self) -> String {
        const DOMAIN: &[u8] = b"balonix-factotum-fp-v1|";
        let mut buf = Vec::with_capacity(DOMAIN.len() + self.0.len());
        buf.extend_from_slice(DOMAIN);
        buf.extend_from_slice(&self.0);
        let hex = sha256_hex(&buf);
        buf.fill(0);
        compiler_fence(Ordering::SeqCst);
        hex.chars().take(12).collect()
    }
}

impl Drop for SecretBytes {
    fn drop(&mut self) {
        self.0.fill(0);
        std::hint::black_box(&self.0);
        compiler_fence(Ordering::SeqCst);
    }
}

impl fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl fmt::Display for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}
