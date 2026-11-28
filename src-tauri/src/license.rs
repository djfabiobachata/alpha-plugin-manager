//! Licenses: a small JSON payload signed with Ed25519.
//!
//! Token format:  base64url(payload JSON) "." base64url(64-byte signature)
//! The plug-ins only need the PUBLIC key (keys/license-public.key) to check a license
//! offline. The private signing key is injected at build time from the GitHub secret
//! ALPHA_LICENSE_SIGNING_KEY and is never stored in the repository.
//! When licenses become paid, signing moves to a server / web shop and this module
//! keeps only the verification part.

use crate::paths;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;

const PUBLIC_KEY_B64: &str = include_str!("../../keys/license-public.key");
const SIGNING_SEED_B64: Option<&str> = option_env!("ALPHA_LICENSE_SIGNING_KEY");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Payload {
    pub v: u32,
    pub product: String,
    pub product_name: String,
    pub holder: String,
    pub email: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub issued: u64,
    pub serial: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseFile {
    pub product: String,
    pub product_name: String,
    pub holder: String,
    pub email: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub issued: u64,
    pub key: String,
    pub token: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseInfo {
    pub holder: String,
    pub email: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub issued: u64,
    pub key: String,
    pub valid: bool,
}

fn file_for(product: &str) -> PathBuf {
    paths::licenses_dir().join(format!("{product}.alphalicense"))
}

fn verifying_key() -> Option<VerifyingKey> {
    let bytes = STANDARD.decode(PUBLIC_KEY_B64.trim()).ok()?;
    let arr: [u8; 32] = bytes.try_into().ok()?;
    VerifyingKey::from_bytes(&arr).ok()
}

fn signing_key() -> Option<SigningKey> {
    let seed = SIGNING_SEED_B64?.trim();
    let bytes = STANDARD.decode(seed).ok()?;
    let arr: [u8; 32] = bytes.try_into().ok()?;
    Some(SigningKey::from_bytes(&arr))
}

pub fn signing_available() -> bool {
    match (signing_key(), verifying_key()) {
        (Some(s), Some(v)) => s.verifying_key() == v,
        _ => false,
    }
}

/// Returns the payload if the token's signature is valid for `product`.
pub fn verify_token(token: &str, product: &str) -> Option<Payload> {
    let (p64, s64) = token.trim().split_once('.')?;
    let payload_bytes = URL_SAFE_NO_PAD.decode(p64).ok()?;
    let sig_bytes: [u8; 64] = URL_SAFE_NO_PAD.decode(s64).ok()?.try_into().ok()?;
    let sig = Signature::from_bytes(&sig_bytes);
    verifying_key()?.verify(&payload_bytes, &sig).ok()?;
    let payload: Payload = serde_json::from_slice(&payload_bytes).ok()?;
    (payload.product == product).then_some(payload)
}

/// Short, human readable form of a license: ALPHA-XXXX-XXXX-XXXX-XXXX
pub fn display_key(token: &str) -> String {
    let h = Sha256::digest(token.as_bytes());
    let hex: String = h.iter().take(8).map(|b| format!("{b:02X}")).collect();
    format!("ALPHA-{}-{}-{}-{}", &hex[0..4], &hex[4..8], &hex[8..12], &hex[12..16])
}

pub fn valid_email(email: &str) -> bool {
    let e = email.trim();
    match e.split_once('@') {
        Some((user, domain)) => {
            !user.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') && !e.contains(' ')
        }
        None => false,
    }
}

pub fn issue(product: &str, product_name: &str, holder: &str, email: &str) -> Result<LicenseInfo, String> {
    let holder = holder.trim();
    let email = email.trim().to_lowercase();
    if holder.is_empty() {
        return Err("Inserisci il nome dell'intestatario.".into());
    }
    if !valid_email(&email) {
        return Err("Indirizzo email non valido.".into());
    }
    let sk = signing_key().ok_or_else(|| {
        "Questa versione dell'app non può emettere licenze (chiave di firma non configurata).".to_string()
    })?;

    let issued = crate::install::now_secs();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let serial_hash = Sha256::digest(format!("{product}|{email}|{nanos}").as_bytes());
    let serial: String = serial_hash.iter().take(8).map(|b| format!("{b:02x}")).collect();

    let payload = Payload {
        v: 1,
        product: product.to_string(),
        product_name: product_name.to_string(),
        holder: holder.to_string(),
        email: email.clone(),
        kind: "free".into(),
        issued,
        serial,
    };
    let payload_bytes = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let sig = sk.sign(&payload_bytes);
    let token = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(&payload_bytes),
        URL_SAFE_NO_PAD.encode(sig.to_bytes())
    );
    let key = display_key(&token);

    let file = LicenseFile {
        product: product.to_string(),
        product_name: product_name.to_string(),
        holder: holder.to_string(),
        email,
        kind: "free".into(),
        issued,
        key,
        token,
    };
    fs::create_dir_all(paths::licenses_dir()).map_err(|e| format!("Impossibile creare la cartella licenze: {e}"))?;
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    fs::write(file_for(product), json).map_err(|e| format!("Impossibile salvare la licenza: {e}"))?;
    load(product).ok_or_else(|| "Licenza salvata ma non leggibile.".to_string())
}

pub fn load(product: &str) -> Option<LicenseInfo> {
    let s = fs::read_to_string(file_for(product)).ok()?;
    let f: LicenseFile = serde_json::from_str(&s).ok()?;
    let valid = verify_token(&f.token, product).is_some();
    Some(LicenseInfo {
        holder: f.holder,
        email: f.email,
        kind: f.kind,
        issued: f.issued,
        key: display_key(&f.token),
        valid,
    })
}

pub fn remove(product: &str) -> Result<(), String> {
    let p = file_for(product);
    if p.exists() {
        fs::remove_file(p).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_key_parses() {
        assert!(verifying_key().is_some());
    }

    #[test]
    fn email_check() {
        assert!(valid_email("fabio@example.com"));
        assert!(!valid_email("fabio@example"));
        assert!(!valid_email("@example.com"));
        assert!(!valid_email("fa bio@example.com"));
    }

    #[test]
    fn tampered_token_is_rejected() {
        assert!(verify_token("abc.def", "alpha-d-nox").is_none());
        assert!(verify_token("", "alpha-d-nox").is_none());
    }

    #[test]
    fn sign_and_verify_roundtrip_with_test_key() {
        // Independent of the CI secret: sign with a throwaway key and verify with its public half.
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let msg = b"{\"product\":\"x\"}";
        let sig = sk.sign(msg);
        assert!(sk.verifying_key().verify(msg, &sig).is_ok());
        assert!(sk.verifying_key().verify(b"other", &sig).is_err());
    }

    #[test]
    fn display_key_format() {
        let k = display_key("token");
        assert!(k.starts_with("ALPHA-"));
        assert_eq!(k.len(), "ALPHA-XXXX-XXXX-XXXX-XXXX".len());
    }
}
