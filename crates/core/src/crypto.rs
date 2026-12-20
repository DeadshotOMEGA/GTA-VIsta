//! SHA-256 hashing and ed25519 signing of the registry index.

use std::io::Read;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};

use crate::error::{Error, IoContext, Result};

/// SHA-256 of a file, lower-case hex.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = std::fs::File::open(path).ctx(|| format!("opening {}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f
            .read(&mut buf)
            .ctx(|| format!("reading {}", path.display()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Public key of the official GTA VIsta registry. The app refuses an official index not signed by it.
pub const OFFICIAL_PUBLIC_KEY: &str = "UxYn1uNgtCzONLv7x1wN57yHLae3+YuNRPRpOAprqrI=";

/// A new random signing key, as (secret, public) base64 strings.
pub fn generate_keypair() -> (String, String) {
    let mut seed = [0u8; 32];
    rand::fill(&mut seed);
    let sk = SigningKey::from_bytes(&seed);
    (
        B64.encode(sk.to_bytes()),
        B64.encode(sk.verifying_key().to_bytes()),
    )
}

/// Signs `data` with a base64 secret key; returns the base64 signature.
pub fn sign(secret_b64: &str, data: &[u8]) -> Result<String> {
    let bytes: [u8; 32] = B64
        .decode(secret_b64.trim())
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| Error::Invalid("secret key is not 32 bytes of base64".into()))?;
    let sk = SigningKey::from_bytes(&bytes);
    Ok(B64.encode(sk.sign(data).to_bytes()))
}

/// Checks a base64 signature over `data` against a base64 public key.
pub fn verify(public_b64: &str, data: &[u8], signature_b64: &str) -> Result<()> {
    let pk: [u8; 32] = B64
        .decode(public_b64.trim())
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(Error::BadSignature)?;
    let pk = VerifyingKey::from_bytes(&pk).map_err(|_| Error::BadSignature)?;
    let sig: [u8; 64] = B64
        .decode(signature_b64.trim())
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(Error::BadSignature)?;
    pk.verify(data, &Signature::from_bytes(&sig))
        .map_err(|_| Error::BadSignature)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_and_verify() {
        let (sk, pk) = generate_keypair();
        let data = b"{\"schema\":1}";
        let sig = sign(&sk, data).unwrap();
        verify(&pk, data, &sig).unwrap();
    }

    #[test]
    fn one_changed_byte_fails() {
        let (sk, pk) = generate_keypair();
        let mut data = b"{\"schema\":1,\"mods\":[]}".to_vec();
        let sig = sign(&sk, &data).unwrap();
        data[3] ^= 1;
        assert!(matches!(verify(&pk, &data, &sig), Err(Error::BadSignature)));
    }

    #[test]
    fn wrong_key_fails() {
        let (sk, _) = generate_keypair();
        let (_, other) = generate_keypair();
        let sig = sign(&sk, b"x").unwrap();
        assert!(verify(&other, b"x", &sig).is_err());
        assert!(verify(&other, b"x", "garbage").is_err());
    }
}
