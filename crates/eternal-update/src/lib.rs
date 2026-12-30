//! Signed release manifest contract for Eternal's public update channel.
//!
//! The manifest is published as `eternal.json` on a GitHub Release together with
//! a detached `eternal.json.sig` containing the hex-encoded Ed25519 signature
//! over the exact manifest file bytes. Clients must verify the signature before
//! trusting any field, then verify artifact size, SHA-256, channel, protocol
//! range and monotonic platform build code before handing an artifact to an OS
//! installer.

use anyhow::{bail, Context, Result};
use ring::signature::{self, KeyPair, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const MANIFEST_SCHEMA: u32 = 1;
pub const MAX_MANIFEST_BYTES: usize = 512 * 1024;
pub const MAX_ARTIFACT_BYTES: u64 = 512 * 1024 * 1024;
pub const RELEASE_URL_PREFIX: &str =
    "https://github.com/LeakTechnologies/Eternal-Music/releases/download/";
pub const STABLE_MANIFEST_URL: &str =
    "https://github.com/LeakTechnologies/Eternal-Music/releases/latest/download/eternal.json";
pub const STABLE_SIGNATURE_URL: &str =
    "https://github.com/LeakTechnologies/Eternal-Music/releases/latest/download/eternal.json.sig";
pub const BETA_MANIFEST_URL: &str =
    "https://github.com/LeakTechnologies/Eternal-Music/releases/download/beta/eternal.json";
pub const BETA_SIGNATURE_URL: &str =
    "https://github.com/LeakTechnologies/Eternal-Music/releases/download/beta/eternal.json.sig";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Stable,
    Beta,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseManifest {
    pub schema: u32,
    pub channel: Channel,
    pub release: String,
    pub generated_at: String,
    pub platforms: BTreeMap<String, PlatformRelease>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlatformRelease {
    pub version: String,
    pub build: u64,
    pub protocol_min: u32,
    pub protocol_max: u32,
    #[serde(default)]
    pub min_os: Option<String>,
    pub artifacts: BTreeMap<String, ReleaseArtifact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseArtifact {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct VerifiedManifest {
    pub bytes: Vec<u8>,
    pub manifest: ReleaseManifest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateOffer {
    pub channel: Channel,
    pub release: String,
    pub platform: String,
    pub version: String,
    pub build: u64,
    pub artifact_kind: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// Sign exact manifest bytes with a 32-byte Ed25519 seed and return hex signature.
pub fn sign_manifest(manifest_bytes: &[u8], seed_hex: &str) -> Result<String> {
    if manifest_bytes.is_empty() || manifest_bytes.len() > MAX_MANIFEST_BYTES {
        bail!("manifest size is outside the allowed range");
    }
    let seed = hex_decode(seed_hex).context("decoding Ed25519 seed")?;
    if seed.len() != 32 {
        bail!("Ed25519 seed must be exactly 32 bytes");
    }
    let key_pair = signature::Ed25519KeyPair::from_seed_unchecked(&seed)
        .map_err(|_| anyhow::anyhow!("invalid Ed25519 seed"))?;
    let signature = key_pair.sign(manifest_bytes);
    Ok(hex_encode(signature.as_ref()))
}

/// Derive the hex-encoded public key from a 32-byte Ed25519 seed.
pub fn public_key_from_seed(seed_hex: &str) -> Result<String> {
    let seed = hex_decode(seed_hex).context("decoding Ed25519 seed")?;
    if seed.len() != 32 {
        bail!("Ed25519 seed must be exactly 32 bytes");
    }
    let key_pair = signature::Ed25519KeyPair::from_seed_unchecked(&seed)
        .map_err(|_| anyhow::anyhow!("invalid Ed25519 seed"))?;
    Ok(hex_encode(key_pair.public_key().as_ref()))
}

/// Verify the detached hex signature over the exact manifest bytes, then parse
/// and validate the manifest. Nothing is trusted before signature verification.
pub fn verify_signed_manifest(
    manifest_bytes: &[u8],
    signature_hex: &str,
    public_key_hex: &str,
) -> Result<VerifiedManifest> {
    if manifest_bytes.is_empty() || manifest_bytes.len() > MAX_MANIFEST_BYTES {
        bail!("manifest size is outside the allowed range");
    }
    let signature = hex_decode(signature_hex).context("decoding manifest signature")?;
    if signature.len() != 64 {
        bail!("manifest signature must be exactly 64 bytes");
    }
    let public_key = hex_decode(public_key_hex).context("decoding update public key")?;
    if public_key.len() != 32 {
        bail!("update public key must be exactly 32 bytes");
    }
    UnparsedPublicKey::new(&signature::ED25519, &public_key)
        .verify(manifest_bytes, &signature)
        .map_err(|_| anyhow::anyhow!("manifest signature verification failed"))?;

    let manifest: ReleaseManifest =
        serde_json::from_slice(manifest_bytes).context("parsing signed manifest")?;
    validate_manifest(&manifest)?;
    Ok(VerifiedManifest {
        bytes: manifest_bytes.to_vec(),
        manifest,
    })
}

pub fn validate_manifest(manifest: &ReleaseManifest) -> Result<()> {
    if manifest.schema != MANIFEST_SCHEMA {
        bail!("unsupported manifest schema {}", manifest.schema);
    }
    if manifest.release.trim().is_empty() || manifest.release.len() > 128 {
        bail!("manifest release identifier is invalid");
    }
    if manifest.generated_at.trim().is_empty() || manifest.generated_at.len() > 64 {
        bail!("manifest generated_at is invalid");
    }
    if manifest.platforms.is_empty() {
        bail!("manifest has no platform entries");
    }
    for (name, platform) in &manifest.platforms {
        if name.is_empty() || name.len() > 64 {
            bail!("invalid platform name");
        }
        if !is_version(&platform.version) {
            bail!(
                "platform '{name}' has invalid version '{}'",
                platform.version
            );
        }
        if platform.build == 0 {
            bail!("platform '{name}' has build code 0");
        }
        if platform.protocol_min == 0
            || platform.protocol_max < platform.protocol_min
            || platform.protocol_max > 10_000
        {
            bail!("platform '{name}' has an invalid protocol range");
        }
        if platform.artifacts.is_empty() {
            bail!("platform '{name}' has no artifacts");
        }
        for (kind, artifact) in &platform.artifacts {
            if kind.is_empty() || kind.len() > 32 {
                bail!("platform '{name}' has an invalid artifact kind");
            }
            validate_artifact(name, kind, artifact)?;
        }
    }
    Ok(())
}

fn validate_artifact(platform: &str, kind: &str, artifact: &ReleaseArtifact) -> Result<()> {
    if !artifact.url.starts_with(RELEASE_URL_PREFIX)
        || artifact.url.len() > 512
        || artifact
            .url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        bail!("platform '{platform}' artifact '{kind}' URL is not an approved GitHub Releases URL");
    }
    if artifact.size == 0 || artifact.size > MAX_ARTIFACT_BYTES {
        bail!("platform '{platform}' artifact '{kind}' size is outside the allowed range");
    }
    if artifact.sha256.len() != 64
        || !artifact
            .sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        bail!("platform '{platform}' artifact '{kind}' SHA-256 is not lowercase hex");
    }
    Ok(())
}

/// Select the offered update for a platform if the manifest is for the expected
/// channel, advertises a newer monotonic build, supports the client's protocol,
/// and contains the requested artifact kind.
pub fn select_update(
    manifest: &ReleaseManifest,
    expected_channel: Channel,
    platform: &str,
    current_build: u64,
    client_protocol: u32,
    artifact_kind: &str,
) -> Result<Option<UpdateOffer>> {
    validate_manifest(manifest)?;
    if manifest.channel != expected_channel {
        bail!(
            "manifest channel '{}' does not match expected channel '{}'",
            manifest.channel.as_str(),
            expected_channel.as_str()
        );
    }
    let Some(entry) = manifest.platforms.get(platform) else {
        return Ok(None);
    };
    if entry.build <= current_build {
        return Ok(None);
    }
    if client_protocol < entry.protocol_min || client_protocol > entry.protocol_max {
        bail!(
            "update for platform '{platform}' requires protocol {}-{}, client speaks {client_protocol}",
            entry.protocol_min,
            entry.protocol_max
        );
    }
    let Some(artifact) = entry.artifacts.get(artifact_kind) else {
        return Ok(None);
    };
    Ok(Some(UpdateOffer {
        channel: manifest.channel,
        release: manifest.release.clone(),
        platform: platform.to_owned(),
        version: entry.version.clone(),
        build: entry.build,
        artifact_kind: artifact_kind.to_owned(),
        url: artifact.url.clone(),
        size: artifact.size,
        sha256: artifact.sha256.clone(),
    }))
}

/// Verify a downloaded artifact's exact size and SHA-256 against an offer.
pub fn verify_artifact_bytes(
    bytes: &[u8],
    expected_size: u64,
    expected_sha256: &str,
) -> Result<()> {
    if bytes.len() as u64 != expected_size {
        bail!(
            "artifact size mismatch: expected {expected_size}, got {}",
            bytes.len()
        );
    }
    let actual = sha256_hex(bytes);
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        bail!("artifact SHA-256 mismatch");
    }
    Ok(())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_encode(&Sha256::digest(bytes))
}

pub fn is_version(value: &str) -> bool {
    let (core, suffix) = match value.split_once('-') {
        Some((core, suffix)) => (core, Some(suffix)),
        None => (value, None),
    };
    if suffix.is_some_and(|suffix| {
        suffix.is_empty()
            || !suffix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    }) {
        return false;
    }
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

pub fn hex_decode(value: &str) -> Result<Vec<u8>> {
    let value = value.trim();
    if value.len() % 2 != 0 {
        bail!("hex value has an odd length");
    }
    let mut out = Vec::with_capacity(value.len() / 2);
    let bytes = value.as_bytes();
    for pair in bytes.chunks_exact(2) {
        let hi = hex_digit(pair[0])?;
        let lo = hex_digit(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_digit(byte: u8) -> Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => bail!("invalid hex digit"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: &str = "0707070707070707070707070707070707070707070707070707070707070707";
    const OTHER_SEED: &str = "0808080808080808080808080808080808080808080808080808080808080808";

    fn sample_manifest() -> Vec<u8> {
        let manifest = ReleaseManifest {
            schema: MANIFEST_SCHEMA,
            channel: Channel::Stable,
            release: "v0.1.301".to_owned(),
            generated_at: "2026-12-30T00:00:00Z".to_owned(),
            platforms: BTreeMap::from([(
                "android".to_owned(),
                PlatformRelease {
                    version: "0.1.301".to_owned(),
                    build: 302,
                    protocol_min: 1,
                    protocol_max: 2,
                    min_os: Some("Android 8.0".to_owned()),
                    artifacts: BTreeMap::from([(
                        "apk".to_owned(),
                        ReleaseArtifact {
                            url: format!(
                                "{RELEASE_URL_PREFIX}v0.1.301/Eternal-0.1.301-android.apk"
                            ),
                            size: 12,
                            sha256: sha256_hex(b"hello world\n"),
                        },
                    )]),
                },
            )]),
        };
        serde_json::to_vec_pretty(&manifest).unwrap()
    }

    #[test]
    fn signature_round_trip_and_tamper_rejection() {
        let bytes = sample_manifest();
        let sig = sign_manifest(&bytes, SEED).unwrap();
        let public_key = public_key_from_seed(SEED).unwrap();
        let verified = verify_signed_manifest(&bytes, &sig, &public_key).unwrap();
        assert_eq!(verified.manifest.channel, Channel::Stable);

        let mut tampered = bytes.clone();
        tampered[0] ^= 1;
        assert!(verify_signed_manifest(&tampered, &sig, &public_key).is_err());

        let other_key = public_key_from_seed(OTHER_SEED).unwrap();
        assert!(verify_signed_manifest(&bytes, &sig, &other_key).is_err());
    }

    #[test]
    fn selection_enforces_channel_build_protocol_and_artifact() {
        let bytes = sample_manifest();
        let manifest: ReleaseManifest = serde_json::from_slice(&bytes).unwrap();
        let offer = select_update(&manifest, Channel::Stable, "android", 301, 2, "apk")
            .unwrap()
            .expect("update offered");
        assert_eq!(offer.build, 302);
        assert!(
            select_update(&manifest, Channel::Stable, "android", 302, 2, "apk")
                .unwrap()
                .is_none()
        );
        assert!(select_update(&manifest, Channel::Beta, "android", 301, 2, "apk").is_err());
        assert!(select_update(&manifest, Channel::Stable, "android", 301, 3, "apk").is_err());
        assert!(
            select_update(&manifest, Channel::Stable, "android", 301, 2, "msi")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn manifest_validation_rejects_untrusted_urls_and_bad_digests() {
        let bytes = sample_manifest();
        let mut manifest: ReleaseManifest = serde_json::from_slice(&bytes).unwrap();
        let artifact = manifest
            .platforms
            .get_mut("android")
            .unwrap()
            .artifacts
            .get_mut("apk")
            .unwrap();
        artifact.url = "https://example.com/Eternal.apk".to_owned();
        assert!(validate_manifest(&manifest).is_err());

        let mut manifest: ReleaseManifest = serde_json::from_slice(&bytes).unwrap();
        let artifact = manifest
            .platforms
            .get_mut("android")
            .unwrap()
            .artifacts
            .get_mut("apk")
            .unwrap();
        artifact.sha256 = "ABC".to_owned();
        assert!(validate_manifest(&manifest).is_err());
    }

    #[test]
    fn artifact_digest_check() {
        let bytes = b"hello world\n";
        assert!(verify_artifact_bytes(bytes, bytes.len() as u64, &sha256_hex(bytes)).is_ok());
        assert!(verify_artifact_bytes(bytes, bytes.len() as u64 + 1, &sha256_hex(bytes)).is_err());
        assert!(verify_artifact_bytes(bytes, bytes.len() as u64, &"0".repeat(64)).is_err());
    }

    #[test]
    fn hex_round_trip() {
        let raw = [0u8, 1, 15, 16, 127, 128, 255];
        assert_eq!(hex_decode(&hex_encode(&raw)).unwrap(), raw);
    }
}
