//! Signed bundle loading — the trust gate.
//!
//! A bundle is `manifest.json` + `bundle.json` + `bundle.sig`: an Ed25519
//! signature over the canonical manifest (sorted keys, compact separators —
//! byte-identical to Python's `json.dumps(sort_keys=True, separators=(",",":"))`)
//! plus SHA-256 content hashes for every other file in the directory.
//!
//! This mirrors `src/facty/bundle.py`, so the bundles signed by the Python
//! toolchain verify unchanged: same manifest shape, same canonical bytes,
//! same signature algorithm.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};
use facty_model::Fact;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use thiserror::Error;

pub const MANIFEST: &str = "manifest.json";
pub const DOCS: &str = "bundle.json";
pub const SIG: &str = "bundle.sig";

#[derive(Debug, Error)]
pub enum BundleError {
    #[error("{0}: {1}")]
    Io(PathBuf, #[source] std::io::Error),
    #[error("{path}: invalid JSON in {file}: {source}")]
    Json {
        path: PathBuf,
        file: &'static str,
        #[source]
        source: serde_json::Error,
    },
    #[error("{0}: unsigned bundle (no {SIG}) — sign it first (`facty bundle sign`)")]
    Unsigned(PathBuf),
    #[error("{0}: signature fingerprint does not match manifest")]
    FingerprintMismatch(PathBuf),
    #[error("{0}: content hashes differ from manifest (tampered or stale)")]
    ContentMismatch(PathBuf),
    #[error("{0}: bad signature material: {1}")]
    BadSignature(PathBuf, String),
    #[error("{0}: signature verification FAILED")]
    SignatureInvalid(PathBuf),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub version: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub engine: Option<Value>,
    pub fingerprint: String,
    pub public_key: String,
    #[serde(default)]
    pub created: Option<String>,
    #[serde(default)]
    pub contents: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sig {
    pub fingerprint: String,
    pub signature: String,
}

/// A verified bundle: manifest + documents, ready for the engine.
#[derive(Debug, Clone)]
pub struct Bundle {
    pub dir: PathBuf,
    pub manifest: Manifest,
    pub docs: Vec<Value>,
}

impl Bundle {
    /// Load a signed v2 bundle directory and verify it end to end:
    /// fingerprint match, content hashes, Ed25519 signature.
    pub fn load(dir: &Path) -> Result<Bundle, BundleError> {
        let manifest_path = dir.join(MANIFEST);
        let manifest_text = std::fs::read_to_string(&manifest_path)
            .map_err(|e| BundleError::Io(manifest_path.clone(), e))?;
        let manifest_json: Value =
            serde_json::from_str(&manifest_text).map_err(|source| BundleError::Json {
                path: dir.to_path_buf(),
                file: MANIFEST,
                source,
            })?;
        let manifest: Manifest =
            serde_json::from_value(manifest_json.clone()).map_err(|source| BundleError::Json {
                path: dir.to_path_buf(),
                file: MANIFEST,
                source,
            })?;

        let sig_path = dir.join(SIG);
        if !sig_path.exists() {
            return Err(BundleError::Unsigned(dir.to_path_buf()));
        }
        let sig_text =
            std::fs::read_to_string(&sig_path).map_err(|e| BundleError::Io(sig_path.clone(), e))?;
        let sig: Sig = serde_json::from_str(&sig_text).map_err(|source| BundleError::Json {
            path: dir.to_path_buf(),
            file: SIG,
            source,
        })?;
        if sig.fingerprint != manifest.fingerprint {
            return Err(BundleError::FingerprintMismatch(dir.to_path_buf()));
        }

        let actual = contents_map(dir)?;
        if actual != manifest.contents {
            return Err(BundleError::ContentMismatch(dir.to_path_buf()));
        }

        let canonical = serde_json::to_vec(&manifest_json)
            .map_err(|e| BundleError::BadSignature(dir.to_path_buf(), e.to_string()))?;
        verify_signature(dir, &manifest.public_key, &canonical, &sig.signature)?;

        let docs_path = dir.join(DOCS);
        let docs_text = std::fs::read_to_string(&docs_path)
            .map_err(|e| BundleError::Io(docs_path.clone(), e))?;
        let docs_json: Value =
            serde_json::from_str(&docs_text).map_err(|source| BundleError::Json {
                path: dir.to_path_buf(),
                file: DOCS,
                source,
            })?;
        let docs = match docs_json {
            Value::Array(items) => items,
            Value::Object(mut map) => match map.remove("documents") {
                Some(Value::Array(items)) => items,
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };

        Ok(Bundle {
            dir: dir.to_path_buf(),
            manifest,
            docs,
        })
    }
}

fn verify_signature(
    dir: &Path,
    public_key_b64: &str,
    message: &[u8],
    signature_b64: &str,
) -> Result<(), BundleError> {
    let bad = |e: String| BundleError::BadSignature(dir.to_path_buf(), e);
    let key_bytes = STANDARD
        .decode(public_key_b64)
        .map_err(|e| bad(format!("public key is not base64: {e}")))?;
    let key: [u8; 32] = key_bytes
        .try_into()
        .map_err(|_| bad("public key is not 32 bytes".into()))?;
    let verifying_key = VerifyingKey::from_bytes(&key).map_err(|e| bad(e.to_string()))?;
    let sig_bytes = STANDARD
        .decode(signature_b64)
        .map_err(|e| bad(format!("signature is not base64: {e}")))?;
    let sig: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| bad("signature is not 64 bytes".into()))?;
    let signature = Signature::from_bytes(&sig);
    verifying_key
        .verify_strict(message, &signature)
        .map_err(|_| BundleError::SignatureInvalid(dir.to_path_buf()))
}

/// SHA-256 of every file in the bundle except the manifest and the signature.
fn contents_map(root: &Path) -> Result<BTreeMap<String, String>, BundleError> {
    let mut out = BTreeMap::new();
    walk(root, root, &mut out)?;
    Ok(out)
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<(), BundleError> {
    let entries = std::fs::read_dir(dir).map_err(|e| BundleError::Io(dir.to_path_buf(), e))?;
    for entry in entries {
        let entry = entry.map_err(|e| BundleError::Io(dir.to_path_buf(), e))?;
        let path = entry.path();
        if path.is_dir() {
            walk(root, &path, out)?;
        } else if path.is_file() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == MANIFEST || name == SIG {
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .map_err(|_| BundleError::Io(path.clone(), std::io::Error::other("outside root")))?
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = std::fs::read(&path).map_err(|e| BundleError::Io(path.clone(), e))?;
            out.insert(relative, hex(&Sha256::digest(&bytes)));
        }
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Load a facts fixture (a JSON array of Fact documents).
pub fn load_facts(path: &Path) -> Result<Vec<Fact>, BundleError> {
    let text = std::fs::read_to_string(path).map_err(|e| BundleError::Io(path.to_path_buf(), e))?;
    let value: Value = serde_json::from_str(&text).map_err(|source| BundleError::Json {
        path: path.to_path_buf(),
        file: "facts fixture",
        source,
    })?;
    let facts: Vec<Fact> = serde_json::from_value(value).map_err(|source| BundleError::Json {
        path: path.to_path_buf(),
        file: "facts fixture",
        source,
    })?;
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsigned_bundle() {
        let dir = std::env::temp_dir().join(format!("facty-unsigned-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(MANIFEST),
            r#"{"id":"t","version":"1.0.0","fingerprint":"f","publicKey":"AAAA","contents":{}}"#,
        )
        .unwrap();
        std::fs::write(dir.join(DOCS), "[]").unwrap();
        match Bundle::load(&dir) {
            Err(BundleError::Unsigned(_)) => {}
            other => panic!("expected Unsigned, got {other:?}"),
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
