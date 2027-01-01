//! Generate and render MNS names and avatars offline.
//!
//! Three-word names are the default scheme. [`generate_name`] hashes arbitrary
//! input with BLAKE3 and searches for a HashWX proof: each attempt evaluates
//! the seeded HashWX function and hashes the challenge, counter, and result
//! with BLAKE3. A proof succeeds when that digest has `K = 24` leading zero
//! bits. The name is the first 72 bits of a domain-separated BLAKE3 hash of the
//! winning proof digest, encoded as three MNS words.
//!
//! Two-word names are an optional extension behind the non-default
//! `pair-names` feature: `PairName` maps an allocator-assigned ordinal in
//! `0..2^40` to a 48-bit name, with pair avatars behind the same feature.
//! Offchain callers must assign unique ordinals themselves; the small ordinal
//! space is intended to be paired with an external rate-limited allocator.

#![forbid(unsafe_code)]

pub mod avatar;
mod hashwx;
mod luts;
#[cfg(feature = "pair-names")]
mod pair;
#[cfg(feature = "pair-names")]
mod pair_avatar;

use std::fmt;
use std::time::Duration;

use crate::hashwx::HashWx;

use crate::luts::{PREFIX_EXTRA_VOWEL, PREFIXES, SUFFIX_EXTRA_VOWEL, SUFFIXES};
pub use avatar::{
    AvatarError, avatar_value, name_value, render_avatar_svg, render_avatar_svg_with_color,
    render_avatar_terminal,
};
#[cfg(feature = "pair-names")]
pub use pair::PairName;

const NONCES_PER_SEED: u64 = 463;
const WORD_COUNT: u8 = 3;
const K_BITS: u32 = 24;
const MAX_BATCH: u128 = u128::MAX / NONCES_PER_SEED as u128;

fn batch_nonce_count(batch: u128) -> u64 {
    if batch == MAX_BATCH {
        (u128::MAX % NONCES_PER_SEED as u128) as u64 + 1
    } else {
        NONCES_PER_SEED
    }
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod progress_timer {
    use std::time::Duration;

    const FALLBACK_REPORT_ATTEMPTS: u32 = 1 << 16;

    pub(super) struct Timer {
        ticks: u32,
    }

    impl Timer {
        pub(super) fn new() -> Self {
            Self { ticks: 0 }
        }

        pub(super) fn due(&mut self, _interval: Duration) -> bool {
            self.ticks = self.ticks.wrapping_add(1);
            self.ticks >= FALLBACK_REPORT_ATTEMPTS
        }

        pub(super) fn report(&mut self, _attempts: u128) -> (Duration, f64) {
            self.ticks = 0;
            (Duration::ZERO, 0.0)
        }
    }
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
mod progress_timer {
    use std::time::{Duration, Instant};

    pub(super) struct Timer {
        start: Instant,
        last_report: Instant,
    }

    impl Timer {
        pub(super) fn new() -> Self {
            let now = Instant::now();
            Self {
                start: now,
                last_report: now,
            }
        }

        pub(super) fn due(&mut self, interval: Duration) -> bool {
            self.last_report.elapsed() >= interval
        }

        pub(super) fn report(&mut self, attempts: u128) -> (Duration, f64) {
            let elapsed = self.start.elapsed().max(Duration::from_nanos(1));
            self.last_report = Instant::now();
            (elapsed, attempts as f64 / elapsed.as_secs_f64())
        }
    }
}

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

/// Error returned when a name cannot be generated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerateError {
    /// The HashWX computation could not be completed.
    HashWx,
    /// The full 128-bit search counter was exhausted.
    CounterExhausted,
}

impl fmt::Display for GenerateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GenerateError::HashWx => f.write_str("HashWX computation failed"),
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
    /// Expected calls for a successful search: `2^24`.
    pub expected_attempts: u128,
    /// Time elapsed since the search began.
    pub elapsed: Duration,
    /// Average hash attempts completed per second so far.
    pub hashes_per_sec: f64,
}

/// Options controlling how a three-word name is mined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GenerateOptions {
    /// Maximum number of mining worker threads.
    ///
    /// `None` uses the available parallelism, capped at 16. `Some(1)` forces
    /// sequential mining. Values above 16 are capped at 16, and `Some(0)` is
    /// treated as `Some(1)`. Parallel mining is only used on targets with
    /// threads and 32-bit atomics; `wasm32` always mines sequentially.
    pub max_workers: Option<usize>,
}

impl GenerateOptions {
    /// Use sequential mining on the current thread.
    pub const fn sequential() -> Self {
        Self {
            max_workers: Some(1),
        }
    }

    /// Set the maximum number of mining worker threads.
    pub const fn with_max_workers(mut self, max_workers: usize) -> Self {
        self.max_workers = Some(max_workers);
        self
    }
}

/// Generate a deterministic 3-word MNS name from arbitrary input bytes.
///
/// The input is hashed with BLAKE3. The expected work is `2^24` HashWX calls.
pub fn generate_name(input: &[u8]) -> Result<String, GenerateError> {
    generate_name_with_options(input, GenerateOptions::default())
}

/// Generate a deterministic three-word name with explicit mining options.
pub fn generate_name_with_options(
    input: &[u8],
    options: GenerateOptions,
) -> Result<String, GenerateError> {
    generate_name_with_proof_and_options(input, options).map(|(name, _)| name)
}

/// Generate a deterministic three-word name and return the proof (counter and
/// digest) that binds it to `input`.
///
/// Publish the input document and the proof if someone should be able to
/// verify that the name was derived from that document with
/// [`verify_name_proof`].
pub fn generate_name_with_proof(input: &[u8]) -> Result<(String, NameProof), GenerateError> {
    generate_name_with_proof_and_options(input, GenerateOptions::default())
}

/// Generate a deterministic three-word name and proof with explicit mining
/// options.
pub fn generate_name_with_proof_and_options(
    input: &[u8],
    options: GenerateOptions,
) -> Result<(String, NameProof), GenerateError> {
    let identity = identity_from_input(input);
    let proof = mine_proof_with_options(
        &identity,
        |_| {},
        K_BITS,
        None,
        Duration::from_millis(100),
        options,
    )?;
    let name = name_for_proof(&proof);
    Ok((name, proof))
}

/// Generate a name while reporting live progress at most every ~100 ms.
pub fn generate_name_with_progress<F>(input: &[u8], on_progress: F) -> Result<String, GenerateError>
where
    F: FnMut(GenerateProgress),
{
    generate_name_with_progress_and_options(input, on_progress, GenerateOptions::default())
}

/// Generate a name with live progress and explicit mining options.
pub fn generate_name_with_progress_and_options<F>(
    input: &[u8],
    on_progress: F,
    options: GenerateOptions,
) -> Result<String, GenerateError>
where
    F: FnMut(GenerateProgress),
{
    let identity = identity_from_input(input);
    let proof = mine_proof_with_options(
        &identity,
        on_progress,
        K_BITS,
        None,
        Duration::from_millis(100),
        options,
    )?;
    Ok(name_for_proof(&proof))
}

/// A proof that a three-word name was derived from an input document.
///
/// The `counter` is the search nonce. Given the original `input` bytes, a
/// verifier recomputes the HashWX call for that counter, checks the `K = 24`
/// leading-zero-bits target, and derives the name. Verification is cheap
/// compared with mining: it needs one HashWX call rather than about `2^24`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameProof {
    /// The 128-bit search counter (nonce) that succeeded.
    pub counter: u128,
    /// The HashWX result computed for `counter` (also recomputed by verifiers).
    pub hashwx_hash: u64,
    /// The BLAKE3 proof digest with at least `K = 24` leading zero bits.
    pub digest: [u8; 32],
}

/// Error returned when a name proof cannot be verified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyError {
    /// The proof does not match the input or does not meet the work target.
    InvalidProof,
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid name proof")
    }
}

impl std::error::Error for VerifyError {}

/// Verify that `proof` is a valid derivation from `input`, and return the name.
///
/// Recomputes the single HashWX call identified by `proof.counter` (and checks
/// that the proof digest still has `K = 24` leading zero bits), then derives the
/// canonical three-word name. Anyone can replay a valid proof; it shows the
/// name belongs to the input document, not who published it first.
pub fn verify_name_proof(input: &[u8], proof: &NameProof) -> Result<String, VerifyError> {
    if leading_zero_bits(&proof.digest) < K_BITS {
        return Err(VerifyError::InvalidProof);
    }
    let identity = identity_from_input(input);
    let (raw, digest) = recompute_counter(&identity, proof.counter);
    if raw != proof.hashwx_hash || digest != proof.digest {
        return Err(VerifyError::InvalidProof);
    }
    Ok(name_for_proof(proof))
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

const POW_RESULT_DOMAIN: &[u8; 32] = b"mns-namegen/pow/hashwx-result/v1";

struct PowDigest {
    prefix: [u8; 64],
}

impl PowDigest {
    fn new(challenge: &[u8; 32]) -> Self {
        let mut prefix = [0u8; 64];
        prefix[..32].copy_from_slice(POW_RESULT_DOMAIN);
        prefix[32..].copy_from_slice(challenge);
        Self { prefix }
    }

    #[inline(always)]
    fn digest(&self, counter: u128, hashwx_hash: u64) -> [u8; 32] {
        let mut input = [0u8; 88];
        input[..64].copy_from_slice(&self.prefix);
        input[64..80].copy_from_slice(&counter.to_be_bytes());
        input[80..88].copy_from_slice(&hashwx_hash.to_be_bytes());
        *blake3::hash(&input).as_bytes()
    }
}

#[cfg(test)]
fn pow_digest(challenge: &[u8; 32], counter: u128, hashwx_hash: u64) -> [u8; 32] {
    PowDigest::new(challenge).digest(counter, hashwx_hash)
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

fn name_for_proof(proof: &NameProof) -> String {
    let name_digest = blake3_parts(&[b"mns-namegen/name/v1", &proof.digest, &[WORD_COUNT]]);
    name_from_digest(&name_digest)
}

fn recompute_counter(identity: &[u8; 32], counter: u128) -> (u64, [u8; 32]) {
    let batch = counter / NONCES_PER_SEED as u128;
    let within = (counter % NONCES_PER_SEED as u128) as u64;
    let challenge = challenge(identity);
    let pow = PowDigest::new(&challenge);
    let seed = seed_for_batch(&challenge, batch);
    let mut hasher = HashWx::new();
    hasher.set_seed(&seed);
    let raw = hasher.hash(within);
    (raw, pow.digest(counter, raw))
}

#[cfg(test)]
fn verify_proof(identity: &[u8; 32], proof: &NameProof) -> bool {
    if leading_zero_bits(&proof.digest) < K_BITS {
        return false;
    }
    let (raw, digest) = recompute_counter(identity, proof.counter);
    raw == proof.hashwx_hash && digest == proof.digest
}

#[cfg(test)]
fn mine_proof_with<F>(
    identity: &[u8; 32],
    on_progress: F,
    target_bits: u32,
    attempt_limit: Option<u128>,
    report_interval: Duration,
) -> Result<NameProof, GenerateError>
where
    F: FnMut(GenerateProgress),
{
    mine_proof_with_options(
        identity,
        on_progress,
        target_bits,
        attempt_limit,
        report_interval,
        GenerateOptions::default(),
    )
}

#[cfg(all(not(target_arch = "wasm32"), target_has_atomic = "32"))]
fn configured_workers(options: GenerateOptions) -> usize {
    let hard_cap = 16.min(NONCES_PER_SEED as usize);
    match options.max_workers {
        Some(workers) => workers.clamp(1, hard_cap),
        None => std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(hard_cap),
    }
}

fn mine_proof_with_options<F>(
    identity: &[u8; 32],
    mut on_progress: F,
    target_bits: u32,
    attempt_limit: Option<u128>,
    report_interval: Duration,
    options: GenerateOptions,
) -> Result<NameProof, GenerateError>
where
    F: FnMut(GenerateProgress),
{
    #[cfg(all(not(target_arch = "wasm32"), target_has_atomic = "32"))]
    if attempt_limit.is_none() {
        let workers = configured_workers(options);
        if workers > 1 {
            return mine_proof_parallel(
                identity,
                on_progress,
                target_bits,
                report_interval,
                workers,
            );
        }
    }
    let _ = options;

    let mut hasher = HashWx::new();
    let challenge = challenge(identity);
    let pow = PowDigest::new(&challenge);
    let mut timer = progress_timer::Timer::new();
    let mut batch = 0u128;

    loop {
        if batch > MAX_BATCH {
            return Err(GenerateError::CounterExhausted);
        }
        let seed = seed_for_batch(&challenge, batch);
        hasher.set_seed(&seed);

        let batch_start = batch * NONCES_PER_SEED as u128;
        for within in 0..batch_nonce_count(batch) {
            let counter = batch_start + within as u128;
            if attempt_limit.is_some_and(|limit| counter >= limit) {
                return Err(GenerateError::CounterExhausted);
            }
            let hashwx_hash = hasher.hash(within);
            let digest = pow.digest(counter, hashwx_hash);

            if leading_zero_bits(&digest) >= target_bits {
                return Ok(NameProof {
                    counter,
                    hashwx_hash,
                    digest,
                });
            }

            if timer.due(report_interval)
                && let Some(attempts) = counter.checked_add(1)
            {
                let (elapsed, hashes_per_sec) = timer.report(attempts);
                on_progress(GenerateProgress {
                    attempts,
                    expected_attempts: 1u128.checked_shl(target_bits).unwrap_or(u128::MAX),
                    elapsed,
                    hashes_per_sec,
                });
            }
        }

        batch = batch
            .checked_add(1)
            .ok_or(GenerateError::CounterExhausted)?;
    }
}

/// A window of consecutive seed batches searched with a shared work queue.
///
/// Tasks are handed out in ascending counter order. Once the earliest winner
/// is known, workers stop taking later tasks, and the main thread returns the
/// lowest winning counter in the window so parallel mining produces the same
/// proof as a sequential search.
#[cfg(all(not(target_arch = "wasm32"), target_has_atomic = "32"))]
struct MiningWindow {
    pow: PowDigest,
    first_batch: u128,
    functions: Box<[crate::hashwx::HashWxFunction]>,
    target_bits: u32,
    batch_count: u32,
    full_batch_tasks: u32,
    total_tasks: u32,
    next_task: std::sync::atomic::AtomicU32,
    earliest_winner: std::sync::atomic::AtomicU32,
}

#[cfg(all(not(target_arch = "wasm32"), target_has_atomic = "32"))]
fn task_position(task: u32, full_batch_tasks: u32, batch_count: u32) -> (u32, u32) {
    let nonces_per_seed = NONCES_PER_SEED as u32;
    if task < full_batch_tasks {
        (task / nonces_per_seed, task % nonces_per_seed)
    } else {
        (batch_count - 1, task - full_batch_tasks)
    }
}

#[cfg(all(not(target_arch = "wasm32"), target_has_atomic = "32"))]
fn mine_proof_parallel<F>(
    identity: &[u8; 32],
    mut on_progress: F,
    target_bits: u32,
    report_interval: Duration,
    workers: usize,
) -> Result<NameProof, GenerateError>
where
    F: FnMut(GenerateProgress),
{
    use crate::hashwx::{HashWxFunction, HashWxScratch};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, mpsc};

    debug_assert!((1..=16).contains(&workers));

    std::thread::scope(|scope| -> Result<NameProof, GenerateError> {
        let mut senders = Vec::with_capacity(workers);
        let mut receivers = Vec::with_capacity(workers);

        for _ in 0..workers {
            let (job_tx, job_rx) = mpsc::channel::<Arc<MiningWindow>>();
            let (result_tx, result_rx) = mpsc::channel::<Option<(u128, u64, [u8; 32])>>();
            scope.spawn(move || {
                let mut scratch = HashWxScratch::new();
                while let Ok(window) = job_rx.recv() {
                    let mut best = None;
                    loop {
                        let task = window.next_task.fetch_add(1, Ordering::Relaxed);
                        if task >= window.total_tasks {
                            break;
                        }
                        if task > window.earliest_winner.load(Ordering::Relaxed) {
                            break;
                        }
                        let (batch_offset, within) =
                            task_position(task, window.full_batch_tasks, window.batch_count);
                        let function = &window.functions[batch_offset as usize];
                        let counter = (window.first_batch + u128::from(batch_offset))
                            * NONCES_PER_SEED as u128
                            + u128::from(within);
                        let hash = function.hash(u64::from(within), &mut scratch);
                        let digest = window.pow.digest(counter, hash);
                        if leading_zero_bits(&digest) >= window.target_bits {
                            window.earliest_winner.fetch_min(task, Ordering::Relaxed);
                            best = Some((counter, hash, digest));
                            break;
                        }
                    }
                    if result_tx.send(best).is_err() {
                        break;
                    }
                }
            });
            senders.push(job_tx);
            receivers.push(result_rx);
        }

        let challenge = challenge(identity);
        let window_batches = (workers as u64) * 8;
        let mut timer = progress_timer::Timer::new();
        let mut first_batch = 0u128;

        loop {
            if first_batch > MAX_BATCH {
                return Err(GenerateError::CounterExhausted);
            }
            let remaining = MAX_BATCH - first_batch + 1;
            let batch_count = u128::from(window_batches).min(remaining) as u64;
            let functions: Vec<HashWxFunction> = (0..batch_count)
                .map(|offset| {
                    let batch = first_batch + u128::from(offset);
                    HashWxFunction::new(&seed_for_batch(&challenge, batch))
                })
                .collect();
            let last_batch = first_batch + u128::from(batch_count - 1);
            let last_nonce_count = batch_nonce_count(last_batch) as u32;
            let (full_batch_tasks, total_tasks) = if last_nonce_count == NONCES_PER_SEED as u32 {
                let total = batch_count as u32 * NONCES_PER_SEED as u32;
                (total, total)
            } else {
                let full = (batch_count as u32 - 1) * NONCES_PER_SEED as u32;
                (full, full + last_nonce_count)
            };
            let window = Arc::new(MiningWindow {
                pow: PowDigest::new(&challenge),
                first_batch,
                functions: functions.into_boxed_slice(),
                target_bits,
                batch_count: batch_count as u32,
                full_batch_tasks,
                total_tasks,
                next_task: AtomicU32::new(0),
                earliest_winner: AtomicU32::new(u32::MAX),
            });

            for sender in &senders {
                if sender.send(Arc::clone(&window)).is_err() {
                    return Err(GenerateError::HashWx);
                }
            }

            let mut best: Option<(u128, u64, [u8; 32])> = None;
            for receiver in &receivers {
                let result = receiver.recv().map_err(|_| GenerateError::HashWx)?;
                if let Some(candidate) = result
                    && best.is_none_or(|(counter, _, _)| candidate.0 < counter)
                {
                    best = Some(candidate);
                }
            }
            if let Some((counter, hashwx_hash, digest)) = best {
                return Ok(NameProof {
                    counter,
                    hashwx_hash,
                    digest,
                });
            }

            let next_batch = first_batch + u128::from(batch_count);
            if timer.due(report_interval)
                && let Some(last_attempt) = next_batch
                    .checked_mul(NONCES_PER_SEED as u128)
                    .and_then(|attempts| attempts.checked_sub(1))
            {
                let attempts = last_attempt.saturating_add(1);
                let (elapsed, hashes_per_sec) = timer.report(attempts);
                on_progress(GenerateProgress {
                    attempts,
                    expected_attempts: 1u128.checked_shl(target_bits).unwrap_or(u128::MAX),
                    elapsed,
                    hashes_per_sec,
                });
            }
            first_batch = next_batch;
        }
    })
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "pair-names")]
    use crate::PairName;

    use super::*;

    fn seed_from_text(text: &[u8]) -> [u8; 32] {
        let mut seed = [0u8; 32];
        seed[..text.len()].copy_from_slice(text);
        seed
    }

    #[test]
    fn hashwx_upstream_vectors() {
        let seed1 = seed_from_text(b"This is a test seed for hashwx");
        let seed2 = seed_from_text(b"Lorem ipsum dolor sit amet");

        let mut hasher = HashWx::new();
        hasher.set_seed(&seed1);
        assert_eq!(hasher.hash(0), 0x973684176f8ee362);
        assert_eq!(hasher.hash(123456), 0x401983bb07d69b07);
        hasher.set_seed(&seed2);
        assert_eq!(hasher.hash(123456), 0x4af38d834a9a8d3d);
        assert_eq!(hasher.hash(987654321123456789), 0x6a8a5514432e17a3);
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
    fn protocol_uses_three_words_and_twenty_four_work_bits() {
        assert_eq!(WORD_COUNT, 3);
        assert_eq!(K_BITS, 24);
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

        let proof = NameProof {
            counter: 7_162_726,
            hashwx_hash: 0x37b1_8224_c133_f658,
            digest: bytes_from_hex(
                "0000000a07315086a12904a489abfe3cc8dc323e57e5d3c6104a465f84aac4c0",
            ),
        };
        assert!(leading_zero_bits(&proof.digest) >= K_BITS);
        assert!(verify_proof(&identity, &proof));
        assert_eq!(name_for_proof(&proof), "rilujalo-mokamoby-ranahala");
        assert_eq!(
            verify_name_proof(input, &proof),
            Ok("rilujalo-mokamoby-ranahala".to_string())
        );
        assert_eq!(
            verify_name_proof(b"other input", &proof),
            Err(VerifyError::InvalidProof)
        );
        let mut bad_digest =
            bytes_from_hex("0000000a07315086a12904a489abfe3cc8dc323e57e5d3c6104a465f84aac4c0");
        bad_digest[31] ^= 1;
        assert_eq!(
            verify_name_proof(
                input,
                &NameProof {
                    digest: bad_digest,
                    ..proof
                }
            ),
            Err(VerifyError::InvalidProof)
        );
        assert_eq!(name_for_proof(&proof).split('-').count(), 3);

        assert!(!verify_proof(&identity_from_input(b"other input"), &proof));

        let mut tampered_hash = proof;
        tampered_hash.hashwx_hash ^= 1;
        assert!(!verify_proof(&identity, &tampered_hash));

        let mut bad_digest = proof;
        bad_digest.digest[31] ^= 1;
        assert!(!verify_proof(&identity, &bad_digest));

        let mut wrong_counter = proof;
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
        // this arbitrary counter does not happen to meet the K=24 target.
        let identity = identity_from_input(b"high counter");
        let counter = 1u128 << 100;
        let (hashwx_hash, digest) = recompute_counter(&identity, counter);
        let high_counter = NameProof {
            counter,
            hashwx_hash,
            digest,
        };
        assert!(!verify_proof(&identity, &high_counter));
    }

    #[cfg(all(not(target_arch = "wasm32"), target_has_atomic = "32"))]
    #[test]
    fn parallel_mining_matches_sequential_proofs() {
        for input in [
            b"parallel proof one".as_slice(),
            b"parallel proof two".as_slice(),
        ] {
            let identity = identity_from_input(input);
            for target_bits in [0, 8] {
                let sequential = mine_proof_with(
                    &identity,
                    |_| {},
                    target_bits,
                    Some(u128::MAX),
                    Duration::ZERO,
                )
                .unwrap();
                let parallel =
                    mine_proof_with(&identity, |_| {}, target_bits, None, Duration::ZERO).unwrap();
                assert_eq!(parallel, sequential);
                assert!(leading_zero_bits(&parallel.digest) >= target_bits);
            }
        }
    }

    #[test]
    fn generate_options_control_worker_count() {
        #[cfg(all(not(target_arch = "wasm32"), target_has_atomic = "32"))]
        {
            assert_eq!(
                configured_workers(GenerateOptions {
                    max_workers: Some(0)
                }),
                1
            );
            assert_eq!(configured_workers(GenerateOptions::sequential()), 1);
            assert_eq!(
                configured_workers(GenerateOptions {
                    max_workers: Some(2)
                }),
                2
            );
            assert_eq!(
                configured_workers(GenerateOptions {
                    max_workers: Some(100)
                }),
                16
            );
            let auto = configured_workers(GenerateOptions::default());
            assert!((1..=16).contains(&auto));
        }

        let identity = identity_from_input(b"options worker test");
        for target_bits in [0, 8] {
            let sequential = mine_proof_with_options(
                &identity,
                |_| {},
                target_bits,
                None,
                Duration::ZERO,
                GenerateOptions::sequential(),
            )
            .unwrap();
            let zero_clamped = mine_proof_with_options(
                &identity,
                |_| {},
                target_bits,
                None,
                Duration::ZERO,
                GenerateOptions {
                    max_workers: Some(0),
                },
            )
            .unwrap();
            let parallel = mine_proof_with_options(
                &identity,
                |_| {},
                target_bits,
                None,
                Duration::ZERO,
                GenerateOptions::default(),
            )
            .unwrap();
            assert_eq!(sequential, zero_clamped);
            assert_eq!(sequential, parallel);
        }
    }

    #[test]
    fn pow_digest_matches_incremental_hasher() {
        let challenge = [0x5au8; 32];
        let counter = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210u128;
        let hashwx_hash = 0xdead_beef_cafe_babeu64;
        let expected = blake3_parts(&[
            b"mns-namegen/pow/hashwx-result/v1",
            &challenge,
            &counter.to_be_bytes(),
            &hashwx_hash.to_be_bytes(),
        ]);
        assert_eq!(pow_digest(&challenge, counter, hashwx_hash), expected);
    }

    #[test]
    fn counter_space_covers_final_partial_batch() {
        assert_eq!(batch_nonce_count(0), NONCES_PER_SEED);
        let last_count = batch_nonce_count(MAX_BATCH);
        assert_eq!(last_count, (u128::MAX % NONCES_PER_SEED as u128) as u64 + 1);
        assert!((1..=NONCES_PER_SEED).contains(&last_count));
        assert_eq!(
            MAX_BATCH * NONCES_PER_SEED as u128 + u128::from(last_count - 1),
            u128::MAX
        );
    }

    #[cfg(all(not(target_arch = "wasm32"), target_has_atomic = "32"))]
    #[test]
    fn parallel_task_order_covers_partial_final_batch() {
        let batch_count = 3u32;
        let last_count = batch_nonce_count(MAX_BATCH) as u32;
        let full_batch_tasks = (batch_count - 1) * NONCES_PER_SEED as u32;
        let total_tasks = full_batch_tasks + last_count;
        let first_batch = MAX_BATCH - 2;
        assert!(last_count < NONCES_PER_SEED as u32);

        let mut previous = None;
        for task in 0..total_tasks {
            let (batch_offset, within) = task_position(task, full_batch_tasks, batch_count);
            assert!(batch_offset < batch_count);
            assert!(u64::from(within) < batch_nonce_count(first_batch + u128::from(batch_offset)));
            let counter = (first_batch + u128::from(batch_offset)) * NONCES_PER_SEED as u128
                + u128::from(within);
            assert_eq!(
                counter,
                first_batch * NONCES_PER_SEED as u128 + u128::from(task)
            );
            if let Some(previous) = previous {
                assert_eq!(counter, previous + 1);
            }
            previous = Some(counter);
        }
        assert_eq!(previous, Some(u128::MAX));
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
