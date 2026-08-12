//! An on-disk cache for the parse results of individual Beancount files.
//!
//! Cache entries are encrypted with a key derived from the content of the file they
//! were parsed from, so a changed file automatically fails to decrypt its old entry
//! instead of needing explicit invalidation.
use std::fs;
use std::path::{Path, PathBuf};

use chacha20poly1305::aead::{AeadInOut, Generate, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, ChaChaPoly1305, Key, Nonce};
use rkyv::rancor::Error as RkyvError;
use rkyv::util::AlignedVec;

use crate::parse::{ArchivedParsedFile, ParsedFile};
use crate::types::Filename;

/// Bump this to invalidate all previously written cache entries, e.g. after a change
/// to the `ParsedFile` shape or the parser itself. Also used in the key derivation.
const CACHE_FORMAT_VERSION: &str = concat!("uromyces-parse-cache-v1-", env!("CARGO_PKG_VERSION"));

/// Alignment required for the plaintext we want to read with rkyv.
const PARSED_FILE_ALIGNMENT: usize = align_of::<ArchivedParsedFile>();
/// Length of the ChaCha20-Poly1305 nonce, which a cache entry carries as a suffix.
const NONCE_LEN: usize = 12;

/// Derive the encryption key for a file from its content.
fn derive_key(content: &[u8]) -> Key {
    blake3::derive_key(CACHE_FORMAT_VERSION, content).into()
}

/// The filename of the cache file for a given cache key.
fn cache_filename(filename: &str) -> impl AsRef<Path> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(CACHE_FORMAT_VERSION.as_bytes());
    hasher.update(b"\0");
    hasher.update(filename.as_bytes());
    hasher.finalize().to_hex()
}

pub struct DiskCacheKey {
    path: PathBuf,
    cipher: ChaCha20Poly1305,
}

impl DiskCacheKey {
    pub fn new(dir: &Path, filename: &Filename, content: &str) -> Self {
        let key = derive_key(content.as_bytes());
        Self {
            path: dir.join(cache_filename(filename)),
            cipher: ChaChaPoly1305::new(&key),
        }
    }

    /// Try to read a cached parse result - returns `None` for any cache miss or error.
    pub fn read(&self) -> Option<ParsedFile> {
        let mut data = fs::read(&self.path).ok()?;
        let (_, nonce) = data.split_last_chunk::<NONCE_LEN>()?;
        let nonce = Nonce::from(*nonce);
        data.truncate(data.len() - NONCE_LEN);
        self.cipher.decrypt_in_place(&nonce, b"", &mut data).ok()?;
        if data.as_ptr().addr() % PARSED_FILE_ALIGNMENT == 0 {
            rkyv::from_bytes::<_, RkyvError>(&data).ok()
        } else {
            let mut aligned = AlignedVec::<PARSED_FILE_ALIGNMENT>::with_capacity(data.len());
            aligned.extend_from_slice(&data);
            rkyv::from_bytes::<_, RkyvError>(&aligned).ok()
        }
    }

    /// Write a parse result - any I/O or serialisation failure is silently ignored.
    pub fn write(&self, result: &ParsedFile) {
        let Ok(mut data) = rkyv::to_bytes::<RkyvError>(result) else {
            return;
        };
        let nonce = Nonce::generate();
        let Ok(tag) = self
            .cipher
            .encrypt_inout_detached(&nonce, b"", data.as_mut_slice().into())
        else {
            return;
        };
        data.extend_from_slice(&tag);
        data.extend_from_slice(&nonce);
        let _ = fs::write(&self.path, &data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_string;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("uromyces-cache-test-{name}"));
        fs::create_dir_all(&dir).expect("to create the temporary cache dir");
        dir
    }

    #[test]
    fn test_cache_round_trip() {
        let content: &str = r#"2023-01-01 open Assets:Cash
2023-01-02 * "Payee" "Narration"
  Assets:Cash  10.00 USD
  Income:Salary
"#;

        let dir = temp_dir("round-trip");
        let filename = Filename::new_dummy("test");
        let parsed = parse_string(content, &filename);
        assert_eq!(parsed.entries.len(), 2);

        let cache_key = DiskCacheKey::new(&dir, &filename, content);
        assert!(cache_key.read().is_none(), "empty cache should miss");

        cache_key.write(&parsed);
        let cached = cache_key.read().expect("cache to hit after write");
        assert_eq!(cached, parsed);

        // Changed content derives a different key, so the stale entry fails to decrypt.
        let changed = DiskCacheKey::new(&dir, &filename, "2023-01-01 open Assets:Cash\n");
        assert!(changed.read().is_none(), "changed content should miss");

        fs::remove_dir_all(&dir).expect("to clean up the temporary cache dir");
    }

    #[test]
    fn test_cache_preserves_metadata_types() {
        let content: &str = r#"2023-01-01 open Assets:Cash
2023-01-02 * "Payee" "Narration"
  a-string: "hello"
  an-account: Assets:Cash
  a-tag: #sometag
  a-date: 2023-05-05
  a-bool: TRUE
  an-amount: 10.00 USD
  a-currency: USD
  a-decimal: 1.25
  Assets:Cash  10.00 USD {2.00 USD, 2023-01-01, "label"} @ 3.00 EUR
  Income:Salary
"#;
        let dir = temp_dir("metadata-types");
        let filename = Filename::new_dummy("test");
        let parsed = parse_string(content, &filename);

        let cache_key = DiskCacheKey::new(&dir, &filename, content);
        cache_key.write(&parsed);
        let cached = cache_key.read().expect("cache to hit after write");
        assert_eq!(cached, parsed);

        fs::remove_dir_all(&dir).expect("to clean up the temporary cache dir");
    }

    #[test]
    fn test_interned_strings_are_stored_once() {
        let content: &str = r#"2023-01-01 open Assets:Checking
2023-01-01 open Income:Salary
2023-01-02 * "One"
  Assets:Checking  10.00 USD
  Income:Salary
2023-01-03 * "Two"
  Assets:Checking  20.00 USD
  Income:Salary
2023-01-04 * "Three"
  Assets:Checking  30.00 USD
  Income:Salary
"#;
        let filename = Filename::new_dummy("repeated");
        let parsed = parse_string(content, &filename);
        let bytes = rkyv::to_bytes::<RkyvError>(&parsed).expect("to archive the parse result");

        for repeated in ["Assets:Checking", "USD", &filename] {
            let occurrences = bytes
                .windows(repeated.len())
                .filter(|window| *window == repeated.as_bytes())
                .count();
            assert_eq!(occurrences, 1, "{repeated} should be stored once");
        }
    }
}
