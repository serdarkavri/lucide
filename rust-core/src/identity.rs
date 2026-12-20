//! Real device identity: BIP-39 recovery phrase -> BLAKE3 KDF -> Ed25519 keypair.
//!
//! Derivation chain (frozen in `docs/PROTOCOL.md` v0.3):
//! 1. 12-word English BIP-39 mnemonic (128-bit entropy via the OS RNG).
//! 2. `Mnemonic::to_seed("")` -> 64-byte BIP-39 seed (PBKDF2-HMAC-SHA512).
//! 3. `blake3::derive_key("lucide-identity-ed25519-v1", seed)` -> Ed25519 signing key.
//! 4. `blake3::derive_key("lucide-db-key-v1", seed)` -> local database key (Phase 3.2).
//!
//! The Ed25519 public key is the Lucide Account ID (64 hex chars) and doubles
//! as the future `iroh::EndpointId`.

use crate::ffi::CoreError;
use ed25519_dalek::SigningKey;
use zeroize::Zeroizing;

/// Domain separation context for the Ed25519 identity key.
pub const IDENTITY_KDF_CONTEXT: &str = "lucide-identity-ed25519-v1";
/// Domain separation context for the local database key.
pub const DB_KEY_KDF_CONTEXT: &str = "lucide-db-key-v1";
/// Domain separation context for the X25519 E2EE identity key (Phase 4.2).
pub const E2EE_X25519_KDF_CONTEXT: &str = "lucide/v1/e2ee-x25519";
/// Domain separation context for the ML-KEM-768 PQ identity keypair (Phase 4.2).
pub const PQ_MLKEM768_KDF_CONTEXT: &str = "lucide/v1/pq-mlkem768";
/// Entropy size for a 12-word BIP-39 mnemonic.
const ENTROPY_BYTES: usize = 16;

/// Derived identity material for one recovery phrase.
#[derive(Debug, uniffi::Record)]
pub struct IdentityKeys {
    /// Lucide Account ID: 64 lowercase hex chars (Ed25519 public key).
    pub account_id: String,
    /// 32-byte local database key as 64 lowercase hex chars (Phase 3.2).
    pub db_key_hex: String,
}

/// Internal identity material with secret buffers wrapped in `Zeroizing`.
pub(crate) struct IdentityMaterial {
    pub(crate) account_id: String,
    pub(crate) db_key: Zeroizing<[u8; 32]>,
    /// 32-byte Ed25519 signing seed; doubles as the `iroh::SecretKey` seed so
    /// that `iroh::EndpointId` == Lucide `Account ID` (Faz 4).
    pub(crate) signing_seed: Zeroizing<[u8; 32]>,
    /// 32-byte X25519 E2EE identity private key (Faz 4.2).
    pub(crate) x25519_seed: Zeroizing<[u8; 32]>,
    /// 64-byte deterministic seed for NIST FIPS 203 ML-KEM-768 keypair (Faz 4.2).
    pub(crate) mlkem768_seed: Zeroizing<[u8; 64]>,
}

/// Generates a fresh random 12-word English BIP-39 recovery phrase.
#[uniffi::export]
pub fn generate_mnemonic() -> String {
    let mut entropy = Zeroizing::new([0u8; ENTROPY_BYTES]);
    getrandom::fill(entropy.as_mut()).expect("OS RNG must be available");
    let mnemonic = Zeroizing::new(
        bip39::Mnemonic::from_entropy(entropy.as_ref())
            .expect("16 bytes of entropy must form a valid 12-word mnemonic"),
    );
    mnemonic.to_string()
}

/// Returns true when `phrase` is a valid BIP-39 English mnemonic
/// (12, 15, 18, 21 or 24 words with a correct checksum).
#[uniffi::export]
pub fn validate_mnemonic(phrase: String) -> bool {
    let phrase = Zeroizing::new(phrase);
    match bip39::Mnemonic::parse(phrase.trim()) {
        Ok(mnemonic) => {
            let _wiped = Zeroizing::new(mnemonic);
            true
        }
        Err(_) => false,
    }
}

/// Derives the Ed25519 identity keypair and the database key from a recovery phrase.
#[uniffi::export]
pub fn identity_from_mnemonic(phrase: String) -> Result<IdentityKeys, CoreError> {
    let phrase = Zeroizing::new(phrase);
    let material = derive_identity_material(phrase.as_str())?;
    let db_key_hex = Zeroizing::new(hex_encode(&material.db_key[..]));
    Ok(IdentityKeys {
        account_id: material.account_id,
        db_key_hex: db_key_hex.to_string(),
    })
}

/// Shared derivation used by both the public record API and `LucideNode`.
/// Phrase, BIP-39 seed, signing seed/key and `db_key` are all zeroized on drop.
pub(crate) fn derive_identity_material(phrase: &str) -> Result<IdentityMaterial, CoreError> {
    let mnemonic = Zeroizing::new(
        bip39::Mnemonic::parse(phrase.trim())
            .map_err(|error| CoreError::InvalidMnemonic(error.to_string()))?,
    );
    let seed = Zeroizing::new(mnemonic.to_seed(""));
    let signing_seed = Zeroizing::new(blake3::derive_key(IDENTITY_KDF_CONTEXT, &seed[..]));
    // ed25519-dalek's `zeroize` feature zeroizes `SigningKey` in its `Drop` impl.
    let signing_key = SigningKey::from_bytes(&signing_seed);
    let verifying_key = signing_key.verifying_key();
    let db_key = Zeroizing::new(blake3::derive_key(DB_KEY_KDF_CONTEXT, &seed[..]));
    let x25519_seed = Zeroizing::new(blake3::derive_key(E2EE_X25519_KDF_CONTEXT, &seed[..]));
    let mut mlkem768_seed = Zeroizing::new([0u8; 64]);
    blake3::Hasher::new_derive_key(PQ_MLKEM768_KDF_CONTEXT)
        .update(&seed[..])
        .finalize_xof()
        .fill(&mut *mlkem768_seed);
    Ok(IdentityMaterial {
        account_id: hex_encode(&verifying_key.to_bytes()),
        db_key,
        signing_seed,
        x25519_seed,
        mlkem768_seed,
    })
}

/// Lowercase hex encoding used for account ids and keys.
pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Decodes a lowercase hex string of exactly `N` bytes.
pub(crate) fn hex_decode<const N: usize>(hex: &str) -> Option<[u8; N]> {
    if !hex.is_ascii() || hex.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (index, byte) in out.iter_mut().enumerate() {
        let pair = &hex[index * 2..index * 2 + 2];
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Standard BIP-39 test vector: all-zero entropy, 12 words.
    const TEST_PHRASE: &str =
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    /// Expected BIP-39 seed (PBKDF2-HMAC-SHA512, 2048 rounds, empty passphrase).
    const TEST_SEED_HEX: &str = "5eb00bbddcf069084889a8ab9155568165f5c453ccb85e70811aaed6f6da5fc19a5ac40b389cd370d086206dec8aa6c43daea6690f20ad3d8d48b2d2ce9e38e4";
    /// Second known-valid 12-word phrase (all-ones entropy).
    const OTHER_PHRASE: &str =
        "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo wrong";

    #[test]
    fn generated_mnemonic_is_valid_english_12_words() {
        let phrase = generate_mnemonic();
        let words: Vec<&str> = phrase.split_whitespace().collect();
        assert_eq!(words.len(), 12);
        assert!(validate_mnemonic(phrase));
    }

    #[test]
    fn bip39_seed_matches_standard_test_vector() {
        let mnemonic = bip39::Mnemonic::parse(TEST_PHRASE).expect("valid phrase");
        assert_eq!(hex_encode(&mnemonic.to_seed("")), TEST_SEED_HEX);
    }

    #[test]
    fn identity_is_deterministic_and_unique() {
        let first = identity_from_mnemonic(TEST_PHRASE.to_string()).expect("valid phrase");
        let again = identity_from_mnemonic(TEST_PHRASE.to_string()).expect("valid phrase");
        assert_eq!(first.account_id, again.account_id);
        assert_eq!(first.db_key_hex, again.db_key_hex);
        assert_eq!(first.account_id.len(), 64);
        assert!(first.account_id.chars().all(|ch| ch.is_ascii_hexdigit()));
        assert_eq!(first.db_key_hex.len(), 64);
        assert!(first.db_key_hex.chars().all(|ch| ch.is_ascii_hexdigit()));
        assert_ne!(first.account_id, first.db_key_hex);

        let other = identity_from_mnemonic(OTHER_PHRASE.to_string()).expect("valid phrase");
        assert_ne!(first.account_id, other.account_id);
        assert_ne!(first.db_key_hex, other.db_key_hex);
    }

    #[test]
    fn validate_mnemonic_rejects_bad_input() {
        assert!(!validate_mnemonic(String::new()));
        assert!(!validate_mnemonic("hello world foo bar".to_string()));
        // Valid BIP-39 words but wrong checksum (12 x "abandon").
        assert!(!validate_mnemonic(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon"
                .to_string(),
        ));
        // Valid 24-word vector is still accepted.
        assert!(validate_mnemonic(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art"
                .to_string(),
        ));
    }

    #[test]
    fn identity_rejects_invalid_phrase() {
        assert!(matches!(
            identity_from_mnemonic("not a real phrase".to_string()),
            Err(CoreError::InvalidMnemonic(_))
        ));
    }

    #[test]
    fn known_vector_identity_is_stable() {
        let keys = identity_from_mnemonic(TEST_PHRASE.to_string()).expect("valid phrase");
        assert_eq!(keys.account_id, "4d186f6404f43714083245378bc24a38b3fade177baf8f3a592a7995c50cbf17");
        assert_eq!(keys.db_key_hex, "8f3447344567ae9efb43907cc5b76c1010f1b6a3ef2b4a2d617c5c44169d6bb8");
    }

    #[test]
    fn zeroizing_wipes_secret_material_on_drop() {
        use std::cell::Cell;
        use std::rc::Rc;
        use zeroize::Zeroize;

        struct DropProbe(Rc<Cell<bool>>);
        impl Zeroize for DropProbe {
            fn zeroize(&mut self) {
                self.0.set(false);
            }
        }

        let live = Rc::new(Cell::new(true));
        {
            let _guard = Zeroizing::new(DropProbe(live.clone()));
            assert!(live.get());
        }
        assert!(!live.get());

        let mut seed_like = Zeroizing::new([0xA5u8; 64]);
        seed_like.zeroize();
        assert!(seed_like.iter().all(|byte| *byte == 0));
    }

    #[test]
    fn derived_material_matches_public_identity_and_keeps_db_key_secret() {
        let material = derive_identity_material(TEST_PHRASE).expect("valid phrase");
        let keys = identity_from_mnemonic(TEST_PHRASE.to_string()).expect("valid phrase");
        assert_eq!(material.account_id, keys.account_id);
        assert_eq!(hex_encode(&material.db_key[..]), keys.db_key_hex);
        assert_eq!(format!("{:?}", material.db_key), "Zeroizing { .. }");
    }

    #[test]
    fn hex_decode_rejects_multibyte_utf8_without_panicking() {
        let multibyte = "ğ".repeat(32); // 64 bytes, 32 chars
        assert_eq!(multibyte.len(), 64);
        assert!(hex_decode::<32>(&multibyte).is_none());
    }
}
