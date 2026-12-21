//! `balo-factotum` — 100 % deterministischer Zero-Trust-Key-Broker (Plan 9 × BalonixOS).
//!
//! STRIKTE INVARIANTEN:
//! - KEIN LLM, KEINE KI im Krypto- oder Entscheidungspfad.
//! - 100 % speichersicheres Rust (keinerlei unsichere Speicherblöcke).
//! - KEIN Klartext-Secret-Export-RPC (Schlüssel verlassen den RAM niemals).
//! - Default-Deny-Policy + `SO_PEERCRED` + `/proc/<pid>/exe`-Verifikation.

pub mod daemon;

use crate::harness::layer6_talents::schedule::now_epoch_secs;
use crate::plan9::crypto::{bytes_to_hex, ct_eq, hex_to_bytes, hmac_sha256, SecretBytes};
use crate::plan9::PeerIdentity;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const AUDIT_CAPACITY: usize = 200;
const MAX_SECRET_FILE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyMeta {
    pub name: String,
    pub proto: String,
    pub fingerprint_prefix: String,
    pub byte_len: usize,
    pub source_label: String,
}

#[derive(Debug, Clone)]
struct StoredKey {
    meta: KeyMeta,
    secret: SecretBytes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyRule {
    pub key_name: String,
    #[serde(default)]
    pub allowed_exes: Vec<String>,
    #[serde(default)]
    pub allowed_ops: Vec<String>,
    #[serde(default)]
    pub allowed_scopes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactotumPolicy {
    #[serde(default = "default_true")]
    pub default_deny: bool,
    #[serde(default)]
    pub rules: Vec<PolicyRule>,
}

fn default_true() -> bool {
    true
}

impl Default for FactotumPolicy {
    fn default() -> Self {
        Self {
            default_deny: true,
            rules: Vec::new(),
        }
    }
}

impl FactotumPolicy {
    /// Loads policy from JSON file; returns safe `default_deny: true` when missing.
    pub fn load_or_default(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Policy {} nicht lesbar: {}", path.display(), e))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("Ungültige Policy {}: {}", path.display(), e))
    }

    /// Safe starter policy template with zero wildcard write/sign grants.
    pub fn starter_template_json() -> String {
        let tpl = Self {
            default_deny: true,
            rules: vec![PolicyRule {
                key_name: "example-hmac-key".to_string(),
                allowed_exes: vec!["balonixos-orchestrator".to_string()],
                allowed_ops: vec!["verify_hmac".to_string()],
                allowed_scopes: vec!["read-status".to_string()],
            }],
        };
        serde_json::to_string_pretty(&tpl).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub epoch: u64,
    pub uid: u32,
    pub pid: Option<i32>,
    pub comm: Option<String>,
    pub exe: Option<String>,
    pub key_name: Option<String>,
    pub op: String,
    pub allowed: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FactotumRequest {
    Status,
    ListKeys,
    AuditLog {
        #[serde(default = "default_audit_limit")]
        limit: usize,
    },
    SignHmac {
        key: String,
        message: String,
    },
    VerifyHmac {
        key: String,
        message: String,
        signature_hex: String,
    },
    DeriveScopedToken {
        key: String,
        scope: String,
        #[serde(default = "default_ttl_secs")]
        ttl_secs: u64,
    },
}

fn default_audit_limit() -> usize {
    20
}

fn default_ttl_secs() -> u64 {
    300
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactotumResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<FactotumStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<KeyMeta>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit: Option<Vec<AuditEntry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature_hex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scoped_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_bucket_epoch: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactotumStatus {
    pub daemon: String,
    pub default_deny: bool,
    pub key_count: usize,
    pub policy_rule_count: usize,
    pub audit_entries: usize,
    pub rejected_files: usize,
    pub ai_in_crypto_path: bool,
    pub plaintext_export_supported: bool,
}

impl FactotumResponse {
    fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            status: None,
            keys: None,
            audit: None,
            signature_hex: None,
            verified: None,
            scoped_token: None,
            expires_bucket_epoch: None,
        }
    }
}

pub struct FactotumVault {
    keys: BTreeMap<String, StoredKey>,
    policy: FactotumPolicy,
    audit: VecDeque<AuditEntry>,
    rejected_files: usize,
}

impl FactotumVault {
    pub fn new(policy: FactotumPolicy) -> Self {
        Self {
            keys: BTreeMap::new(),
            policy,
            audit: VecDeque::with_capacity(AUDIT_CAPACITY),
            rejected_files: 0,
        }
    }

    /// Loads a secret file strictly verifying regular-file status and `0o600`/`0o400` permissions.
    pub fn load_secret_file(
        &mut self,
        name: &str,
        proto: &str,
        path: &Path,
        source_label: &str,
    ) -> Result<(), String> {
        let meta = fs::symlink_metadata(path).map_err(|e| {
            self.rejected_files += 1;
            format!("{} nicht lesbar: {}", path.display(), e)
        })?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            self.rejected_files += 1;
            return Err(format!(
                "Abgewiesen ({}): muss reguläre Datei (kein Symlink) sein.",
                path.display()
            ));
        }

        let mode = meta.permissions().mode() & 0o777;
        if (mode & 0o077) != 0 {
            self.rejected_files += 1;
            return Err(format!(
                "Unsichere Dateirechte {:03o} auf {} (erforderlich: 0600 oder 0400 ohne Gruppen-/Weltzugriff).",
                mode,
                path.display()
            ));
        }
        if meta.len() as usize > MAX_SECRET_FILE_BYTES {
            self.rejected_files += 1;
            return Err(format!(
                "{} überschreitet {} Bytes.",
                path.display(),
                MAX_SECRET_FILE_BYTES
            ));
        }

        let mut bytes = fs::read(path).map_err(|e| {
            self.rejected_files += 1;
            format!("Lesefehler {}: {}", path.display(), e)
        })?;
        while matches!(bytes.last(), Some(b'\n' | b'\r')) {
            bytes.pop();
        }
        if bytes.is_empty() {
            self.rejected_files += 1;
            return Err(format!("Secret-Datei {} ist leer.", path.display()));
        }

        let secret = SecretBytes::new(bytes);
        let key_meta = KeyMeta {
            name: name.to_string(),
            proto: proto.to_string(),
            fingerprint_prefix: secret.fingerprint_prefix(),
            byte_len: secret.len(),
            source_label: source_label.to_string(),
        };
        self.keys.insert(
            name.to_string(),
            StoredKey {
                meta: key_meta,
                secret,
            },
        );
        Ok(())
    }

    /// Scans an agenix-style runtime directory (e.g. `/run/agenix`), skipping unverified entries.
    pub fn load_agenix_dir(&mut self, dir: &Path) -> usize {
        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };
        let mut loaded = 0usize;
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            if self
                .load_secret_file(name, "agenix-hmac", &path, "agenix")
                .is_ok()
            {
                loaded += 1;
            }
        }
        loaded
    }

    fn record_audit(
        &mut self,
        peer: &PeerIdentity,
        key_name: Option<String>,
        op: &str,
        allowed: bool,
        reason: &str,
    ) {
        if self.audit.len() >= AUDIT_CAPACITY {
            self.audit.pop_front();
        }
        self.audit.push_back(AuditEntry {
            epoch: now_epoch_secs(),
            uid: peer.uid,
            pid: peer.pid,
            comm: peer.comm.clone(),
            exe: peer.exe_path.clone(),
            key_name,
            op: op.to_string(),
            allowed,
            reason: reason.to_string(),
        });
    }

    fn exe_matches(allowed: &str, peer_exe: Option<&str>) -> bool {
        if allowed == "*" {
            return true;
        }
        let Some(exe) = peer_exe else {
            return false;
        };
        if exe == allowed {
            return true;
        }
        Path::new(exe)
            .file_name()
            .and_then(|n| n.to_str())
            .map(|base| base == allowed)
            .unwrap_or(false)
    }

    fn check_permission(
        &self,
        peer: &PeerIdentity,
        key_name: &str,
        op_name: &str,
        scope: Option<&str>,
    ) -> Result<(), String> {
        let mut matched_any_rule = false;
        for rule in &self.policy.rules {
            if rule.key_name != key_name && rule.key_name != "*" {
                continue;
            }
            let exe_ok = rule
                .allowed_exes
                .iter()
                .any(|pat| Self::exe_matches(pat, peer.exe_path.as_deref()));
            if !exe_ok {
                continue;
            }
            let op_ok = rule.allowed_ops.iter().any(|op| op == op_name || op == "*");
            if !op_ok {
                continue;
            }
            if let Some(sc) = scope {
                let scope_ok = !rule.allowed_scopes.is_empty()
                    && rule
                        .allowed_scopes
                        .iter()
                        .any(|pat| pat == sc || pat == "*");
                if !scope_ok {
                    continue;
                }
            }
            matched_any_rule = true;
            break;
        }

        if matched_any_rule {
            return Ok(());
        }

        // Safe built-in read-only verification for `balonixos-orchestrator` itself.
        if op_name == "verify_hmac"
            && Self::exe_matches("balonixos-orchestrator", peer.exe_path.as_deref())
            && !self.policy.default_deny
        {
            return Ok(());
        }

        Err(format!(
            "Policy-Verweigerung (Default-Deny): Prozess »{}« darf »{}« auf Schlüssel »{}« nicht ausführen.",
            peer.exe_path.as_deref().unwrap_or("unbekannt"),
            op_name,
            key_name
        ))
    }

    /// Executes a `FactotumRequest` under strict peer verification and redacted auditing.
    pub fn authorize_and_execute(
        &mut self,
        peer: &PeerIdentity,
        req: FactotumRequest,
    ) -> FactotumResponse {
        match req {
            FactotumRequest::Status => {
                let status = FactotumStatus {
                    daemon: "balo-factotum".to_string(),
                    default_deny: self.policy.default_deny,
                    key_count: self.keys.len(),
                    policy_rule_count: self.policy.rules.len(),
                    audit_entries: self.audit.len(),
                    rejected_files: self.rejected_files,
                    ai_in_crypto_path: false,
                    plaintext_export_supported: false,
                };
                self.record_audit(peer, None, "status", true, "OK");
                FactotumResponse {
                    ok: true,
                    error: None,
                    status: Some(status),
                    keys: None,
                    audit: None,
                    signature_hex: None,
                    verified: None,
                    scoped_token: None,
                    expires_bucket_epoch: None,
                }
            }
            FactotumRequest::ListKeys => {
                let keys: Vec<KeyMeta> = self.keys.values().map(|k| k.meta.clone()).collect();
                self.record_audit(peer, None, "list_keys", true, "Metadaten gelistet");
                FactotumResponse {
                    ok: true,
                    error: None,
                    status: None,
                    keys: Some(keys),
                    audit: None,
                    signature_hex: None,
                    verified: None,
                    scoped_token: None,
                    expires_bucket_epoch: None,
                }
            }
            FactotumRequest::AuditLog { limit } => {
                let n = limit.clamp(1, AUDIT_CAPACITY);
                let items: Vec<AuditEntry> = self.audit.iter().rev().take(n).cloned().collect();
                FactotumResponse {
                    ok: true,
                    error: None,
                    status: None,
                    keys: None,
                    audit: Some(items),
                    signature_hex: None,
                    verified: None,
                    scoped_token: None,
                    expires_bucket_epoch: None,
                }
            }
            FactotumRequest::SignHmac { key, message } => {
                if let Err(reason) = self.check_permission(peer, &key, "sign_hmac", None) {
                    self.record_audit(peer, Some(key), "sign_hmac", false, &reason);
                    return FactotumResponse::err(reason);
                }
                let Some(stored) = self.keys.get(&key) else {
                    let msg = format!("Unbekannter Schlüssel »{}«.", key);
                    self.record_audit(peer, Some(key), "sign_hmac", false, &msg);
                    return FactotumResponse::err(msg);
                };
                let sig = hmac_sha256(stored.secret.as_bytes(), message.as_bytes());
                self.record_audit(peer, Some(key), "sign_hmac", true, "HMAC signiert");
                FactotumResponse {
                    ok: true,
                    error: None,
                    status: None,
                    keys: None,
                    audit: None,
                    signature_hex: Some(bytes_to_hex(&sig)),
                    verified: None,
                    scoped_token: None,
                    expires_bucket_epoch: None,
                }
            }
            FactotumRequest::VerifyHmac {
                key,
                message,
                signature_hex,
            } => {
                if let Err(reason) = self.check_permission(peer, &key, "verify_hmac", None) {
                    self.record_audit(peer, Some(key), "verify_hmac", false, &reason);
                    return FactotumResponse::err(reason);
                }
                let Some(stored) = self.keys.get(&key) else {
                    let msg = format!("Unbekannter Schlüssel »{}«.", key);
                    self.record_audit(peer, Some(key), "verify_hmac", false, &msg);
                    return FactotumResponse::err(msg);
                };
                let provided = match hex_to_bytes(&signature_hex) {
                    Ok(b) => b,
                    Err(e) => {
                        self.record_audit(peer, Some(key), "verify_hmac", false, &e);
                        return FactotumResponse::err(e);
                    }
                };
                let expected = hmac_sha256(stored.secret.as_bytes(), message.as_bytes());
                let valid = ct_eq(&expected, &provided);
                self.record_audit(
                    peer,
                    Some(key),
                    "verify_hmac",
                    true,
                    if valid {
                        "Signatur gültig"
                    } else {
                        "Signatur ungültig"
                    },
                );
                FactotumResponse {
                    ok: true,
                    error: None,
                    status: None,
                    keys: None,
                    audit: None,
                    signature_hex: None,
                    verified: Some(valid),
                    scoped_token: None,
                    expires_bucket_epoch: None,
                }
            }
            FactotumRequest::DeriveScopedToken {
                key,
                scope,
                ttl_secs,
            } => {
                let clean_scope = scope.trim();
                if clean_scope.is_empty() || clean_scope.contains('|') {
                    return FactotumResponse::err("Ungültiger Scope-Bezeichner.");
                }
                if let Err(reason) =
                    self.check_permission(peer, &key, "derive_scoped_token", Some(clean_scope))
                {
                    self.record_audit(peer, Some(key), "derive_scoped_token", false, &reason);
                    return FactotumResponse::err(reason);
                }
                let Some(stored) = self.keys.get(&key) else {
                    let msg = format!("Unbekannter Schlüssel »{}«.", key);
                    self.record_audit(peer, Some(key), "derive_scoped_token", false, &msg);
                    return FactotumResponse::err(msg);
                };
                let ttl = ttl_secs.clamp(30, 86_400);
                let bucket = now_epoch_secs() / ttl;
                let expires_bucket_epoch = (bucket + 1) * ttl;
                let payload = format!("balonix-v1|{}|{}", clean_scope, bucket);
                let token_bytes = hmac_sha256(stored.secret.as_bytes(), payload.as_bytes());
                self.record_audit(
                    peer,
                    Some(key),
                    "derive_scoped_token",
                    true,
                    &format!("Scoped-Token für `{}` ausgestellt", clean_scope),
                );
                FactotumResponse {
                    ok: true,
                    error: None,
                    status: None,
                    keys: None,
                    audit: None,
                    signature_hex: None,
                    verified: None,
                    scoped_token: Some(bytes_to_hex(&token_bytes)),
                    expires_bucket_epoch: Some(expires_bucket_epoch),
                }
            }
        }
    }
}
