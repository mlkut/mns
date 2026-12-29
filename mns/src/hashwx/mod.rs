// A safe Rust port of the interpreted HashWX implementation.
//
// Derived from HashWX by tevador, licensed under LGPL-3.0-or-later.
// Upstream: https://github.com/tevador/hashwx
// Commit: 74b567a31276a4c5d7cb232a5b7639467f49f961

mod tables;

use tables::{OPCODE_TPL_LOOKUP, SRC_LOOKUP_DEEP, SRC_LOOKUP_SHALLOW};

const NUM_PROGRAMS: usize = 32;
const NUM_REPEATS: usize = 4;
const BRANCH_COUNT: u32 = 32;
const NUM_ALU_OPS: usize = 7;
const REG_SLOTS: usize = 16;
const WRITABLE_SIZE: usize = 16384;
const MEM_BYTES: usize = WRITABLE_SIZE + 8;

const MUL_IMMS: [u8; 3] = [1, 9, 33];

const MUL_OR: u8 = 0;
const MUL_XOR: u8 = 1;
const MUL_ADD: u8 = 2;
const XOR_ROR: u8 = 3;
const ADD_ROR: u8 = 4;
const SUB_ROR: u8 = 5;
const XOR_ASR: u8 = 6;
const ADD_ASR: u8 = 7;
const SUB_ASR: u8 = 8;
const XOR_LSR: u8 = 9;
const ADD_LSR: u8 = 10;
const SUB_LSR: u8 = 11;

const XAS_KINDS: [u8; 9] = [
    XOR_ROR, ADD_ROR, SUB_ROR, XOR_ASR, ADD_ASR, SUB_ASR, XOR_LSR, ADD_LSR, SUB_LSR,
];

// Packed ALU instruction: kind (4 bits), dst (4 bits), src (4 bits), imm (6 bits).
type Op = u32;

#[inline(always)]
fn encode_op(kind: u8, dst: u8, src: u8, imm: u8) -> Op {
    kind as u32 | ((dst as u32) << 4) | ((src as u32) << 8) | ((imm as u32) << 12)
}

#[derive(Clone, Copy, Debug, Default)]
struct Program {
    rmcg_dst: u8,
    rmcg_imm: u8,
    ops: [Op; NUM_ALU_OPS],
    unconditional: bool,
}

type ProgramList = [Program; NUM_PROGRAMS];

#[derive(Clone, Copy, Debug, Default)]
struct SipHashKey {
    k0: u64,
    k1: u64,
}

#[inline(always)]
fn sipround(v: &mut [u64; 4]) {
    v[0] = v[0].wrapping_add(v[1]);
    v[2] = v[2].wrapping_add(v[3]);
    v[1] = v[1].rotate_left(13);
    v[3] = v[3].rotate_left(16);
    v[1] ^= v[0];
    v[3] ^= v[2];
    v[0] = v[0].rotate_left(32);
    v[2] = v[2].wrapping_add(v[1]);
    v[0] = v[0].wrapping_add(v[3]);
    v[1] = v[1].rotate_left(17);
    v[3] = v[3].rotate_left(21);
    v[1] ^= v[2];
    v[3] ^= v[0];
    v[2] = v[2].rotate_left(32);
}

struct SipHashRng {
    key: SipHashKey,
    state: [u64; 4],
    count: u32,
}

impl SipHashRng {
    fn init(key: &SipHashKey, salt: u64) -> Self {
        let mut state = [
            0x736f_6d65_7073_6575 ^ key.k0,
            0x646f_7261_6e64_6f6d ^ key.k1,
            0x6c79_6765_6e65_7261 ^ key.k0,
            0x7465_6462_7974_6573 ^ key.k1,
        ];
        state[3] ^= salt;
        sipround(&mut state);
        state[0] ^= salt;
        state[2] ^= 0xbb;
        sipround(&mut state);
        sipround(&mut state);
        sipround(&mut state);
        Self {
            key: *key,
            state,
            count: 4,
        }
    }

    #[inline(always)]
    fn mix(&mut self) {
        let mut v = [
            self.state[0] ^ self.key.k0,
            self.state[1] ^ self.key.k1,
            self.state[2] ^ self.key.k0,
            self.state[3] ^ self.key.k1,
        ];
        sipround(&mut v);
        sipround(&mut v);
        sipround(&mut v);
        sipround(&mut v);
        self.state = v;
    }

    #[inline(always)]
    fn next(&mut self) -> u64 {
        let mut count = self.count;
        if count == 0 {
            self.mix();
            count = 4;
        }
        count -= 1;
        self.count = count;
        self.state[count as usize]
    }
}

fn gen_mul_kind(select: u64, select_hi: &mut u32) -> u8 {
    let select_lo = select as u32;
    *select_hi = (select >> 32) as u32;
    (select_lo % 3) as u8
}

fn gen_xas_kind(select: u64, select_hi: &mut u32) -> u8 {
    let select_lo = select as u32;
    *select_hi = (select >> 32) as u32;
    XAS_KINDS[(select_lo % 9) as usize]
}

fn gen_destinations(select: &[u32; 7]) -> [u32; 8] {
    let mut dst = [0u32; 8];
    for i in 1..8u32 {
        dst[i as usize] = i;
        let j = (select[(i - 1) as usize] % (i + 1)) as usize;
        dst[i as usize] = dst[j];
        dst[j] = i;
    }
    dst
}

fn gen_sources(dst: &[u32; 8], select: u64, is_deep: bool) -> [u8; 8] {
    let src_perm = if is_deep {
        &SRC_LOOKUP_DEEP[(select % 24) as usize]
    } else {
        &SRC_LOOKUP_SHALLOW[(select % 256) as usize]
    };
    let mut src = [0u8; 8];
    for i in 1..8 {
        src[i] = dst[src_perm[i] as usize] as u8;
    }
    src[0] = 8;
    src
}

fn gen_imm(kind: u8, select: u64) -> u8 {
    if kind <= MUL_ADD {
        MUL_IMMS[(select % 3) as usize]
    } else if kind <= SUB_ROR {
        1 + (select % 63) as u8
    } else {
        1 + (select % 3) as u8
    }
}

fn program_generate(rng: &mut SipHashRng, is_last: bool, is_deep: bool) -> Program {
    let mut selects = [0u64; 8];
    for value in &mut selects {
        *value = rng.next();
    }

    let mut dst_select = [0u32; 7];
    let seq = OPCODE_TPL_LOOKUP[(selects[7] % 35) as usize];
    let mut kinds = [0u8; NUM_ALU_OPS];
    for i in 0..NUM_ALU_OPS {
        kinds[i] = if (seq >> i) & 1 != 0 {
            gen_mul_kind(selects[i], &mut dst_select[i])
        } else {
            gen_xas_kind(selects[i], &mut dst_select[i])
        };
    }

    let dst = gen_destinations(&dst_select);
    let src = gen_sources(&dst, selects[7], is_deep);

    // The RMCG immediate is generated before the seven ALU immediates, and
    // its rotation range is 1..=63.
    let rmcg_imm = 1 + (rng.next() % 63) as u8;
    let mut ops = [Op::default(); NUM_ALU_OPS];
    for i in 0..NUM_ALU_OPS {
        let kind = kinds[i];
        ops[i] = encode_op(
            kind,
            dst[i + 1] as u8,
            src[i + 1],
            gen_imm(kind, rng.next()),
        );
    }

    Program {
        rmcg_dst: dst[0] as u8,
        rmcg_imm,
        ops,
        unconditional: is_last,
    }
}

fn program_list_generate(key: &SipHashKey) -> ProgramList {
    let mut rng = SipHashRng::init(key, u64::MAX);
    let mut programs = [Program::default(); NUM_PROGRAMS];
    for (i, program) in programs.iter_mut().enumerate() {
        *program = program_generate(&mut rng, i == NUM_PROGRAMS - 1, i % 6 == 0);
    }
    programs
}

#[inline(always)]
fn load64(mem: &[u8; MEM_BYTES], addr: u64) -> u64 {
    let offset = (addr & (WRITABLE_SIZE as u64 - 1)) as usize;
    let bytes: [u8; 8] = mem[offset..offset + 8].try_into().unwrap();
    u64::from_le_bytes(bytes)
}

#[inline(always)]
fn apply_reg(op: Op, r: &mut [u64; REG_SLOTS]) {
    let kind = op & 0xf;
    let dst = ((op >> 4) & 0xf) as usize;
    let src = ((op >> 8) & 0xf) as usize;
    let imm = (op >> 12) & 0x3f;
    let d = r[dst];
    let s = r[src];
    r[dst] = match kind {
        k if k == MUL_OR as u32 => (d | imm as u64).wrapping_mul(s),
        k if k == MUL_XOR as u32 => (d ^ imm as u64).wrapping_mul(s),
        k if k == MUL_ADD as u32 => d.wrapping_add(imm as u64).wrapping_mul(s),
        k if k == XOR_ROR as u32 => d.rotate_right(imm) ^ s,
        k if k == ADD_ROR as u32 => d.rotate_right(imm).wrapping_add(s),
        k if k == SUB_ROR as u32 => d.rotate_right(imm).wrapping_sub(s),
        k if k == XOR_ASR as u32 => ((d as i64) >> imm) as u64 ^ s,
        k if k == ADD_ASR as u32 => (((d as i64) >> imm) as u64).wrapping_add(s),
        k if k == SUB_ASR as u32 => (((d as i64) >> imm) as u64).wrapping_sub(s),
        k if k == XOR_LSR as u32 => (d >> imm) ^ s,
        k if k == ADD_LSR as u32 => (d >> imm).wrapping_add(s),
        _ => (d >> imm).wrapping_sub(s),
    };
}

#[inline(always)]
fn apply_mem(op: Op, r: &mut [u64; REG_SLOTS], mem: &[u8; MEM_BYTES]) {
    let kind = op & 0xf;
    let dst = ((op >> 4) & 0xf) as usize;
    let src = ((op >> 8) & 0xf) as usize;
    let imm = (op >> 12) & 0x3f;
    let d = r[dst];
    let s = load64(mem, r[src]);
    r[dst] = match kind {
        k if k == MUL_OR as u32 => (d | imm as u64).wrapping_mul(s),
        k if k == MUL_XOR as u32 => (d ^ imm as u64).wrapping_mul(s),
        k if k == MUL_ADD as u32 => d.wrapping_add(imm as u64).wrapping_mul(s),
        k if k == XOR_ROR as u32 => d.rotate_right(imm) ^ s,
        k if k == ADD_ROR as u32 => d.rotate_right(imm).wrapping_add(s),
        k if k == SUB_ROR as u32 => d.rotate_right(imm).wrapping_sub(s),
        k if k == XOR_ASR as u32 => ((d as i64) >> imm) as u64 ^ s,
        k if k == ADD_ASR as u32 => (((d as i64) >> imm) as u64).wrapping_add(s),
        k if k == SUB_ASR as u32 => (((d as i64) >> imm) as u64).wrapping_sub(s),
        k if k == XOR_LSR as u32 => (d >> imm) ^ s,
        k if k == ADD_LSR as u32 => (d >> imm).wrapping_add(s),
        _ => (d >> imm).wrapping_sub(s),
    };
}

fn execute_reg(
    program: &Program,
    r: &mut [u64; REG_SLOTS],
    mut branch_counter: u32,
    sp: &mut usize,
    mem: &mut [u8; MEM_BYTES],
) -> u32 {
    loop {
        *sp -= 64;
        // The stack pointer only takes multiples of 64 in 0..=16320
        // (256 total stores), so this mask preserves it while letting the
        // compiler prove the slice bounds.
        let base = *sp & 0x3fc0;
        let block = &mut mem[base..base + 64];
        block[0..8].copy_from_slice(&r[7].to_le_bytes());
        block[8..16].copy_from_slice(&r[6].to_le_bytes());
        block[16..24].copy_from_slice(&r[5].to_le_bytes());
        block[24..32].copy_from_slice(&r[4].to_le_bytes());
        block[32..40].copy_from_slice(&r[3].to_le_bytes());
        block[40..48].copy_from_slice(&r[2].to_le_bytes());
        block[48..56].copy_from_slice(&r[1].to_le_bytes());
        block[56..64].copy_from_slice(&r[0].to_le_bytes());

        let dst = (program.rmcg_dst & 15) as usize;
        let temp = r[dst]
            .wrapping_mul(r[8])
            .rotate_right(program.rmcg_imm as u32);
        r[dst] = temp;
        let branch_flag = temp as u32;

        apply_reg(program.ops[0], r);
        apply_reg(program.ops[1], r);
        apply_reg(program.ops[2], r);
        apply_reg(program.ops[3], r);
        apply_reg(program.ops[4], r);
        apply_reg(program.ops[5], r);
        apply_reg(program.ops[6], r);

        if branch_counter != 0 && (program.unconditional || (branch_flag & 32) == 0) {
            branch_counter -= 1;
        } else {
            return branch_counter;
        }
    }
}

fn execute_mem(
    program: &Program,
    r: &mut [u64; REG_SLOTS],
    mut branch_counter: u32,
    mem: &[u8; MEM_BYTES],
) -> u32 {
    loop {
        let dst = (program.rmcg_dst & 15) as usize;
        let temp = r[dst]
            .wrapping_mul(r[8])
            .rotate_right(program.rmcg_imm as u32);
        r[dst] = temp;
        let branch_flag = temp as u32;

        apply_mem(program.ops[0], r, mem);
        apply_mem(program.ops[1], r, mem);
        apply_mem(program.ops[2], r, mem);
        apply_mem(program.ops[3], r, mem);
        apply_mem(program.ops[4], r, mem);
        apply_mem(program.ops[5], r, mem);
        apply_mem(program.ops[6], r, mem);

        if branch_counter != 0 && (program.unconditional || (branch_flag & 32) == 0) {
            branch_counter -= 1;
        } else {
            return branch_counter;
        }
    }
}

/// A seeded HashWX function. It is immutable and can be shared across threads;
/// each thread keeps its own scratch memory.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HashWxFunction {
    key: SipHashKey,
    programs: ProgramList,
}

impl HashWxFunction {
    /// Generate a fresh HashWX function from a 32-byte seed.
    pub(crate) fn new(seed: &[u8; 32]) -> Self {
        let keys = [
            SipHashKey {
                k0: u64::from_le_bytes(seed[0..8].try_into().unwrap()),
                k1: u64::from_le_bytes(seed[8..16].try_into().unwrap()),
            },
            SipHashKey {
                k0: u64::from_le_bytes(seed[16..24].try_into().unwrap()),
                k1: u64::from_le_bytes(seed[24..32].try_into().unwrap()),
            },
        ];
        Self {
            key: keys[1],
            programs: program_list_generate(&keys[0]),
        }
    }

    /// Evaluate the function at a 64-bit input using reusable scratch memory.
    pub(crate) fn hash(&self, input: u64, scratch: &mut HashWxScratch) -> u64 {
        let mut rng = SipHashRng::init(&self.key, input);
        let mut r = [0u64; REG_SLOTS];
        for value in &mut r[..8] {
            *value = rng.next();
        }
        r[8] = ((r[0] ^ r[4]) & !7u64) | 3;

        let mem = &mut scratch.mem;
        let mut sp = WRITABLE_SIZE;
        mem[WRITABLE_SIZE..WRITABLE_SIZE + 8].copy_from_slice(&r[8].to_le_bytes());

        for _ in 0..NUM_REPEATS {
            let mut branch_counter = BRANCH_COUNT;
            for program in &self.programs {
                branch_counter = execute_reg(program, &mut r, branch_counter, &mut sp, mem);
            }
        }
        debug_assert_eq!(sp, 0);

        for _ in 0..NUM_REPEATS {
            let mut branch_counter = BRANCH_COUNT;
            for program in &self.programs {
                branch_counter = execute_mem(program, &mut r, branch_counter, mem);
            }
        }

        let mut a = [r[0], r[1], r[2], r[3]];
        let mut b = [r[4], r[5], r[6], r[7]];
        sipround(&mut a);
        sipround(&mut b);
        a[3] ^ b[3] ^ r[8]
    }
}

/// Reusable per-thread scratch memory for evaluating a [`HashWxFunction`].
pub(crate) struct HashWxScratch {
    mem: Box<[u8; MEM_BYTES]>,
}

impl HashWxScratch {
    pub(crate) fn new() -> Self {
        Self {
            mem: Box::new([0u8; MEM_BYTES]),
        }
    }
}

/// One HashWX context. Create one per thread for sequential use.
pub(crate) struct HashWx {
    function: HashWxFunction,
    scratch: HashWxScratch,
    seeded: bool,
}

impl HashWx {
    pub(crate) fn new() -> Self {
        Self {
            function: HashWxFunction::default(),
            scratch: HashWxScratch::new(),
            seeded: false,
        }
    }

    /// Generate a fresh HashWX function from a 32-byte seed.
    pub(crate) fn set_seed(&mut self, seed: &[u8; 32]) {
        self.function = HashWxFunction::new(seed);
        self.seeded = true;
    }

    /// Evaluate the current function at a 64-bit input.
    pub(crate) fn hash(&mut self, input: u64) -> u64 {
        assert!(self.seeded, "HashWX function must be seeded before hashing");
        self.function.hash(input, &mut self.scratch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed_from_text(text: &[u8]) -> [u8; 32] {
        let mut seed = [0u8; 32];
        seed[..text.len()].copy_from_slice(text);
        seed
    }

    #[test]
    fn upstream_vectors() {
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

    #[test]
    fn golden_vectors_match_vendor_implementation() {
        let seeds: [[u8; 32]; 6] = [
            [0u8; 32],
            [0xffu8; 32],
            std::array::from_fn(|i| i as u8),
            std::array::from_fn(|i| (i as u8).wrapping_mul(37).wrapping_add(11)),
            seed_from_text(b"This is a test seed for hashwx"),
            seed_from_text(b"Lorem ipsum dolor sit amet"),
        ];
        let inputs = [0, 1, 463, 123456, 987654321123456789, u64::MAX];
        let expected: [[u64; 6]; 6] = [
            [
                0x2cc690000e3a1f70,
                0x3a9f0afd767b27a5,
                0x421ce57983e46aeb,
                0xb9af3d8e3ebc99c8,
                0x69db731172c36e63,
                0x79be83f298813cfb,
            ],
            [
                0xa4ccba8656d94570,
                0x521fd007c49c6652,
                0x61005d3c04fd4758,
                0x8a0fdf8978e740ba,
                0x08a228256c55bb73,
                0x4463dcf9dd12693d,
            ],
            [
                0xe92a9e0220544f08,
                0xde3bbe6f99d2d457,
                0x206d04db18f8116a,
                0xfd5d450b767035c5,
                0xd00dd0e7ac2d5ccf,
                0xc939c32ba900a0ab,
            ],
            [
                0x5b7016835e7ef579,
                0x6e2c4b602a9edd53,
                0x3f75a8530097debe,
                0xc4f302990801ffc4,
                0x9affe70f52c6d491,
                0xb5f499cb4b991611,
            ],
            [
                0x973684176f8ee362,
                0xee547dbbec29ecb4,
                0xd70934af63eab4ad,
                0x401983bb07d69b07,
                0x020a89084006aa1d,
                0x60a8fca6dea6d566,
            ],
            [
                0x6462a3f4ff787715,
                0xfa9969f5e69afb16,
                0xcdd045047d7a4f81,
                0x4af38d834a9a8d3d,
                0x6a8a5514432e17a3,
                0x76e3d7d3714263fa,
            ],
        ];

        let mut hasher = HashWx::new();
        for (seed, outputs) in seeds.iter().zip(expected) {
            hasher.set_seed(seed);
            for (input, expected) in inputs.into_iter().zip(outputs) {
                assert_eq!(hasher.hash(input), expected);
            }
        }
    }

    #[test]
    fn shared_function_matches_context() {
        let seed = seed_from_text(b"shared function test");
        let function = HashWxFunction::new(&seed);
        let mut scratch = HashWxScratch::new();
        let mut hasher = HashWx::new();
        hasher.set_seed(&seed);
        for input in [0, 1, 7, 463, u64::MAX] {
            assert_eq!(function.hash(input, &mut scratch), hasher.hash(input));
        }
    }
}
