//! What has to hold for a bundle to be trusted, and which claims fail.
//!
//! A bundle is a signed artifact, and trusting it is a judgement with four
//! independent parts. `Bundle::load` used to report the first falsified claim
//! and stop, which meant a broken bundle explained itself one iteration at a
//! time: fix the signature, discover the content hash is stale, fix that,
//! discover the fingerprint disagrees.
//!
//! These are the claims, evaluated together — the same shape `decide` uses for
//! a changeset. Loading still fails on the first falsified claim, in the order
//! below, so callers see the same error they always did; `inspect` is for
//! reporting the whole picture.
//!
//! This is one of the judgements that stays hand-written under rule 13, for a
//! structural reason rather than a stylistic one: a rule pack *is* a bundle, so
//! deciding whether a bundle is signed cannot run a pack that the bundle itself
//! supplies. Trust is the floor a symbolic chain stands on. The rest of rule 13
//! still applies — each claim names its falsifier, one pass eliminates them, and
//! what survives is what the caller is told.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::{BundleError, MANIFEST, Manifest, SIG, Sig, contents_map, verify_signature};

/// One claim a bundle makes about itself.
///
/// The order is the priority a caller is told about: an unsigned bundle is the
/// headline, a bad signature is the last thing worth saying about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Claim {
    Signed,
    Fingerprint,
    Contents,
    Signature,
}

impl Claim {
    pub const ALL: [Claim; 4] = [
        Claim::Signed,
        Claim::Fingerprint,
        Claim::Contents,
        Claim::Signature,
    ];

    /// The claim in the words a person reads.
    pub fn statement(self) -> &'static str {
        match self {
            Claim::Signed => "the bundle is signed",
            Claim::Fingerprint => "the signing key fingerprint matches the manifest",
            Claim::Contents => "every listed file matches its recorded hash",
            Claim::Signature => "the signature verifies against the manifest",
        }
    }

    /// The error this claim produces when it does not hold.
    fn falsified(self, material: Option<String>) -> Falsified {
        match self {
            Claim::Signed => Falsified::Unsigned,
            Claim::Fingerprint => Falsified::Fingerprint,
            Claim::Contents => Falsified::Contents,
            Claim::Signature => Falsified::Signature { material },
        }
    }
}

/// Why a claim did not hold.
#[derive(Debug, Clone, PartialEq)]
pub enum Falsified {
    Unsigned,
    Fingerprint,
    Contents,
    /// The signature failed, and — when the material itself was unusable —
    /// what was wrong with it.
    Signature {
        material: Option<String>,
    },
}

/// One claim, evaluated.
#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub claim: Claim,
    /// The claim in the words a person reads.
    pub statement: &'static str,
    pub holds: bool,
    pub detail: String,
    #[serde(skip)]
    falsified: Option<Falsified>,
}

/// Every claim a bundle makes, evaluated once.
#[derive(Debug, Clone, Serialize)]
pub struct Trust {
    pub findings: Vec<Finding>,
}

impl Trust {
    /// Whether the bundle can be trusted.
    pub fn holds(&self) -> bool {
        self.findings.iter().all(|f| f.holds)
    }

    /// The highest-priority claim that did not hold.
    pub fn first_failure(&self) -> Option<&Finding> {
        self.findings.iter().find(|f| !f.holds)
    }

    /// How many claims did not hold.
    pub fn failures(&self) -> usize {
        self.findings.iter().filter(|f| !f.holds).count()
    }

    /// The error for the highest-priority failure.
    pub fn to_error(&self, dir: &Path) -> Option<BundleError> {
        self.first_failure().map(|failure| {
            let dir = dir.to_path_buf();
            match failure.falsified.clone().unwrap_or(Falsified::Unsigned) {
                Falsified::Unsigned => BundleError::Unsigned(dir),
                Falsified::Fingerprint => BundleError::FingerprintMismatch(dir),
                Falsified::Contents => BundleError::ContentMismatch(dir),
                Falsified::Signature {
                    material: Some(why),
                } => BundleError::BadSignature(dir, why),
                Falsified::Signature { material: None } => BundleError::SignatureInvalid(dir),
            }
        })
    }
}

/// Evaluate every claim a bundle makes.
///
/// Only reading the manifest or the signature file can fail outright — a claim
/// that cannot be evaluated is recorded as falsified with the reason, because a
/// bundle whose signature could not be checked is not trusted.
pub fn inspect(dir: &Path) -> Result<Trust, BundleError> {
    let manifest_text = std::fs::read_to_string(dir.join(MANIFEST))
        .map_err(|e| BundleError::Io(dir.join(MANIFEST), e))?;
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
    let sig: Option<Sig> = match std::fs::read_to_string(&sig_path) {
        Ok(text) => Some(
            serde_json::from_str(&text).map_err(|source| BundleError::Json {
                path: dir.to_path_buf(),
                file: SIG,
                source,
            })?,
        ),
        Err(_) => None,
    };

    let mut findings = Vec::new();

    findings.push(finding(
        Claim::Signed,
        sig.is_some(),
        match &sig {
            Some(_) => format!("{SIG} present"),
            None => format!("no {SIG}"),
        },
        None,
    ));

    findings.push(finding(
        Claim::Fingerprint,
        sig.as_ref()
            .is_some_and(|s| s.fingerprint == manifest.fingerprint),
        match &sig {
            Some(s) if s.fingerprint != manifest.fingerprint => format!(
                "signature names {}, the manifest names {}",
                s.fingerprint, manifest.fingerprint
            ),
            Some(_) => "the fingerprints agree".into(),
            None => "not evaluated (no signature to compare)".into(),
        },
        None,
    ));

    let on_disk: BTreeMap<String, String> = contents_map(dir)?;
    findings.push(finding(
        Claim::Contents,
        on_disk == manifest.contents,
        describe_contents(&on_disk, &manifest.contents),
        None,
    ));

    let (holds, detail, material) = match &sig {
        Some(s) => match serde_json::to_vec(&manifest_json) {
            Err(e) => (
                false,
                "the manifest cannot be canonicalised".into(),
                Some(e.to_string()),
            ),
            Ok(canonical) => {
                match verify_signature(dir, &manifest.public_key, &canonical, &s.signature) {
                    Ok(()) => (true, "the signature verifies".into(), None),
                    Err(BundleError::BadSignature(_, why)) => (
                        false,
                        format!("signature material is unusable: {why}"),
                        Some(why),
                    ),
                    Err(_) => (false, "the signature does not verify".into(), None),
                }
            }
        },
        None => (false, "not evaluated (no signature to verify)".into(), None),
    };
    findings.push(finding(Claim::Signature, holds, detail, material));

    Ok(Trust { findings })
}

fn finding(claim: Claim, holds: bool, detail: String, material: Option<String>) -> Finding {
    Finding {
        claim,
        statement: claim.statement(),
        holds,
        detail,
        falsified: (!holds).then(|| claim.falsified(material)),
    }
}

/// Say how many files agree, and name the first few that do not.
fn describe_contents(
    on_disk: &BTreeMap<String, String>,
    listed: &BTreeMap<String, String>,
) -> String {
    if on_disk == listed {
        return format!("{} file(s) match their recorded hash", on_disk.len());
    }
    let mut differing: Vec<&str> = listed
        .iter()
        .filter(|(name, hash)| on_disk.get(*name) != Some(*hash))
        .map(|(name, _)| name.as_str())
        .collect();
    differing.extend(
        on_disk
            .keys()
            .filter(|name| !listed.contains_key(*name))
            .map(String::as_str),
    );
    differing.sort_unstable();
    format!(
        "{} file(s) differ from the manifest: {}",
        differing.len(),
        differing
            .iter()
            .take(3)
            .copied()
            .collect::<Vec<_>>()
            .join(", ")
    )
}
