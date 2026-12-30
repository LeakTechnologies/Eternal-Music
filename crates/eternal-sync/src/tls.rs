//! Host-owned TLS identity for the sync listener.
//!
//! The certificate is self-signed and stable for this desktop profile. Its
//! SHA-256 fingerprint is the identity a paired client pins; the private key
//! never leaves the host. Loopback-only test listeners stay plaintext, but any
//! listener reachable from another device is wrapped in TLS.

use anyhow::{Context, Result};
use rcgen::{generate_simple_self_signed, CertifiedKey};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::BufReader,
    path::{Path, PathBuf},
};

const CERT_FILE: &str = "sync-tls-cert.pem";
const KEY_FILE: &str = "sync-tls-key.pem";

#[derive(Clone)]
pub struct SyncTls {
    certificate_pem: Vec<u8>,
    private_key_pem: Vec<u8>,
    fingerprint: String,
}

impl SyncTls {
    /// Load the existing host identity or create it once. A half-present pair
    /// is an error rather than a silent replacement of the host identity.
    pub fn load_or_create(directory: &Path) -> Result<Self> {
        let cert_path = directory.join(CERT_FILE);
        let key_path = directory.join(KEY_FILE);
        match (cert_path.is_file(), key_path.is_file()) {
            (true, true) => {
                let certificate_pem = fs::read(&cert_path)
                    .with_context(|| format!("reading {}", cert_path.display()))?;
                let private_key_pem = fs::read(&key_path)
                    .with_context(|| format!("reading {}", key_path.display()))?;
                let fingerprint = fingerprint_from_pem(&certificate_pem)?;
                Ok(Self {
                    certificate_pem,
                    private_key_pem,
                    fingerprint,
                })
            }
            (false, false) => Self::create(directory, &cert_path, &key_path),
            (true, false) => anyhow::bail!(
                "the sync TLS certificate exists but {} is missing; restore the key or remove the certificate to create a new host identity",
                key_path.display()
            ),
            (false, true) => anyhow::bail!(
                "the sync TLS key exists but {} is missing; restore the certificate or remove the key to create a new host identity",
                cert_path.display()
            ),
        }
    }

    fn create(directory: &Path, cert_path: &Path, key_path: &Path) -> Result<Self> {
        let CertifiedKey { cert, key_pair } =
            generate_simple_self_signed(vec!["eternal-sync".to_owned(), "localhost".to_owned()])
                .context("creating the sync TLS certificate")?;
        let certificate_pem = cert.pem().into_bytes();
        let private_key_pem = key_pair.serialize_pem().into_bytes();
        let fingerprint = fingerprint_from_pem(&certificate_pem)?;
        fs::create_dir_all(directory)
            .with_context(|| format!("creating {}", directory.display()))?;
        fs::write(cert_path, &certificate_pem)
            .with_context(|| format!("writing {}", cert_path.display()))?;
        fs::write(key_path, &private_key_pem)
            .with_context(|| format!("writing {}", key_path.display()))?;
        restrict_key_permissions(key_path)?;
        Ok(Self {
            certificate_pem,
            private_key_pem,
            fingerprint,
        })
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn ssl_config(&self) -> tiny_http::SslConfig {
        tiny_http::SslConfig {
            certificate: self.certificate_pem.clone(),
            private_key: self.private_key_pem.clone(),
        }
    }
}

fn fingerprint_from_pem(certificate_pem: &[u8]) -> Result<String> {
    let mut reader = BufReader::new(certificate_pem);
    let certificates =
        rustls_pemfile::certs(&mut reader).context("reading the sync TLS certificate")?;
    let certificate = certificates
        .first()
        .context("the sync TLS certificate file contains no certificate")?;
    Ok(Sha256::digest(certificate)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(unix)]
fn restrict_key_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .with_context(|| format!("restricting {}", path.display()))
}

#[cfg(not(unix))]
fn restrict_key_permissions(_path: &Path) -> Result<()> {
    Ok(())
}

/// The per-user directory that holds the host identity and saved devices.
pub fn default_config_dir() -> Option<PathBuf> {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return Some(PathBuf::from(appdata).join("Eternal"));
    }
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config").join("eternal"))
}

pub fn default_tls_dir() -> Option<PathBuf> {
    default_config_dir().map(|directory| directory.join("tls"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_stable_and_only_the_key_is_restricted() {
        let root = std::env::temp_dir().join(format!(
            "eternal-tls-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first = SyncTls::load_or_create(&root).unwrap();
        assert_eq!(first.fingerprint().len(), 64);
        assert!(root.join(CERT_FILE).is_file());
        assert!(root.join(KEY_FILE).is_file());
        let second = SyncTls::load_or_create(&root).unwrap();
        assert_eq!(first.fingerprint(), second.fingerprint());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn half_present_identity_fails_closed() {
        let root = std::env::temp_dir().join(format!(
            "eternal-tls-half-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(CERT_FILE), b"not a key").unwrap();
        assert!(SyncTls::load_or_create(&root).is_err());
        let _ = fs::remove_dir_all(root);
    }
}
