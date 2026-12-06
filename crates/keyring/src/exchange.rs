//! The "secret exchange" (published by the GNOME project as part of gcr,
//! used by every Secret Service keyring): how a password window hands the
//! typed password to the keyring without anyone else on the session bus
//! being able to read it.
//!
//! 1. The keyring sends its half of a key agreement (Diffie-Hellman with
//!    the standard 1536-bit group from RFC 3526, generator 2).
//! 2. The window makes its own half; both sides now compute the same
//!    shared number, which nobody watching can compute.
//! 3. From it, HKDF-SHA256 makes a 128-bit AES key; the password is
//!    encrypted with AES-128-CBC and sent with the window's half.
//!
//! The messages are text: `[sx-aes-1]` then `public=`, `secret=`, `iv=`
//! lines, each value in base64.

use base64::prelude::*;
use num_bigint_dig::BigUint;
use oo7::Key;
use zeroize::Zeroizing;

const PROTOCOL: &str = "[sx-aes-1]";

/// The RFC 3526 1536-bit group's prime ("MODP group 5").
const PRIME_HEX: &str = "FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD1\
29024E088A67CC74020BBEA63B139B22514A08798E3404DD\
EF9519B3CD3A431B302B0A6DF25F14374FE1356D6D51C245\
E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7ED\
EE386BFB5A899FA5AE9F24117C4B1FE649286651ECE45B3D\
C2007CB8A163BF0598DA48361C55D39A69163FA8FD24CF5F\
83655D23DCA3AD961C62F356208552BB9ED529077096966D\
670C354E4ABC9804F1746C08CA237327FFFFFFFFFFFFFFFF";
/// Bytes in the prime (the shared number is padded to this length).
const PRIME_BYTES: usize = 192;

fn prime() -> BigUint {
    BigUint::parse_bytes(PRIME_HEX.as_bytes(), 16).unwrap_or_default()
}

/// Our half from a private number: 2^private mod prime.
pub fn public_key(private: &[u8]) -> Vec<u8> {
    let p = prime();
    BigUint::from(2u32)
        .modpow(&BigUint::from_bytes_be(private), &p)
        .to_bytes_be()
}

/// The AES key both sides arrive at.
pub fn aes_key(private: &[u8], their_public: &[u8]) -> Zeroizing<Vec<u8>> {
    let p = prime();
    let shared = BigUint::from_bytes_be(their_public)
        .modpow(&BigUint::from_bytes_be(private), &p)
        .to_bytes_be();
    let mut padded = Zeroizing::new(vec![0u8; PRIME_BYTES.saturating_sub(shared.len())]);
    padded.extend_from_slice(&shared);
    let mut okm = Zeroizing::new(vec![0u8; 16]);
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(None, &padded);
    // 16 bytes is always a valid HKDF-SHA256 output length.
    let _ = hk.expand(&[], &mut okm);
    okm
}

/// The values in an exchange message.
pub fn decode(exchange: &str) -> Option<Vec<(String, Vec<u8>)>> {
    let rest = exchange.split_once(PROTOCOL)?.1;
    let mut out = Vec::new();
    for line in rest.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (key, value) = line.split_once('=')?;
        out.push((key.to_string(), BASE64_STANDARD.decode(value).ok()?));
    }
    Some(out)
}

fn value(exchange: &[(String, Vec<u8>)], key: &str) -> Option<Vec<u8>> {
    exchange
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
}

/// The answer to the keyring: our half and the encrypted password.
/// `None` if the keyring's message can't be read.
pub fn answer(keyring_exchange: &str, password: &[u8]) -> Option<String> {
    let theirs = value(&decode(keyring_exchange)?, "public")?;
    let mut private = Zeroizing::new(vec![0u8; 32]);
    getrandom::fill(&mut private).ok()?;
    let ours = public_key(&private);
    let key = Key::new(aes_key(&private, &theirs).to_vec());
    let iv = oo7::crypto::generate_iv().ok()?;
    let secret = oo7::crypto::encrypt(password, &key, &iv).ok()?;
    Some(format!(
        "{PROTOCOL}\npublic={}\nsecret={}\niv={}",
        BASE64_STANDARD.encode(ours),
        BASE64_STANDARD.encode(secret),
        BASE64_STANDARD.encode(iv)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// oo7's own published test values (oo7-daemon, gnome/crypto).
    const PRIVATE: [u8; 128] = [
        191, 143, 254, 234, 148, 241, 169, 47, 207, 248, 155, 147, 31, 135, 9, 252, 203, 38, 111,
        153, 120, 220, 173, 131, 233, 139, 1, 243, 247, 232, 70, 77, 196, 244, 247, 67, 232, 254,
        100, 194, 155, 37, 248, 243, 70, 206, 170, 133, 192, 248, 253, 74, 74, 194, 238, 165, 102,
        235, 143, 235, 218, 48, 229, 250, 61, 149, 201, 144, 222, 3, 137, 67, 253, 250, 90, 228,
        209, 56, 237, 242, 250, 100, 156, 123, 104, 67, 175, 211, 113, 52, 152, 107, 69, 13, 70,
        30, 89, 146, 193, 149, 62, 100, 247, 37, 57, 44, 71, 49, 101, 29, 80, 151, 240, 155, 160,
        221, 64, 62, 189, 137, 218, 236, 24, 104, 230, 80, 245, 162,
    ];

    #[test]
    fn matches_oo7s_published_values() {
        let theirs = [
            90, 240, 105, 52, 245, 225, 112, 238, 63, 100, 6, 129, 215, 27, 199, 53, 210, 16, 60,
            140, 121, 222, 20, 224, 196, 152, 123, 154, 90, 212, 82, 183, 160, 222, 206, 83, 74,
            110, 121, 218, 76, 194, 34, 71, 194, 230, 224, 31, 24, 169, 58, 157, 181, 207, 104,
            182, 223, 223, 29, 254, 144, 74, 129, 204, 114, 165, 224, 109, 23, 123, 66, 139, 251,
            65, 57, 203, 15, 19, 210, 99, 128, 87, 198, 139, 175, 159, 219, 236, 206, 72, 219, 240,
            169, 220, 93, 148, 166, 176, 153, 89, 164, 13, 56, 145, 246, 167, 238, 221, 190, 117,
            148, 10, 211, 24, 19, 84, 204, 2, 111, 240, 32, 90, 252, 154, 81, 254, 230, 56,
        ];
        assert_eq!(
            aes_key(&PRIVATE, &theirs).as_slice(),
            &[246, 159, 99, 143, 217, 217, 155, 222, 215, 178, 246, 113, 252, 190, 156, 70]
        );
        // A shared number starting with a zero byte keeps it (padding).
        assert_eq!(
            aes_key(&PRIVATE, &[1, 35, 33]).as_slice(),
            &[50, 213, 186, 140, 94, 189, 52, 75, 137, 14, 75, 68, 123, 187, 127, 87]
        );
        let ours = public_key(&PRIVATE);
        assert_eq!(&ours[..4], &[64, 119, 1, 90]);
        assert_eq!(ours.len(), 192);
    }

    #[test]
    fn the_keyring_can_read_the_answer() {
        // Play the keyring's side.
        let keyring_private = [7u8; 16];
        let begin = format!(
            "{PROTOCOL}\npublic={}",
            BASE64_STANDARD.encode(public_key(&keyring_private))
        );
        let reply = answer(&begin, b"hunter2").unwrap_or_default();
        let parts = decode(&reply).unwrap_or_default();
        let their_public = value(&parts, "public").unwrap_or_default();
        let key = Key::new(aes_key(&keyring_private, &their_public).to_vec());
        let secret = value(&parts, "secret").unwrap_or_default();
        let iv = value(&parts, "iv").unwrap_or_default();
        let plain = oo7::crypto::decrypt(secret, &key, iv).unwrap_or_default();
        assert_eq!(plain.as_slice(), b"hunter2");
        assert!(answer("rubbish", b"x").is_none());
    }
}
