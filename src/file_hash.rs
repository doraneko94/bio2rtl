//! SHA-256 for input manifests, technology assets and frozen build references.
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io;
use std::path::Path;

pub fn sha256(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

pub(crate) fn input_error(path: &Path, err: &io::Error) -> String {
    if err.kind() == io::ErrorKind::NotFound {
        format!("[Errno 2] No such file or directory: '{}'", path.display())
    } else {
        format!("{}: {err}", path.display())
    }
}

/// Parse the same bytes that establish the proof input's digest.
pub(crate) fn read_json_hashed(path: &Path) -> Result<(serde_json::Value, String), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let value = serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((value, format!("{:x}", Sha256::digest(&bytes))))
}
