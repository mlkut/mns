//! Generate and render MNS names and avatars offline.
//!
//! Three-word names are the default scheme. [`generate_name`] hashes arbitrary
//! input with BLAKE3 and searches for a HashWX proof: each attempt evaluates
//! the seeded HashWX function and hashes the challenge, counter, and result
//! with BLAKE3. A proof succeeds when that digest has `K = 20` leading zero
//! bits. The name is the first 72 bits of a domain-separated BLAKE3 hash of the
//! winning proof digest, encoded as three MNS words.
//!
//! Two-word names are an optional extension behind the non-default
//! `pair-names` feature: `PairName` maps an allocator-assigned ordinal in
//! `0..2^40` to a 48-bit name, with pair avatars behind the same feature.
//! Offchain callers must assign unique ordinals themselves; the small ordinal
//! space is intended to be paired with an external rate-limited allocator.

pub mod avatar;
mod luts;
#[cfg(feature = "pair-names")]
mod pair;
#[cfg(feature = "pair-names")]
mod pair_avatar;

#[cfg(not(target_arch = "wasm32"))]
use std::ffi::c_void;
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use crate::luts::{PREFIX_EXTRA_VOWEL, PREFIXES, SUFFIX_EXTRA_VOWEL, SUFFIXES};
pub use avatar::{
    AvatarError, avatar_value, name_value, render_avatar_svg, render_avatar_svg_with_color,
    render_avatar_terminal,
};
#[cfg(feature = "pair-names")]
pub use pair::PairName;

const NONCES_PER_SEED: u64 = 463;
const WORD_COUNT: u8 = 3;
const K_BITS: u32 = 20;

/// Supported MNS name lengths.
///
/// Three-word names are the default. The two-word variant is available with
/// the non-default `pair-names` feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WordCount {
    /// Two-word names, 48 bits with a `2^40` ordinal cap.
    #[cfg(feature = "pair-names")]
    Two,
    /// Three-word names, 72 bits, mined from arbitrary input (default).
    #[default]
    Three,
}

#[cfg(not(target_arch = "wasm32"))]
const INTERPRETED_MODE: i32 = 0;
#[cfg(not(target_arch = "wasm32"))]
const COMPILED_MODE: i32 = 1;

/// Error returned when a name cannot be generated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerateError {
    /// The HashWX implementation could not be initialized.
    HashWx,
    /// The full 128-bit search counter was exhausted.
    CounterExhausted,
}

impl fmt::Display for GenerateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GenerateError::HashWx => f.write_str("HashWX initialization failed"),
            GenerateError::CounterExhausted => f.write_str("HashWX search counter exhausted"),
        }
    }
}

impl std::error::Error for GenerateError {}

/// Live progress for one name-generation search.
#[derive(Debug, Clone, Copy)]
pub struct GenerateProgress {
    /// HashWX calls completed so far.
    pub attempts: u128,
    /// Expected calls for a successful search: `2^20`.
    pub expected_attempts: u128,
    /// Time elapsed since the search began.
    pub elapsed: Duration,
    /// Average hash attempts completed per second so far.
    pub hashes_per_sec: f64,
}

/// Generate a deterministic 3-word MNS name from arbitrary input bytes.
///
/// The input is hashed with BLAKE3. The expected work is `2^20` HashWX calls.
pub fn generate_name(input: &[u8]) -> Result<String, GenerateError> {
    generate_name_with_progress(input, |_| {})
}

/// Generate a name while reporting live progress at most every ~100 ms.
pub fn generate_name_with_progress<F>(input: &[u8], on_progress: F) -> Result<String, GenerateError>
where
    F: FnMut(GenerateProgress),
{
    let identity = identity_from_input(input);
    let proof = mine_proof(&identity, on_progress)?;
    Ok(name_for_proof(&proof))
}

// ---------------------------------------------------------------------------
// HashWX FFI
// ---------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
unsafe extern "C" {
    fn hashwx_alloc(mode: i32) -> *mut c_void;
    fn hashwx_make(context: *mut c_void, seed: *const u8);
    fn hashwx_exec(context: *const c_void, input: u64) -> u64;
    fn hashwx_free(context: *mut c_void);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HashWxError {
    #[cfg(not(target_arch = "wasm32"))]
    Allocation,
    CompilationUnavailable,
}

/// One HashWX context. Create one per thread; it is deliberately not `Send` or
/// `Sync`, matching upstream's per-thread native context model.
#[cfg(not(target_arch = "wasm32"))]
struct HashWx {
    context: NonNull<c_void>,
    seeded: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl HashWx {
    /// Prefer the native JIT compiler, then fall back to the interpreter.
    fn new() -> Result<Self, HashWxError> {
        Self::with_mode(COMPILED_MODE).or_else(|_| Self::with_mode(INTERPRETED_MODE))
    }

    fn with_mode(mode: i32) -> Result<Self, HashWxError> {
        // SAFETY: enum discriminants match upstream hashwx_type. The returned
        // context is owned exclusively by this value and freed exactly once.
        let raw = unsafe { hashwx_alloc(mode) };
        if raw as usize == usize::MAX {
            return Err(HashWxError::CompilationUnavailable);
        }
        let context = NonNull::new(raw).ok_or(HashWxError::Allocation)?;
        Ok(Self {
            context,
            seeded: false,
        })
    }

    /// Generate a fresh HashWX function from a 32-byte seed.
    fn set_seed(&mut self, seed: &[u8; 32]) {
        // SAFETY: context is live and the seed has exactly HASHWX_SEED_SIZE
        // bytes. hashwx_make does not retain the seed pointer.
        unsafe { hashwx_make(self.context.as_ptr(), seed.as_ptr()) };
        self.seeded = true;
    }

    /// Evaluate the current function at a 64-bit input.
    fn hash(&self, input: u64) -> u64 {
        assert!(self.seeded, "HashWX function must be seeded before hashing");
        // SAFETY: context is live and set_seed has successfully generated a
        // function for it.
        unsafe { hashwx_exec(self.context.as_ptr(), input) }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for HashWx {
    fn drop(&mut self) {
        // SAFETY: this is the sole owner and the pointer came from
        // hashwx_alloc.
        unsafe { hashwx_free(self.context.as_ptr()) };
    }
}

/// wasm32 builds skip the native HashWX C library; generation reports a
/// clean `HashWx` error instead of running an unsupported compiler path.
#[cfg(target_arch = "wasm32")]
struct HashWx;

#[cfg(target_arch = "wasm32")]
impl HashWx {
    fn new() -> Result<Self, HashWxError> {
        Err(HashWxError::CompilationUnavailable)
    }

    #[allow(dead_code)]
    fn with_mode(_mode: i32) -> Result<Self, HashWxError> {
        Err(HashWxError::CompilationUnavailable)
    }

    fn set_seed(&mut self, _seed: &[u8; 32]) {}

    fn hash(&self, _input: u64) -> u64 {
        unreachable!("HashWX is unavailable on wasm32")
    }
}

// ---------------------------------------------------------------------------
// BLAKE3/HashWX name generation
// ---------------------------------------------------------------------------

fn blake3_parts(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(part);
    }
    *hasher.finalize().as_bytes()
}

fn identity_from_input(input: &[u8]) -> [u8; 32] {
    blake3_parts(&[b"mns-namegen/identity/v1", input])
}

fn challenge(identity: &[u8; 32]) -> [u8; 32] {
    blake3_parts(&[b"mns-namegen/pow/challenge/v1", identity, &[WORD_COUNT]])
}

fn seed_for_batch(challenge: &[u8; 32], batch: u128) -> [u8; 32] {
    blake3_parts(&[
        b"mns-namegen/pow/hashwx-seed/v1",
        challenge,
        &batch.to_be_bytes(),
    ])
}

fn pow_digest(challenge: &[u8; 32], counter: u128, hashwx_hash: u64) -> [u8; 32] {
    blake3_parts(&[
        b"mns-namegen/pow/hashwx-result/v1",
        challenge,
        &counter.to_be_bytes(),
        &hashwx_hash.to_be_bytes(),
    ])
}

fn name_from_digest(digest: &[u8; 32]) -> String {
    let bytes_needed = WORD_COUNT as usize * 3;
    let mut out = String::with_capacity(WORD_COUNT as usize * 9 - 1);
    for chunk in digest[..bytes_needed].as_chunks::<3>().0 {
        if !out.is_empty() {
            out.push('-');
        }
        let value = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | chunk[2] as u32;
        out.push_str(&encode_word(value));
    }
    out
}

/// Encode one 24-bit value as one MNS word using the frozen name lists.
fn encode_word(value: u32) -> String {
    assert!(value < (1 << 24), "MNS word value must fit in 24 bits");
    let prefix = ((value >> 14) & 0x3ff) as usize;
    let mid_vowel = ((value >> 12) & 0x3) as usize;
    let suffix = ((value >> 2) & 0x3ff) as usize;
    let end_vowel = (value & 0x3) as usize;

    format!(
        "{}{}{}{}",
        PREFIXES[prefix],
        PREFIX_EXTRA_VOWEL[mid_vowel] as char,
        SUFFIXES[suffix],
        SUFFIX_EXTRA_VOWEL[end_vowel] as char,
    )
}

fn leading_zero_bits(bytes: &[u8]) -> u32 {
    let mut bits = 0;
    for &byte in bytes {
        if byte == 0 {
            bits += 8;
        } else {
            bits += byte.leading_zeros();
            break;
        }
    }
    bits
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Proof {
    counter: u128,
    hashwx_hash: u64,
    digest: [u8; 32],
}

fn name_for_proof(proof: &Proof) -> String {
    let name_digest = blake3_parts(&[b"mns-namegen/name/v1", &proof.digest, &[WORD_COUNT]]);
    name_from_digest(&name_digest)
}

#[cfg(test)]
fn recompute_counter(identity: &[u8; 32], counter: u128) -> Option<(u64, [u8; 32])> {
    let batch = counter / NONCES_PER_SEED as u128;
    let within = (counter % NONCES_PER_SEED as u128) as u64;
    let challenge = challenge(identity);
    let seed = seed_for_batch(&challenge, batch);
    let mut hasher = HashWx::new().ok()?;
    hasher.set_seed(&seed);
    let raw = hasher.hash(within);
    Some((raw, pow_digest(&challenge, counter, raw)))
}

#[cfg(test)]
fn verify_proof(identity: &[u8; 32], proof: &Proof) -> bool {
    if leading_zero_bits(&proof.digest) < K_BITS {
        return false;
    }
    let Some((raw, digest)) = recompute_counter(identity, proof.counter) else {
        return false;
    };
    raw == proof.hashwx_hash && digest == proof.digest
}

fn mine_proof<F>(identity: &[u8; 32], on_progress: F) -> Result<Proof, GenerateError>
where
    F: FnMut(GenerateProgress),
{
    mine_proof_with(
        identity,
        on_progress,
        K_BITS,
        None,
        Duration::from_millis(100),
    )
}

fn mine_proof_with<F>(
    identity: &[u8; 32],
    mut on_progress: F,
    target_bits: u32,
    attempt_limit: Option<u128>,
    report_interval: Duration,
) -> Result<Proof, GenerateError>
where
    F: FnMut(GenerateProgress),
{
    let mut hasher = HashWx::new().map_err(|_| GenerateError::HashWx)?;
    let challenge = challenge(identity);
    let max_batch = (u128::MAX - (NONCES_PER_SEED as u128 - 1)) / NONCES_PER_SEED as u128;
    let start = Instant::now();
    let mut last_report = start;
    let mut batch = 0u128;

    loop {
        if batch > max_batch {
            return Err(GenerateError::CounterExhausted);
        }
        let seed = seed_for_batch(&challenge, batch);
        hasher.set_seed(&seed);

        let batch_start = batch * NONCES_PER_SEED as u128;
        for within in 0..NONCES_PER_SEED {
            let counter = batch_start + within as u128;
            if attempt_limit.is_some_and(|limit| counter >= limit) {
                return Err(GenerateError::CounterExhausted);
            }
            let hashwx_hash = hasher.hash(within);
            let digest = pow_digest(&challenge, counter, hashwx_hash);

            if leading_zero_bits(&digest) >= target_bits {
                return Ok(Proof {
                    counter,
                    hashwx_hash,
                    digest,
                });
            }

            if last_report.elapsed() >= report_interval {
                if let Some(attempts) = counter.checked_add(1) {
                    let elapsed = start.elapsed().max(Duration::from_nanos(1));
                    on_progress(GenerateProgress {
                        attempts,
                        expected_attempts: 1u128.checked_shl(target_bits).unwrap_or(u128::MAX),
                        elapsed,
                        hashes_per_sec: attempts as f64 / elapsed.as_secs_f64(),
                    });
                    last_report = Instant::now();
                }
            }
        }

        batch = batch
            .checked_add(1)
            .ok_or(GenerateError::CounterExhausted)?;
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "pair-names")]
    use crate::PairName;

    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    fn seed_from_text(text: &[u8]) -> [u8; 32] {
        let mut seed = [0u8; 32];
        seed[..text.len()].copy_from_slice(text);
        seed
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn hashwx_upstream_vectors_agree_in_both_modes() {
        let seed1 = seed_from_text(b"This is a test seed for hashwx");
        let seed2 = seed_from_text(b"Lorem ipsum dolor sit amet");

        for mode in [INTERPRETED_MODE, COMPILED_MODE] {
            let mut hasher = match HashWx::with_mode(mode) {
                Ok(hasher) => hasher,
                Err(HashWxError::CompilationUnavailable) if mode == COMPILED_MODE => continue,
                Err(error) => panic!("{error:?}"),
            };
            hasher.set_seed(&seed1);
            assert_eq!(hasher.hash(0), 0x973684176f8ee362);
            assert_eq!(hasher.hash(123456), 0x401983bb07d69b07);
            hasher.set_seed(&seed2);
            assert_eq!(hasher.hash(123456), 0x4af38d834a9a8d3d);
            assert_eq!(hasher.hash(987654321123456789), 0x6a8a5514432e17a3);
        }
    }

    #[cfg(feature = "pair-names")]
    #[test]
    fn word_encoding_uses_the_frozen_mns_codec() {
        assert_eq!(encode_word(0), "babibaby");
        assert_eq!(encode_word(0x00ff_ffff), "zutuzuzu");

        for value in [
            0x000001u32,
            0x000100,
            0x010000,
            0x123456,
            0x555555,
            0xabcdef,
            0xaaaaaa,
            0x7f00ff,
        ] {
            let mns_name = PairName::from_raw((value as u64) << 24).to_string();
            let first_word = mns_name.split('-').next().unwrap();
            assert_eq!(
                encode_word(value),
                first_word,
                "mismatch for 24-bit value {value:#08x}"
            );
        }
    }

    #[test]
    fn name_from_digest_takes_leading_bytes_in_big_endian_order() {
        let mut digest = [0u8; 32];
        for (index, byte) in digest.iter_mut().enumerate() {
            *byte = index as u8;
        }
        let expected = [
            encode_word(0x000102),
            encode_word(0x030405),
            encode_word(0x060708),
        ]
        .join("-");
        assert_eq!(name_from_digest(&digest), expected);
    }

    #[test]
    fn protocol_uses_three_words_and_twenty_work_bits() {
        assert_eq!(WORD_COUNT, 3);
        assert_eq!(K_BITS, 20);
        assert_eq!(WORD_COUNT as u32 * 24, 72);
    }

    #[test]
    fn three_word_proof_vector_verifies_and_rejects_tampering() {
        let input = b"mns-namegen test vector";
        let identity = identity_from_input(input);
        assert_eq!(
            hex(&identity),
            "d3d8a16e59c0ecc44e61558a81cfeac6eb24372c24f53dc4e2fb22a56416230b"
        );

        let proof = Proof {
            counter: 1_768_339,
            hashwx_hash: 0xbf4d_5ac2_ebbb_828d,
            digest: bytes_from_hex(
                "00000ab2038513f5ef1b5d4874eb3a46b42e4ca65ef96a426f8318433e9951b1",
            ),
        };
        assert!(leading_zero_bits(&proof.digest) >= K_BITS);
        assert!(verify_proof(&identity, &proof));
        assert_eq!(name_for_proof(&proof), "bowulusy-buhopafy-pufisuzy");
        assert_eq!(name_for_proof(&proof).split('-').count(), 3);

        assert!(!verify_proof(&identity_from_input(b"other input"), &proof));

        let mut tampered_hash = proof.clone();
        tampered_hash.hashwx_hash ^= 1;
        assert!(!verify_proof(&identity, &tampered_hash));

        let mut bad_digest = proof.clone();
        bad_digest.digest[31] ^= 1;
        assert!(!verify_proof(&identity, &bad_digest));

        let mut wrong_counter = proof.clone();
        wrong_counter.counter += 1;
        assert!(!verify_proof(&identity, &wrong_counter));
    }

    #[test]
    fn mining_helper_reports_progress_and_honours_attempt_limit() {
        let identity = identity_from_input(b"mining helper");
        let challenge = challenge(&identity);

        let proof = mine_proof_with(
            &identity,
            |_| panic!("unexpected progress on immediate success"),
            0,
            Some(1),
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(proof.counter, 0);
        assert_eq!(proof.digest, pow_digest(&challenge, 0, proof.hashwx_hash));

        let mut reports = Vec::new();
        let error = mine_proof_with(
            &identity,
            |progress| reports.push(progress),
            72,
            Some(3),
            Duration::ZERO,
        )
        .unwrap_err();
        assert_eq!(error, GenerateError::CounterExhausted);
        assert_eq!(reports.len(), 3);
        assert_eq!(
            reports.iter().map(|p| p.attempts).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert!(reports.iter().all(|p| p.elapsed > Duration::ZERO));
        assert!(reports.iter().all(|p| p.hashes_per_sec.is_finite()));
    }

    #[test]
    fn full_u128_counter_space_covers_exhaustion_and_high_batches() {
        let exhaust =
            2f64.powi(92) * (72.0 * std::f64::consts::LN_2 + std::f64::consts::EULER_GAMMA);
        assert!(exhaust < u128::MAX as f64);
        assert!((u128::MAX as f64) / exhaust > 1e9);

        let challenge = [0x42u8; 32];
        assert_ne!(
            seed_for_batch(&challenge, 1u128 << 64),
            seed_for_batch(&challenge, 0)
        );

        // A counter whose batch is far above u64::MAX must recompute through
        // the full HashWX/BLAKE3 path. Verification then only fails because
        // this arbitrary counter does not happen to meet the K=20 target.
        let identity = identity_from_input(b"high counter");
        let counter = 1u128 << 100;
        let (hashwx_hash, digest) = recompute_counter(&identity, counter).unwrap();
        let high_counter = Proof {
            counter,
            hashwx_hash,
            digest,
        };
        assert!(!verify_proof(&identity, &high_counter));
    }

    fn bytes_from_hex(text: &str) -> [u8; 32] {
        assert_eq!(text.len(), 64);
        std::array::from_fn(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).unwrap()
        })
    }

    fn hex(bytes: &[u8]) -> String {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(bytes.len() * 2);
        for &byte in bytes {
            out.push(DIGITS[(byte >> 4) as usize] as char);
            out.push(DIGITS[(byte & 0x0f) as usize] as char);
        }
        out
    }
}
