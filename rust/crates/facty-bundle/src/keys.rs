//! Signing keys (the trust spine): Ed25519 keypairs for bundle signatures.
//!
//! Keys live outside the repo, in `~/.facty/keys` (override: `FACTY_KEYS_DIR`).
//! A key is identified by its fingerprint, `sha256(raw public key)` in hex,
//! first 16 characters. The public key is embedded in every manifest, so
//! `bundle verify` needs no key material beyond the bundle itself.
//!
//! File layout matches the Python tooling, so keys created before the port
//! keep working: `<fp>.key` is PKCS8 PEM (mode 0600), `<fp>.pub` is the raw
//! public key in base64, `<fp>.name` is the label.

use std::path::{Path, PathBuf};

use ed25519_dalek::SigningKey;
use ed25519_dalek::pkcs8::KeypairBytes;
use pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding};
use sha2::{Digest, Sha256};

use crate::BundleError;

/// The key directory: `FACTY_KEYS_DIR`, else `~/.facty/keys`.
pub fn keys_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("FACTY_KEYS_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".facty/keys")
}

/// The fingerprint of a raw public key: sha256 hex, first 16 characters.
pub fn fingerprint_of(public_raw: &[u8]) -> String {
    hex(&Sha256::digest(public_raw))[..16].to_string()
}

/// A key on disk: its fingerprint, label, and the signing half.
#[derive(Debug)]
pub struct Key {
    pub fingerprint: String,
    pub label: String,
    pub signing: SigningKey,
}

impl Key {
    pub fn public_raw(&self) -> [u8; 32] {
        self.signing.verifying_key().to_bytes()
    }
}

/// Generate a keypair in `dir` and return its fingerprint.
pub fn init_key(label: &str, dir: &Path) -> Result<String, BundleError> {
    std::fs::create_dir_all(dir).map_err(|e| BundleError::Io(dir.to_path_buf(), e))?;
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed)
        .map_err(|e| BundleError::Key(format!("no system randomness: {e}")))?;
    let signing = SigningKey::from_bytes(&seed);
    let raw = signing.verifying_key().to_bytes();
    let fingerprint = fingerprint_of(&raw);

    // PKCS#8 v1, which is what the Python tooling writes and loads. Encoding
    // the `SigningKey` directly emits v2 with the public key attached, and
    // Python's cryptography refuses it with "extra data".
    let bytes = KeypairBytes {
        secret_key: signing.to_bytes(),
        public_key: None,
    };
    let pem = bytes
        .to_pkcs8_pem(LineEnding::LF)
        .map_err(|e| BundleError::Key(format!("encode private key: {e}")))?;
    let key_path = dir.join(format!("{fingerprint}.key"));
    std::fs::write(&key_path, pem.as_bytes()).map_err(|e| BundleError::Io(key_path.clone(), e))?;
    restrict(&key_path)?;
    std::fs::write(
        dir.join(format!("{fingerprint}.pub")),
        format!("{}\n", base64_encode(&raw)),
    )
    .map_err(|e| BundleError::Io(dir.to_path_buf(), e))?;
    std::fs::write(
        dir.join(format!("{fingerprint}.name")),
        format!("{label}\n"),
    )
    .map_err(|e| BundleError::Io(dir.to_path_buf(), e))?;
    Ok(fingerprint)
}

/// Load a private key: the named fingerprint, or the only key present.
pub fn load_private(fingerprint: Option<&str>, dir: &Path) -> Result<Key, BundleError> {
    let path = match fingerprint {
        Some(fp) => dir.join(format!("{fp}.key")),
        None => {
            let mut keys: Vec<PathBuf> = std::fs::read_dir(dir)
                .map_err(|e| BundleError::Io(dir.to_path_buf(), e))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("key"))
                .collect();
            keys.sort();
            match keys.len() {
                0 => return Err(BundleError::Key(format!("no keys in {}", dir.display()))),
                1 => keys.remove(0),
                n => {
                    return Err(BundleError::Key(format!(
                        "{n} keys in {} — name one with --key",
                        dir.display()
                    )));
                }
            }
        }
    };
    let text = std::fs::read_to_string(&path).map_err(|e| BundleError::Io(path.clone(), e))?;
    let signing = SigningKey::from_pkcs8_pem(&text)
        .map_err(|e| BundleError::Key(format!("{}: {e}", path.display())))?;
    let fingerprint = fingerprint_of(&signing.verifying_key().to_bytes());
    let expected = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    if !expected.is_empty() && expected != fingerprint {
        return Err(BundleError::Key(format!(
            "{}: key material does not match its fingerprint ({expected} != {fingerprint})",
            path.display()
        )));
    }
    let label = std::fs::read_to_string(dir.join(format!("{fingerprint}.name")))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    Ok(Key {
        fingerprint,
        label,
        signing,
    })
}

/// Every key on disk, sorted by fingerprint, with its label.
pub fn list(dir: &Path) -> Result<Vec<(String, String)>, BundleError> {
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(out),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("pub") {
            continue;
        }
        let fingerprint = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let label = std::fs::read_to_string(dir.join(format!("{fingerprint}.name")))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        out.push((fingerprint, label));
    }
    out.sort();
    Ok(out)
}

fn restrict(path: &Path) -> Result<(), BundleError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o600);
        std::fs::set_permissions(path, perms)
            .map_err(|e| BundleError::Io(path.to_path_buf(), e))?;
    }
    Ok(())
}

fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-keys-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn init_then_load_roundtrips_and_matches_the_fingerprint() {
        let dir = scratch("roundtrip");
        let fp = init_key("test", &dir).expect("init");
        let key = load_private(Some(&fp), &dir).expect("load");
        assert_eq!(key.fingerprint, fp);
        assert_eq!(key.label, "test");
        assert_eq!(fp.len(), 16);
        // the PEM on disk is what the Python tooling writes
        let pem = std::fs::read_to_string(dir.join(format!("{fp}.key"))).unwrap();
        assert!(pem.starts_with("-----BEGIN PRIVATE KEY-----"), "{pem}");
        assert_eq!(
            std::fs::read_to_string(dir.join(format!("{fp}.pub")))
                .unwrap()
                .trim(),
            base64_encode(&key.public_raw())
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_private_key_is_pkcs8_v1_so_python_can_load_it() {
        // v2 appends the public key and Python's cryptography rejects it with
        // "extra data". The 48-byte v1 shape is the compatibility contract.
        let dir = scratch("pkcs8v1");
        let fp = init_key("v1", &dir).expect("init");
        let pem = std::fs::read_to_string(dir.join(format!("{fp}.key"))).unwrap();
        let der = base64::engine::general_purpose::STANDARD
            .decode(
                pem.lines()
                    .filter(|l| !l.starts_with("-----"))
                    .collect::<String>(),
            )
            .expect("base64");
        assert_eq!(der.len(), 48, "PKCS#8 v1 for Ed25519 is 48 bytes");
        assert_eq!(&der[..2], &[0x30, 0x2e]);
        assert_eq!(&der[2..4], &[0x02, 0x01]); // INTEGER
        assert_eq!(der[4], 0x00); // version 0 = v1
        assert_eq!(&der[12..16], &[0x04, 0x22, 0x04, 0x20]); // nested OCTET STRING
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_single_key_is_found_without_a_name_and_two_are_refused() {
        let dir = scratch("pick");
        let first = init_key("one", &dir).expect("init");
        assert_eq!(load_private(None, &dir).expect("load").fingerprint, first);
        init_key("two", &dir).expect("init");
        let err = load_private(None, &dir).expect_err("two keys must be ambiguous");
        assert!(err.to_string().contains("name one with --key"), "{err}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn list_reports_labels() {
        let dir = scratch("list");
        assert!(list(&dir).unwrap().is_empty());
        let fp = init_key("laptop", &dir).expect("init");
        assert_eq!(list(&dir).unwrap(), vec![(fp, "laptop".to_string())]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
