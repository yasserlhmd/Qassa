//! Pairing a new device with a nine-digit code, with no server of ours.
//!
//! The code is stretched with Argon2id into two keys. The first is the
//! secret key of a short-lived pairing endpoint on the device showing the
//! code; the joining device derives the same key, so it knows which endpoint
//! to dial and finds it through the local network or iroh's public lookup.
//! The second key signs the joining device's id, so the host knows the
//! joiner typed the right code. The host then still asks its person
//! "Add <device>?", the code lives ten minutes and works once.

use iroh::SecretKey;
use rand::Rng;
use serde::{Deserialize, Serialize};

/// Digits in a pairing code: about 30 bits, out of reach of guessing in the
/// ten minutes a code lives once each guess costs an Argon2id run.
pub const DIGITS: usize = 9;
pub const CODE_MINUTES: u64 = 10;

pub fn new_code() -> String {
    let n: u64 = rand::rng().random_range(0..10u64.pow(DIGITS as u32));
    format!("{n:0DIGITS$}")
}

/// "123456789" → "123 456 789", easier to read out and type.
pub fn display(code: &str) -> String {
    code.as_bytes().chunks(3).map(|c| String::from_utf8_lossy(c).to_string()).collect::<Vec<_>>().join(" ")
}

/// What a person typed, read as a code: spaces and dashes ignored, Arabic
/// and Persian digits understood. None unless exactly nine digits remain.
pub fn normalize(typed: &str) -> Option<String> {
    let mut out = String::new();
    for c in typed.chars() {
        let d = match c {
            '0'..='9' => c,
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            ' ' | '-' | '\u{00A0}' | '.' => continue,
            _ => return None,
        };
        out.push(d);
    }
    (out.len() == DIGITS).then_some(out)
}

/// The two keys a code stands for: the pairing endpoint's key and the proof key.
pub struct CodeKeys {
    pub endpoint: SecretKey,
    proof: [u8; 32],
}

pub fn keys_for(code: &str) -> CodeKeys {
    use argon2::{Algorithm, Argon2, Params, Version};
    let params = Params::new(64 * 1024, 3, 1, Some(64)).expect("valid Argon2 settings");
    let mut out = [0u8; 64];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(code.as_bytes(), b"qassa-pairing-v1", &mut out)
        .expect("Argon2 with fixed settings");
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&out[..32]);
    let mut proof = [0u8; 32];
    proof.copy_from_slice(&out[32..]);
    CodeKeys { endpoint: SecretKey::from_bytes(&seed), proof }
}

impl CodeKeys {
    pub fn prove(&self, device: &str) -> String {
        blake3::keyed_hash(&self.proof, device.as_bytes()).to_hex().to_string()
    }
    pub fn check(&self, device: &str, proof: &str) -> bool {
        // Constant time: blake3's Hash compares that way.
        blake3::Hash::from_hex(proof).is_ok_and(|p| p == blake3::keyed_hash(&self.proof, device.as_bytes()))
    }
}

/// A QR code a phone camera can scan instead of typing the digits.
pub fn qr_svg(code: &str) -> String {
    use qrcode::render::svg;
    match qrcode::QrCode::new(format!("qassa://pair/{code}")) {
        Ok(q) => q.render::<svg::Color>().min_dimensions(220, 220).quiet_zone(true).build(),
        Err(_) => String::new(),
    }
}

/// About the device asking to join or being joined.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub platform: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum PairMsg {
    Ask { device: DeviceInfo, proof: String },
    Welcome { circle: String, host: DeviceInfo, devices: Vec<crate::item::Item> },
    Refused { reason: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_nine_digits_and_read_back() {
        for _ in 0..50 {
            let c = new_code();
            assert_eq!(c.len(), 9);
            assert_eq!(normalize(&display(&c)).as_deref(), Some(c.as_str()));
        }
        assert_eq!(normalize("١٢٣ ٤٥٦ ٧٨٩").as_deref(), Some("123456789"));
        assert_eq!(normalize("۱۲۳-۴۵۶-۷۸۹").as_deref(), Some("123456789"));
        assert_eq!(normalize("12345678"), None);
        assert_eq!(normalize("12345678a"), None);
        assert_eq!(display("123456789"), "123 456 789");
    }

    #[test]
    fn the_same_code_gives_the_same_keys_and_proofs() {
        let a = keys_for("123456789");
        let b = keys_for("123456789");
        let c = keys_for("123456780");
        assert_eq!(a.endpoint.public(), b.endpoint.public());
        assert_ne!(a.endpoint.public(), c.endpoint.public());
        let p = a.prove("device-1");
        assert!(b.check("device-1", &p));
        assert!(!b.check("device-2", &p));
        assert!(!c.check("device-1", &p));
        assert!(qr_svg("123456789").contains("<svg"));
    }
}
