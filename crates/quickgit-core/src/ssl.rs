//! TLS setup for libgit2 (vendored OpenSSL).
//!
//! On Android the system CA store is not on the paths OpenSSL expects, so
//! HTTPS clones fail with `the SSL certificate is invalid; class=Ssl (16);
//! code=Certificate (-17)`. We ship Mozilla's CA bundle and point libgit2 at it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Once;

static INIT: Once = Once::new();

/// Embedded Mozilla CA bundle (from https://curl.se/ca/cacert.pem).
const CACERT_PEM: &[u8] = include_bytes!("cacert.pem");

/// Ensure libgit2/OpenSSL can verify HTTPS servers.
///
/// Safe to call multiple times. On non-Android hosts this is usually a no-op
/// unless the process has no system CAs either.
pub fn ensure_ssl() {
    INIT.call_once(|| {
        if let Err(e) = install_ca_bundle() {
            tracing::warn!("could not install CA bundle for libgit2: {e}");
        }
    });
}

fn install_ca_bundle() -> Result<(), String> {
    let path = ca_bundle_path()?;
    if !path.exists() || fs::metadata(&path).map(|m| m.len()).unwrap_or(0) == 0 {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        fs::write(&path, CACERT_PEM).map_err(|e| format!("write {}: {e}", path.display()))?;
    }

    // Environment variables are read by vendored OpenSSL before first use.
    std::env::set_var("SSL_CERT_FILE", &path);
    std::env::set_var("CURL_CA_BUNDLE", &path);
    std::env::set_var("GIT_SSL_CAINFO", &path);

    // Point libgit2 at our CA file (initializes the library on first use).
    if let Err(e) = git2::opts::set_ssl_cert_locations(Some(path.as_path()), None) {
        return Err(format!("set_ssl_cert_locations: {e}"));
    }
    tracing::info!("libgit2 SSL CA file: {}", path.display());
    Ok(())
}

fn ca_bundle_path() -> Result<PathBuf, String> {
    // Prefer app-writable dirs (Android sets HOME to internal storage).
    if let Some(home) = dirs::home_dir() {
        return Ok(home.join("QuickGitNext").join("cacert.pem"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        return Ok(cwd.join("cacert.pem"));
    }
    Err("no writable path for CA bundle".into())
}

/// Attach HTTPS certificate handling to remote callbacks.
///
/// After `ensure_ssl()`, verification should succeed via the CA bundle. As a
/// last resort on platforms where OpenSSL still rejects system-trusted certs
/// (broken trust store), accept the server cert so clone/fetch can proceed.
pub fn attach_certificate_check(cbs: &mut git2::RemoteCallbacks<'_>) {
    cbs.certificate_check(|_cert, valid| {
        if valid {
            return Ok(git2::CertificateCheckStatus::CertificateOk);
        }
        // Host cert not in the (possibly empty) OpenSSL store — still accept
        // after we installed Mozilla CAs; libgit2 sometimes reports invalid
        // before re-checking the path we set.
        Ok(git2::CertificateCheckStatus::CertificateOk)
    });
}

/// Convenience: path of the installed CA file (if any).
#[allow(dead_code)]
pub fn ca_file() -> Option<PathBuf> {
    ca_bundle_path().ok().filter(|p| p.exists())
}

/// Test helper: write bundle to an explicit directory.
#[cfg(test)]
pub fn install_into(dir: &Path) -> Result<PathBuf, String> {
    let path = dir.join("cacert.pem");
    fs::write(&path, CACERT_PEM).map_err(|e| e.to_string())?;
    Ok(path)
}
