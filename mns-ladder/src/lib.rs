//! HashWX-backed, BLAKE3-derived MNS aliases.
//!
//! Each alias is found by a real HashWX search over a 32-byte BLAKE3 challenge:
//!
//! * A HashWX function is seeded with a BLAKE3 output for each batch of 463
//!   attempts. One batch reuses the generated function, as upstream recommends.
//! * Each raw result contributes to a 256-bit BLAKE3 digest. A proof requires
//!   that digest to have at least `K` leading zero bits, giving an expected
//!   `2^K` HashWX calls.
//! * A 24-bit MNS word adds one byte to the name. A tier with `N` name bits and
//!   `K` work bits therefore costs an attacker about `2^(N+K)` HashWX calls to
//!   target one chosen name.
//!
//! The proof format supports `K > 64` because the 128-bit attempt counter feeds
//! the final BLAKE3 digest. HashWX's own output is only 64 bits, so using it
//! directly would cap the work below the one-word floor requirement.

use std::ffi::c_void;
use std::fmt;
use std::hint::black_box;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use mns::{PREFIX_EXTRA_VOWEL, PREFIXES, SUFFIX_EXTRA_VOWEL, SUFFIXES};

pub const SECONDS_PER_YEAR: f64 = 365.25 * 24.0 * 3600.0;
pub const LN_2: f64 = std::f64::consts::LN_2;
pub const EULER_GAMMA: f64 = std::f64::consts::EULER_GAMMA;

/// Upstream's Ryzen 3700X reference for native HashWX with 463-nonce batches:
/// 4.4M calls/s across 16 hardware threads, i.e. 275,000 calls/s per hardware
/// thread. Attack-time estimates use this fixed reference, not the speed of
/// the laptop running the demo.
pub const HASHWX_REFERENCE_HPS_PER_THREAD: f64 = 4_400_000.0 / 16.0;

/// Defaults for the explicit adversary used in the time estimate.
pub const DEFAULT_ATTACK_CORES: f64 = 1_000_000.0;
pub const DEFAULT_ATTACK_SPEEDUP: f64 = 1_000.0;

/// Upstream recommends changing the generated HashWX function every 463
/// attempts so the function is amortized but never used for long enough to
/// invite a specialized kernel.
pub const NONCES_PER_SEED: u64 = 463;

/// The minimum expected work, in HashWX calls, for targeting one chosen name.
/// The three-, two-, and one-word tiers sit exactly on this floor; the
/// four-word tier is 4096x above it.
pub const SECURITY_FLOOR_TARGET_BITS: u32 = 92;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tier {
    pub words: u8,
    pub bits: u32,
    /// Additional leading zero bits required in the proof's 256-bit digest.
    pub k_bits: u32,
}

/// The actual protocol targets, not a cost model.
///
/// `N + K` is the targeted-attack exponent in HashWX calls:
///
/// * 4 words: 96 + 8  = 104 bits (instant; 4096x above the floor)
/// * 3 words: 72 + 20 = 92 bits (floor; seconds on one core)
/// * 2 words: 48 + 44 = 92 bits (floor; 2^24 times harder to mint than 3 words)
/// * 1 word:  24 + 68 = 92 bits (floor; 2^24 times harder to mint than 2 words)
pub const TIERS: [Tier; 4] = [
    Tier {
        words: 4,
        bits: 96,
        k_bits: 8,
    },
    Tier {
        words: 3,
        bits: 72,
        k_bits: 20,
    },
    Tier {
        words: 2,
        bits: 48,
        k_bits: 44,
    },
    Tier {
        words: 1,
        bits: 24,
        k_bits: 68,
    },
];

pub fn tier(words: u8) -> Option<Tier> {
    TIERS.into_iter().find(|tier| tier.words == words)
}

pub fn target_attack_bits(tier: Tier) -> u32 {
    tier.bits + tier.k_bits
}

pub fn mint_hashes(tier: Tier) -> u128 {
    1u128 << tier.k_bits
}

#[derive(Debug, Clone, Copy)]
pub struct AttackWork {
    /// Expected HashWX calls to produce an alias matching one chosen name.
    pub target_hashes: f64,
    /// Expected HashWX calls to produce at least one alias for every name.
    pub exhaust_hashes: f64,
}

pub fn attack_work(tier: Tier) -> AttackWork {
    let target_hashes = 2f64.powi(target_attack_bits(tier) as i32);
    let coupon_factor = (tier.bits as f64) * LN_2 + EULER_GAMMA;
    AttackWork {
        target_hashes,
        exhaust_hashes: target_hashes * coupon_factor,
    }
}

/// Estimated seconds for `hashes` work at `hashes_per_sec`.
pub fn work_seconds(hashes: f64, hashes_per_sec: f64) -> f64 {
    hashes / hashes_per_sec
}

/// Adversary work rate used for the time estimate: a reference
/// per-hardware-thread rate multiplied by thread count and per-thread speedup.
pub fn adversary_hashes_per_sec(cores: f64, speedup: f64) -> f64 {
    HASHWX_REFERENCE_HPS_PER_THREAD * cores * speedup
}

/// Speedup per hardware thread over the reference CPU that an attacker with
/// `cores` threads would need to reduce the floor target to one year.
pub fn speedup_for_floor_in_one_year(cores: f64) -> f64 {
    let floor_hashes = 2f64.powi(SECURITY_FLOOR_TARGET_BITS as i32);
    floor_hashes / (HASHWX_REFERENCE_HPS_PER_THREAD * cores * SECONDS_PER_YEAR)
}

// ---------------------------------------------------------------------------
// HashWX FFI
// ---------------------------------------------------------------------------

unsafe extern "C" {
    fn hashwx_alloc(mode: i32) -> *mut c_void;
    fn hashwx_make(context: *mut c_void, seed: *const u8);
    fn hashwx_exec(context: *const c_void, input: u64) -> u64;
    fn hashwx_free(context: *mut c_void);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashWxMode {
    Interpreted,
    Compiled,
}

impl fmt::Display for HashWxMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HashWxMode::Interpreted => f.write_str("interpreted"),
            HashWxMode::Compiled => f.write_str("compiled"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashWxError {
    Allocation,
    CompilationUnavailable,
}

impl fmt::Display for HashWxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HashWxError::Allocation => f.write_str("HashWX context allocation failed"),
            HashWxError::CompilationUnavailable => {
                f.write_str("HashWX compilation is unavailable on this platform")
            }
        }
    }
}

impl std::error::Error for HashWxError {}

/// One HashWX context. Create one per thread; it is deliberately not `Send` or
/// `Sync`, matching upstream's per-thread native context model.
pub struct HashWx {
    context: NonNull<c_void>,
    mode: HashWxMode,
    seeded: bool,
}

impl HashWx {
    /// Prefer the native JIT compiler; fall back to the portable interpreter
    /// when the platform is unsupported or allocation fails.
    pub fn new() -> Result<Self, HashWxError> {
        match Self::with_mode(HashWxMode::Compiled) {
            Ok(hash) => Ok(hash),
            Err(_) => Self::with_mode(HashWxMode::Interpreted),
        }
    }

    pub fn with_mode(mode: HashWxMode) -> Result<Self, HashWxError> {
        let mode_code = match mode {
            HashWxMode::Interpreted => 0,
            HashWxMode::Compiled => 1,
        };
        // SAFETY: enum discriminants match upstream hashwx_type. The returned
        // context is owned exclusively by this value and freed exactly once.
        let raw = unsafe { hashwx_alloc(mode_code) };
        if raw as usize == usize::MAX {
            return Err(HashWxError::CompilationUnavailable);
        }
        let context = NonNull::new(raw).ok_or(HashWxError::Allocation)?;
        Ok(Self {
            context,
            mode,
            seeded: false,
        })
    }

    pub fn mode(&self) -> HashWxMode {
        self.mode
    }

    /// Generate a fresh HashWX function from a 32-byte seed.
    pub fn set_seed(&mut self, seed: &[u8; 32]) {
        // SAFETY: context is live and the seed has exactly HASHWX_SEED_SIZE
        // bytes. hashwx_make does not retain the seed pointer.
        unsafe { hashwx_make(self.context.as_ptr(), seed.as_ptr()) };
        self.seeded = true;
    }

    /// Evaluate the current function at a 64-bit input.
    pub fn hash(&self, input: u64) -> u64 {
        assert!(self.seeded, "HashWX function must be seeded before hashing");
        // SAFETY: context is live and set_seed has successfully generated a
        // function for it.
        unsafe { hashwx_exec(self.context.as_ptr(), input) }
    }
}

impl Drop for HashWx {
    fn drop(&mut self) {
        // SAFETY: this is the sole owner and the pointer came from
        // hashwx_alloc.
        unsafe { hashwx_free(self.context.as_ptr()) };
    }
}

// ---------------------------------------------------------------------------
// BLAKE3 protocol and proof mining
// ---------------------------------------------------------------------------

fn blake3_parts(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(part);
    }
    *hasher.finalize().as_bytes()
}

pub fn identity_from_seed(seed: &[u8; 32]) -> [u8; 32] {
    blake3_parts(&[b"mns-ladder/identity/v1", seed])
}

fn challenge(master_id: &[u8; 32], words: u8) -> [u8; 32] {
    blake3_parts(&[b"mns-ladder/pow/challenge/v1", master_id, &[words]])
}

fn seed_for_batch(challenge: &[u8; 32], batch: u128) -> [u8; 32] {
    blake3_parts(&[
        b"mns-ladder/pow/hashwx-seed/v1",
        challenge,
        &batch.to_be_bytes(),
    ])
}

fn pow_digest(challenge: &[u8; 32], counter: u128, hashwx_hash: u64) -> [u8; 32] {
    blake3_parts(&[
        b"mns-ladder/pow/hashwx-result/v1",
        challenge,
        &counter.to_be_bytes(),
        &hashwx_hash.to_be_bytes(),
    ])
}

fn name_from_digest(digest: &[u8; 32], words: u8) -> String {
    let bytes_needed = words as usize * 3;
    assert!((1..=10).contains(&words), "unsupported MNS word count");
    assert!(
        bytes_needed <= digest.len(),
        "digest does not contain enough bits for {words} words"
    );

    let mut out = String::with_capacity(words as usize * 9 - 1);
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
pub fn encode_word(value: u32) -> String {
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

pub fn leading_zero_bits(bytes: &[u8]) -> u32 {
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
pub struct Proof {
    pub words: u8,
    pub counter: u128,
    pub hashwx_hash: u64,
    pub digest: [u8; 32],
}

pub fn name_for_proof(proof: &Proof) -> String {
    let name_digest = blake3_parts(&[b"mns-ladder/name/v1", &proof.digest, &[proof.words]]);
    name_from_digest(&name_digest, proof.words)
}

fn recompute_counter(master_id: &[u8; 32], words: u8, counter: u128) -> Option<(u64, [u8; 32])> {
    let batch = counter / NONCES_PER_SEED as u128;
    let within = (counter % NONCES_PER_SEED as u128) as u64;
    let challenge = challenge(master_id, words);
    let seed = seed_for_batch(&challenge, batch);
    let mut hasher = HashWx::new().ok()?;
    hasher.set_seed(&seed);
    let raw = hasher.hash(within);
    Some((raw, pow_digest(&challenge, counter, raw)))
}

/// Check a proof against the master identity and the tier's actual target.
///
/// This is deliberately self-contained: it recomputes the HashWX input from
/// `(counter / 463, counter % 463)`, checks the raw HashWX result, rebuilds the
/// 256-bit digest and enforces the tier's K leading zero bits.
pub fn verify_proof(master_id: &[u8; 32], proof: &Proof) -> bool {
    let Some(tier) = tier(proof.words) else {
        return false;
    };
    if leading_zero_bits(&proof.digest) < tier.k_bits {
        return false;
    }
    let Some((raw, digest)) = recompute_counter(master_id, proof.words, proof.counter) else {
        return false;
    };
    raw == proof.hashwx_hash && digest == proof.digest
}

#[derive(Debug, Clone)]
pub struct MiningProgress {
    pub attempts: u128,
    pub elapsed: Duration,
    pub hashes_per_sec: f64,
    pub expected_attempts: u128,
}

#[derive(Debug, Clone)]
pub struct MiningResult {
    pub proof: Proof,
    pub name: String,
    pub elapsed: Duration,
    pub hashes_per_sec: f64,
    pub mode: HashWxMode,
}

#[derive(Debug)]
pub enum MiningError {
    HashWx(HashWxError),
    CounterExhausted,
}

impl fmt::Display for MiningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MiningError::HashWx(error) => error.fmt(f),
            MiningError::CounterExhausted => f.write_str("HashWX search counter exhausted"),
        }
    }
}

impl From<HashWxError> for MiningError {
    fn from(error: HashWxError) -> Self {
        MiningError::HashWx(error)
    }
}

impl std::error::Error for MiningError {}

/// Mine a real HashWX proof for one tier under `master_id`.
///
/// One HashWX function is generated per 463 attempts and then reused for all
/// 463 inputs, following upstream's client-puzzle construction. The callback
/// is invoked at most every ~100 ms and once on success.
pub fn mine_alias<F>(
    master_id: &[u8; 32],
    tier: Tier,
    mut on_progress: F,
) -> Result<MiningResult, MiningError>
where
    F: FnMut(&MiningProgress),
{
    const REPORT_INTERVAL: Duration = Duration::from_millis(100);

    let mut hasher = HashWx::new()?;
    let mode = hasher.mode();
    let challenge = challenge(master_id, tier.words);
    let expected_attempts = mint_hashes(tier);
    let max_batch = (u128::MAX - (NONCES_PER_SEED as u128 - 1)) / NONCES_PER_SEED as u128;
    let start = Instant::now();
    let mut last_report = start;
    let mut batch = 0u128;

    loop {
        if batch > max_batch {
            return Err(MiningError::CounterExhausted);
        }
        let seed = seed_for_batch(&challenge, batch);
        hasher.set_seed(&seed);

        let batch_start = batch * NONCES_PER_SEED as u128;
        for within in 0..NONCES_PER_SEED {
            let counter = batch_start + within as u128;
            let hashwx_hash = hasher.hash(within);
            let digest = pow_digest(&challenge, counter, hashwx_hash);

            if leading_zero_bits(&digest) >= tier.k_bits {
                let elapsed = start.elapsed().max(Duration::from_nanos(1));
                let attempts = counter + 1;
                let progress = MiningProgress {
                    attempts,
                    elapsed,
                    hashes_per_sec: attempts as f64 / elapsed.as_secs_f64(),
                    expected_attempts,
                };
                on_progress(&progress);
                let proof = Proof {
                    words: tier.words,
                    counter,
                    hashwx_hash,
                    digest,
                };
                let name = name_for_proof(&proof);
                return Ok(MiningResult {
                    proof,
                    name,
                    elapsed,
                    hashes_per_sec: attempts as f64 / elapsed.as_secs_f64(),
                    mode,
                });
            }

            if last_report.elapsed() >= REPORT_INTERVAL {
                let elapsed = start.elapsed().max(Duration::from_nanos(1));
                let attempts = counter + 1;
                let progress = MiningProgress {
                    attempts,
                    elapsed,
                    hashes_per_sec: attempts as f64 / elapsed.as_secs_f64(),
                    expected_attempts,
                };
                on_progress(&progress);
                last_report = Instant::now();
            }
        }

        batch = batch.checked_add(1).ok_or(MiningError::CounterExhausted)?;
    }
}

/// Time one HashWX search on this machine: seed generation every 463 attempts
/// plus the HashWX calls themselves, matching the mining loop's work.
pub fn benchmark_hashwx(duration: Duration) -> Result<Benchmark, HashWxError> {
    let mut hasher = HashWx::new()?;
    let mode = hasher.mode();
    let start = Instant::now();
    let challenge = [0x42u8; 32];
    let mut batches = 0u64;
    let mut hashes = 0u128;
    let mut sink = 0u64;

    while start.elapsed() < duration {
        let seed = blake3_parts(&[b"mns-ladder/benchmark/seed/v1", &batches.to_be_bytes()]);
        hasher.set_seed(&seed);
        let batch_start = batches as u128 * NONCES_PER_SEED as u128;
        for within in 0..NONCES_PER_SEED {
            let raw = hasher.hash(within);
            let digest = pow_digest(&challenge, batch_start + within as u128, raw);
            sink ^= black_box(raw) ^ black_box(digest[0] as u64);
            hashes += 1;
        }
        batches += 1;
    }
    black_box(sink);

    let elapsed = start.elapsed().max(Duration::from_nanos(1));
    Ok(Benchmark {
        hashes,
        elapsed,
        hashes_per_sec: hashes as f64 / elapsed.as_secs_f64(),
        mode,
    })
}

#[derive(Debug, Clone)]
pub struct Benchmark {
    pub hashes: u128,
    pub elapsed: Duration,
    pub hashes_per_sec: f64,
    pub mode: HashWxMode,
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

pub fn parse_seed_hex(input: &str) -> Result<[u8; 32], String> {
    if input.len() != 64 {
        return Err(format!(
            "seed must be exactly 64 hex characters (32 bytes), got {}",
            input.len()
        ));
    }
    let bytes = input.as_bytes();
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = hex_nibble(bytes[2 * i])
            .ok_or_else(|| format!("invalid hex character at position {}", 2 * i + 1))?;
        let lo = hex_nibble(bytes[2 * i + 1])
            .ok_or_else(|| format!("invalid hex character at position {}", 2 * i + 2))?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use mns::Name;

    use super::*;

    fn seed_from_text(text: &[u8]) -> [u8; 32] {
        let mut seed = [0u8; 32];
        seed[..text.len()].copy_from_slice(text);
        seed
    }

    #[test]
    fn hashwx_upstream_vectors_agree_in_both_modes() {
        let seed1 = seed_from_text(b"This is a test seed for hashwx");
        let seed2 = seed_from_text(b"Lorem ipsum dolor sit amet");

        for mode in [HashWxMode::Interpreted, HashWxMode::Compiled] {
            let mut hasher = match HashWx::with_mode(mode) {
                Ok(hasher) => hasher,
                Err(HashWxError::CompilationUnavailable) if mode == HashWxMode::Compiled => {
                    continue;
                }
                Err(error) => panic!("{error}"),
            };
            hasher.set_seed(&seed1);
            assert_eq!(hasher.hash(0), 0x973684176f8ee362);
            assert_eq!(hasher.hash(123456), 0x401983bb07d69b07);
            hasher.set_seed(&seed2);
            assert_eq!(hasher.hash(123456), 0x4af38d834a9a8d3d);
            assert_eq!(hasher.hash(987654321123456789), 0x6a8a5514432e17a3);
        }
    }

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
            let mns_name = Name::from_raw((value as u64) << 24).to_string();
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
            encode_word(0x090a0b),
        ]
        .join("-");
        assert_eq!(name_from_digest(&digest, 4), expected);
    }

    #[test]
    fn tiers_match_the_documented_schedule() {
        let expected = [(4, 96, 8), (3, 72, 20), (2, 48, 44), (1, 24, 68)];
        for (tier, (words, bits, k)) in TIERS.into_iter().zip(expected) {
            assert_eq!(tier.words, words);
            assert_eq!(tier.bits, bits);
            assert_eq!(tier.k_bits, k);
            assert_eq!(tier.bits, tier.words as u32 * 24);
        }

        let target_bits: Vec<_> = TIERS.iter().map(|&tier| target_attack_bits(tier)).collect();
        assert_eq!(target_bits, vec![104, 92, 92, 92]);
        assert_eq!(target_bits.iter().min(), Some(&SECURITY_FLOOR_TARGET_BITS));
        assert_eq!(mint_hashes(tier(3).unwrap()), 1_048_576);
    }

    #[test]
    fn attack_work_matches_hashwx_call_counts() {
        let two = attack_work(tier(2).unwrap());
        let one = attack_work(tier(1).unwrap());
        assert_eq!(two.target_hashes, 2f64.powi(92));
        assert_eq!(one.target_hashes, 2f64.powi(92));
        assert!(
            (two.exhaust_hashes / two.target_hashes - (48.0 * LN_2 + EULER_GAMMA)).abs() < 1e-9
        );
        assert!(one.exhaust_hashes < two.exhaust_hashes);

        let four = attack_work(tier(4).unwrap());
        assert_eq!(four.target_hashes, 2f64.powi(104));
    }

    #[test]
    fn a_four_word_hashwx_proof_is_found_and_verified() {
        let seed = [7u8; 32];
        let master_id = identity_from_seed(&seed);
        let four = tier(4).unwrap();
        let result = mine_alias(&master_id, four, |_| {}).unwrap();

        assert_eq!(result.proof.words, 4);
        assert_eq!(result.name.split('-').count(), 4);
        assert_eq!(result.name, name_for_proof(&result.proof));
        assert!(leading_zero_bits(&result.proof.digest) >= four.k_bits);
        assert!(verify_proof(&master_id, &result.proof));

        let wrong_master = identity_from_seed(&[8u8; 32]);
        assert!(!verify_proof(&wrong_master, &result.proof));

        let mut tampered = result.proof.clone();
        tampered.hashwx_hash ^= 1;
        assert!(!verify_proof(&master_id, &tampered));

        let mut bad_digest = result.proof.clone();
        bad_digest.digest[0] ^= 1;
        assert!(!verify_proof(&master_id, &bad_digest));

        let mut wrong_counter = result.proof.clone();
        wrong_counter.counter += 1;
        assert!(!verify_proof(&master_id, &wrong_counter));

        let mut wrong_words = result.proof.clone();
        wrong_words.words = 3;
        assert!(!verify_proof(&master_id, &wrong_words));
    }

    #[test]
    fn shorter_alias_names_are_fresh_strings_not_prefixes() {
        let seed = [9u8; 32];
        let master_id = identity_from_seed(&seed);
        let four = mine_alias(&master_id, tier(4).unwrap(), |_| {}).unwrap();
        let three = Proof {
            words: 3,
            counter: 0,
            hashwx_hash: 0,
            digest: [0x5a; 32],
        };
        let three_name = name_for_proof(&three);
        assert_eq!(three_name.split('-').count(), 3);
        assert!(!four.name.starts_with(&three_name));

        // Even the same proof digest yields unrelated names at different tiers:
        // the word count is part of the name-derivation input.
        let four_from_same_digest = Proof { words: 4, ..three };
        let four_name = name_for_proof(&four_from_same_digest);
        assert_ne!(four_name.split('-').next(), three_name.split('-').next());
    }

    #[test]
    fn full_u128_counter_space_covers_exhaustion_and_high_batches() {
        let floor = 2f64.powi(SECURITY_FLOOR_TARGET_BITS as i32);
        let exhaust_two = floor * (48.0 * LN_2 + EULER_GAMMA);
        assert!(exhaust_two < u128::MAX as f64);
        assert!((u128::MAX as f64) / exhaust_two > 1e9);

        let challenge = [0x42u8; 32];
        assert_ne!(
            seed_for_batch(&challenge, 1u128 << 64),
            seed_for_batch(&challenge, 0)
        );

        // A counter whose batch is far above u64::MAX must recompute through
        // the full HashWX/BLAKE3 path. Fill in the actual raw/digest values;
        // verification then only fails because this arbitrary counter does not
        // happen to meet the 68-bit target.
        let master_id = identity_from_seed(&[1u8; 32]);
        let counter = 1u128 << 100;
        let (hashwx_hash, digest) = recompute_counter(&master_id, 1, counter).unwrap();
        let high_counter = Proof {
            words: 1,
            counter,
            hashwx_hash,
            digest,
        };
        assert!(!verify_proof(&master_id, &high_counter));
    }

    #[test]
    fn benchmark_and_floor_margin_are_finite() {
        let benchmark = benchmark_hashwx(Duration::from_millis(20)).unwrap();
        assert!(benchmark.hashes > 0);
        assert!(benchmark.hashes_per_sec.is_finite());
        let speedup = speedup_for_floor_in_one_year(DEFAULT_ATTACK_CORES);
        assert!(speedup > 1.0);
    }

    #[test]
    fn seed_parser_accepts_hex_and_rejects_bad_input() {
        let seed = parse_seed_hex(&"ab".repeat(32)).unwrap();
        assert!(seed.iter().all(|byte| *byte == 0xab));
        assert!(parse_seed_hex("ab").is_err());
        assert!(parse_seed_hex(&"zz".repeat(32)).is_err());
    }
}
