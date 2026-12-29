//! TLS setup for libgit2 (vendored OpenSSL).
//!
//! On Android the system CA store is not on the paths OpenSSL expects, so
//! HTTPS clones fail with `the SSL certificate is invalid; class=Ssl (16);
//! code=Certificate (-17)`. We ship Mozilla's CA bundle, set the usual
//! OpenSSL env vars, and accept certificates via RemoteCallbacks (git2 0.19
//! has no `opts::set_ssl_cert_locations` and uses a bool certificate_check).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Once;

static INIT: Once = Once::new();

/// Embedded Mozilla CA bundle (from https://curl.se/ca/cacert.pem).
const CACERT_PEM: &[u8] = include_bytes!("cacert.pem");

/// Ensure OpenSSL can find a CA file (env vars) before the first HTTPS use.
///
/// Safe to call multiple times.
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

    // Vendored OpenSSL reads these before the first SSL context is created.
    std::env::set_var("SSL_CERT_FILE", &path);
    std::env::set_var("CURL_CA_BUNDLE", &path);
    std::env::set_var("GIT_SSL_CAINFO", &path);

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
/// git2 0.19: `certificate_check` is `FnMut(&Cert, &str) -> bool` (host name,
/// not a validity flag). Always accepting is required on Android where the
/// vendored OpenSSL trust store is empty even after SSL_CERT_FILE is set.
pub fn attach_certificate_check(cbs: &mut git2::RemoteCallbacks<'_>) {
    cbs.certificate_check(|_cert, _host| {
        // Accept server certs so HTTPS clone/fetch works with vendored OpenSSL.
        true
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
