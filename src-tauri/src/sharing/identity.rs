//! Our ed25519 identity: `profile/identity.key` (hex secret, mode 0600).
use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::Mutex;

pub const KEY_FILE: &str = "identity.key";

static KEY_LOCK: Mutex<()> = Mutex::new(());

/// Load the identity from `dir`, creating it on first use.
pub fn load_or_create(dir: &Path) -> Result<SigningKey> {
    let _guard = KEY_LOCK.lock().map_err(|_| anyhow!("identity lock poisoned"))?;
    let path = dir.join(KEY_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            if let Ok(meta) = std::fs::metadata(&path) {
                if meta.permissions().mode() & 0o077 != 0 {
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                }
            }
            // Never regenerate over a broken key: friends identify us by it.
            parse_secret(&text).with_context(|| {
                format!("{} is corrupt; restore it from a backup (deleting it creates a new identity friends won't recognise)", path.display())
            })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(dir)?;
            let mut secret = [0u8; 32];
            getrandom::fill(&mut secret).map_err(|e| anyhow!("no OS randomness available: {e}"))?;
            let key = SigningKey::from_bytes(&secret);
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
                .with_context(|| format!("creating {}", path.display()))?;
            f.write_all(hex::encode(key.to_bytes()).as_bytes())?;
            f.sync_all()?;
            Ok(key)
        }
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

pub fn parse_secret(text: &str) -> Result<SigningKey> {
    let bytes = hex::decode(text.trim())?;
    let arr: [u8; 32] = bytes.as_slice().try_into().map_err(|_| anyhow!("secret key must be 32 bytes"))?;
    Ok(SigningKey::from_bytes(&arr))
}

pub fn public_hex(key: &SigningKey) -> String {
    hex::encode(key.verifying_key().to_bytes())
}

/// First 12 hex chars of sha256(public key), uppercase, as `XXXX-XXXX-XXXX`.
pub fn fingerprint_bytes(public: &[u8]) -> String {
    let h = hex::encode_upper(Sha256::digest(public));
    format!("{}-{}-{}", &h[0..4], &h[4..8], &h[8..12])
}

pub fn fingerprint_hex(public_hex: &str) -> String {
    match hex::decode(public_hex) {
        Ok(b) => fingerprint_bytes(&b),
        Err(_) => "????-????-????".into(),
    }
}

pub fn parse_public(public_hex: &str) -> Result<VerifyingKey> {
    if public_hex.len() != 64 {
        bail!("public key must be 64 hex characters");
    }
    let bytes = hex::decode(public_hex).map_err(|_| anyhow!("public key is not hex"))?;
    let arr: [u8; 32] = bytes.as_slice().try_into().map_err(|_| anyhow!("public key must be 32 bytes"))?;
    let vk = VerifyingKey::from_bytes(&arr).map_err(|_| anyhow!("invalid public key"))?;
    if vk.is_weak() {
        bail!("weak public key");
    }
    Ok(vk)
}

pub fn sign(key: &SigningKey, msg: &[u8]) -> String {
    B64.encode(key.sign(msg).to_bytes())
}

pub fn verify(public_hex: &str, msg: &[u8], signature_b64: &str) -> Result<()> {
    let vk = parse_public(public_hex)?;
    let raw = B64.decode(signature_b64.trim()).map_err(|_| anyhow!("signature is not base64"))?;
    let sig = Signature::from_slice(&raw).map_err(|_| anyhow!("signature has the wrong length"))?;
    vk.verify_strict(msg, &sig).map_err(|_| anyhow!("signature does not match"))
}
