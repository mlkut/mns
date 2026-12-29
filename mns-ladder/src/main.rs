use std::io::{IsTerminal, Write};
use std::time::Duration;

use mns_ladder::{
    AttackWork, DEFAULT_ATTACK_CORES, DEFAULT_ATTACK_SPEEDUP, HASHWX_REFERENCE_HPS_PER_THREAD,
    MiningProgress, NONCES_PER_SEED, SECONDS_PER_YEAR, TIERS, Tier, adversary_hashes_per_sec,
    attack_work, benchmark_hashwx, hex_encode, identity_from_seed, leading_zero_bits, mine_alias,
    mint_hashes, parse_seed_hex, speedup_for_floor_in_one_year, target_attack_bits, tier,
    work_seconds,
};

const BENCHMARK_DURATION: Duration = Duration::from_millis(350);

#[derive(Debug)]
struct Config {
    seed: Option<[u8; 32]>,
    attacker_cores: f64,
    attacker_speedup: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            seed: None,
            attacker_cores: DEFAULT_ATTACK_CORES,
            attacker_speedup: DEFAULT_ATTACK_SPEEDUP,
        }
    }
}

fn main() {
    let config = match parse_args() {
        Ok(Some(config)) => config,
        Ok(None) => return,
        Err(message) => {
            eprintln!("error: {message}\n\nRun with --help for usage.");
            std::process::exit(2);
        }
    };

    if let Err(message) = run(config) {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
}

fn run(config: Config) -> Result<(), String> {
    let seed = config.seed.unwrap_or_else(|| {
        let mut seed = [0u8; 32];
        getrandom::getrandom(&mut seed).expect("failed to read OS randomness");
        seed
    });
    let master_id = identity_from_seed(&seed);

    println!("MNS ladder: BLAKE3 + HashWX");
    println!("============================");
    println!();
    println!("Each shorter alias is found by its own HashWX proof under the same master");
    println!("identity. A shorter name is not derived as a prefix of a longer alias, and");
    println!("a prefix match from a cheaper tier is not accepted as another tier's proof.");
    println!();
    println!("seed (not secret; pass as --seed to reproduce):");
    println!("  {}", hex_encode(&seed));
    println!("master identity: {}", hex_encode(&master_id));
    println!();

    let benchmark = benchmark_hashwx(BENCHMARK_DURATION)
        .map_err(|error| format!("HashWX benchmark failed: {error}"))?;
    let local_rate = benchmark.hashes_per_sec;
    let local_cores = std::thread::available_parallelism()
        .map(|cores| cores.get())
        .unwrap_or(1);
    let adversary_rate = adversary_hashes_per_sec(config.attacker_cores, config.attacker_speedup);

    println!("Local HashWX benchmark");
    println!("----------------------");
    println!(
        "  mode: {}   measured: {} HashWX calls/s (one thread, {} logical cores available)",
        benchmark.mode,
        format_rate(local_rate),
        local_cores
    );
    println!(
        "  reference for adversary estimates: {} calls/s per hardware thread (upstream 16-thread = 4.40 M)",
        format_rate(HASHWX_REFERENCE_HPS_PER_THREAD)
    );
    println!(
        "  adversary assumption: {} hardware threads x {}x per-thread speedup = {} calls/s",
        format_count(config.attacker_cores as u128),
        format_speedup(config.attacker_speedup),
        format_rate(adversary_rate)
    );
    println!("  These are estimates against an explicit adversary, not guarantees.");
    println!();

    print_schedule(local_rate, local_cores, adversary_rate);

    let four = tier(4).expect("four-word tier");
    let three = tier(3).expect("three-word tier");
    let two = tier(2).expect("two-word tier");
    let one = tier(1).expect("one-word tier");

    println!();
    println!("------------------------------------------------------------");
    println!(
        "4-WORD ALIAS (real HashWX proof, target {} bits)",
        four.k_bits
    );
    println!("------------------------------------------------------------");
    let four_result = mine_alias(&master_id, four, |_| {})
        .map_err(|error| format!("four-word mining failed: {error}"))?;
    print_mining_result(four, &four_result, local_rate, adversary_rate);
    println!(
        "  next shorter tier: 3 words, expected {} HashWX calls (~{} single-thread)",
        format_power_count(mint_hashes(three)),
        format_seconds(work_seconds(mint_hashes(three) as f64, local_rate))
    );

    println!();
    println!("------------------------------------------------------------");
    println!(
        "LIVE GRIND: 3-WORD ALIAS (real HashWX proof, target {} bits)",
        three.k_bits
    );
    println!("------------------------------------------------------------");
    println!(
        "  expected {} HashWX calls (~{} single-thread at the measured rate)",
        format_power_count(mint_hashes(three)),
        format_seconds(work_seconds(mint_hashes(three) as f64, local_rate))
    );
    let interactive = std::io::stderr().is_terminal();
    let three_result = mine_alias(&master_id, three, |progress| {
        if interactive {
            print_progress(progress);
        }
    })
    .map_err(|error| format!("three-word mining failed: {error}"))?;
    if interactive {
        eprintln!();
    }
    print_mining_result(three, &three_result, local_rate, adversary_rate);

    println!();
    println!("------------------------------------------------------------");
    println!("WHAT WOULD IT TAKE TO GO SHORTER? (expected work, not yet mined)");
    println!("------------------------------------------------------------");
    println!(
        "  The 3-, 2-, and 1-word tiers sit on the targeted-attack floor: {} calls.",
        format_power(target_attack_bits(three))
    );
    println!("  From three words down, each shorter tier costs 2^24 times as much to mint.");
    println!();
    print_projection(two, local_rate, local_cores, adversary_rate);
    println!();
    print_projection(one, local_rate, local_cores, adversary_rate);
    println!();
    println!("  The live CLI stops after the three-word alias. The remaining tiers are");
    println!("  projections from the actual HashWX targets above.");
    println!();
    print_footer(config.attacker_cores, config.attacker_speedup);

    Ok(())
}

fn print_schedule(local_rate: f64, _local_cores: usize, adversary_rate: f64) {
    println!("Protocol targets (actual K-bit work requirements)");
    println!("--------------------------------------------------");
    println!("  words   N bits   K bits   target attack    expected mint at measured rate");
    for tier in TIERS {
        println!(
            "  {:>5}   {:>6}   {:>6}   2^{:<3}            {} (~{})",
            tier.words,
            tier.bits,
            tier.k_bits,
            target_attack_bits(tier),
            format_power_count(mint_hashes(tier)),
            format_seconds(work_seconds(mint_hashes(tier) as f64, local_rate))
        );
    }
    println!();
    println!("  Targeting one chosen name costs 2^(N+K) HashWX calls. Exhausting every name");
    println!("  costs about N*ln(2) + 0.577 times more, where N is the name bits.");
    println!(
        "  Adversary time estimates below use {} calls/s (the assumptions above).",
        format_rate(adversary_rate)
    );
    println!("  Work counts are expectations under the BLAKE3/HashWX PRF model;");
    println!("  wall-clock times are estimates for the stated adversary.");
}

fn print_mining_result(
    tier: Tier,
    result: &mns_ladder::MiningResult,
    local_rate: f64,
    adversary_rate: f64,
) {
    println!("  name: {}", result.name);
    println!(
        "  found after {} HashWX calls in {} ({} calls/s, {}, {} mode)",
        format_count(result.proof.counter + 1),
        format_seconds(result.elapsed.as_secs_f64()),
        format_rate(result.hashes_per_sec),
        if result.proof.counter.is_multiple_of(NONCES_PER_SEED as u128) {
            "first input of its seed batch"
        } else {
            "within its seed batch"
        },
        result.mode
    );
    println!(
        "  proof: counter={}, hashwx=0x{:016x}, digest={}...",
        result.proof.counter,
        result.proof.hashwx_hash,
        hex_encode(&result.proof.digest[..6])
    );
    println!(
        "  target: {} leading zero bits observed (K={}), expected mint {} calls",
        leading_zero_bits(&result.proof.digest),
        tier.k_bits,
        format_power_count(mint_hashes(tier))
    );
    let expected = work_seconds(mint_hashes(tier) as f64, local_rate);
    println!(
        "  measured at local rate: {} (expected ~{})",
        format_seconds(result.elapsed.as_secs_f64()),
        format_seconds(expected)
    );
    print_attack_work(tier, adversary_rate);
}

fn print_attack_work(tier: Tier, adversary_rate: f64) {
    let work = attack_work(tier);
    print_attack_work_inner(tier, &work, adversary_rate);
}

fn print_attack_work_inner(tier: Tier, work: &AttackWork, adversary_rate: f64) {
    println!("  attack work (expected HashWX calls; targeting one name is the cheaper attack):");
    println!(
        "    target one name: {} = {} calls  (~{})",
        format_power(target_attack_bits(tier)),
        format_scientific(work.target_hashes),
        format_attack_seconds(work_seconds(work.target_hashes, adversary_rate))
    );
    println!(
        "    exhaust all:     {} calls  (~{})",
        format_scientific(work.exhaust_hashes),
        format_attack_seconds(work_seconds(work.exhaust_hashes, adversary_rate))
    );
}

fn print_projection(tier: Tier, local_rate: f64, local_cores: usize, adversary_rate: f64) {
    let work: AttackWork = attack_work(tier);
    println!(
        "{} tier: {} word{}, N={}, K={}, target attack 2^{}",
        capitalize(if tier.words == 1 { "final" } else { "next" }),
        tier.words,
        if tier.words == 1 { "" } else { "s" },
        tier.bits,
        tier.k_bits,
        target_attack_bits(tier)
    );
    println!(
        "  expected mint: {} HashWX calls (~{} single-thread at measured rate)",
        format_power_count(mint_hashes(tier)),
        format_seconds(work_seconds(mint_hashes(tier) as f64, local_rate))
    );
    if local_cores > 1 {
        println!(
            "  at {} local cores (ideal linear scaling): {}",
            local_cores,
            format_seconds(work_seconds(
                mint_hashes(tier) as f64,
                local_rate * local_cores as f64
            ))
        );
    }
    println!(
        "  target one name: {} calls (~{})",
        format_scientific(work.target_hashes),
        format_attack_seconds(work_seconds(work.target_hashes, adversary_rate))
    );
    println!(
        "  exhaust all:     {} calls (~{})",
        format_scientific(work.exhaust_hashes),
        format_attack_seconds(work_seconds(work.exhaust_hashes, adversary_rate))
    );
}

fn print_footer(attacker_cores: f64, attacker_speedup: f64) {
    println!("How to read this");
    println!("----------------");
    println!("  N            name bits carried by the alias (24 per MNS word)");
    println!("  K            leading zero bits required in the 256-bit BLAKE3 proof digest");
    println!("  HashWX call  one execution of the generated HashWX function for one input");
    println!("  target one   expected calls to produce an alias matching one chosen name");
    println!("  exhaust all  expected calls to produce at least one alias for every name");
    println!();
    println!("  Work counts are expected values under the PRF model for this protocol.");
    println!("  A probabilistic search has no finite upper bound and no positive lower");
    println!("  bound: an attacker can be lucky or unlucky. Times are estimates for the");
    println!("  stated adversary, not guarantees.");
    println!("  Target one is a chosen-name attack; a random collision between two");
    println!("  independently minted aliases costs about 2^(N/2 + K) calls instead.");
    println!();
    let needed = speedup_for_floor_in_one_year(attacker_cores);
    println!("ASIC caveat");
    println!("-----------");
    println!("  No proof-of-work is guaranteed to stay ASIC-resistant. HashWX's author");
    println!("  explicitly does not claim ASIC resistance, only resistance to ordinary");
    println!("  GPU speedups. Work targets can be raised or the suite replaced for new");
    println!("  aliases, but old aliases keep their birth proof.");
    println!(
        "  To bring the 2^{} floor target down to one year at {} hardware threads",
        mns_ladder::SECURITY_FLOOR_TARGET_BITS,
        format_count(attacker_cores as u128)
    );
    println!(
        "  would require a per-thread speedup of ~{}x over the reference. This run assumes {}x.",
        format_speedup(needed),
        format_speedup(attacker_speedup)
    );
}

fn print_progress(progress: &MiningProgress) {
    let mut err = std::io::stderr();
    let _ = write!(
        err,
        "\r  mining: {} HashWX calls | {} calls/s | {:.1} s elapsed | mean {}    ",
        format_count(progress.attempts),
        format_rate(progress.hashes_per_sec),
        progress.elapsed.as_secs_f64(),
        format_count(progress.expected_attempts),
    );
    let _ = err.flush();
}

fn parse_args() -> Result<Option<Config>, String> {
    parse_args_from(std::env::args().skip(1))
}

fn parse_args_from<I>(args: I) -> Result<Option<Config>, String>
where
    I: IntoIterator<Item = String>,
{
    let mut config = Config::default();
    let mut args = args.into_iter();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(None);
            }
            "--seed" => {
                let value = args.next().ok_or("--seed requires a value")?;
                config.seed = Some(parse_seed_hex(&value)?);
            }
            "--attacker-cores" => {
                let value = args.next().ok_or("--attacker-cores requires a value")?;
                let cores = parse_positive(&value, "--attacker-cores")?;
                if cores.fract() != 0.0 {
                    return Err("--attacker-cores must be a whole number".to_string());
                }
                config.attacker_cores = cores;
            }
            "--attacker-speedup" => {
                let value = args.next().ok_or("--attacker-speedup requires a value")?;
                config.attacker_speedup = parse_positive(&value, "--attacker-speedup")?;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    Ok(Some(config))
}

fn parse_positive(value: &str, flag: &str) -> Result<f64, String> {
    let parsed: f64 = value
        .parse()
        .map_err(|_| format!("invalid {flag} value: {value}"))?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return Err(format!("{flag} must be a positive finite number"));
    }
    Ok(parsed)
}

fn print_help() {
    println!(
        "MNS ladder: BLAKE3 + HashWX

Usage: mns-ladder [OPTIONS]

Mines a real 4-word HashWX alias (target {} bits), shows its attack cost, then
mines a real 3-word alias (target {} bits) with a live one-thread search. It
shows the 2-word and 1-word projections and their attack costs.

Options:
  --seed <64 hex chars>          Fixed 32-byte identity seed (default: OS randomness)
  --attacker-cores <count>       Hardware threads in the time-estimate adversary
                                 (default: {})
  --attacker-speedup <factor>    Per-thread speedup over the upstream HashWX
                                 reference CPU (default: {}x)
  -h, --help                     Show this help

Work is measured in HashWX calls. Targeting one chosen name costs an expected
2^(N+K) HashWX calls; N = 24 * words and K = {} / {} / {} / {} bits for the
4 / 3 / 2 / 1-word tiers. Names and proof digests are derived with BLAKE3.
The live search uses one thread and the real HashWX C implementation.",
        tier(4).unwrap().k_bits,
        tier(3).unwrap().k_bits,
        format_count(DEFAULT_ATTACK_CORES as u128),
        format_speedup(DEFAULT_ATTACK_SPEEDUP),
        tier(4).unwrap().k_bits,
        tier(3).unwrap().k_bits,
        tier(2).unwrap().k_bits,
        tier(1).unwrap().k_bits,
    );
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn format_count(value: u128) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn format_power(exp: u32) -> String {
    format!("2^{exp}")
}

fn format_power_count(value: u128) -> String {
    if value <= 10_000_000 {
        format!(
            "{} ({})",
            format_count(value),
            format_power(log2_exact(value))
        )
    } else {
        format!("{} ({:.2e})", format_power(log2_exact(value)), value as f64)
    }
}

fn log2_exact(value: u128) -> u32 {
    assert!(value.is_power_of_two());
    value.trailing_zeros()
}

fn format_rate(rate: f64) -> String {
    if rate >= 1e18 {
        format!("{:.2e}", rate)
    } else if rate >= 1e15 {
        format!("{:.2} P", rate / 1e15)
    } else if rate >= 1e12 {
        format!("{:.2} T", rate / 1e12)
    } else if rate >= 1e9 {
        format!("{:.2} G", rate / 1e9)
    } else if rate >= 1e6 {
        format!("{:.2} M", rate / 1e6)
    } else if rate >= 1e3 {
        format!("{:.1} k", rate / 1e3)
    } else {
        format!("{rate:.0}")
    }
}

fn format_scientific(value: f64) -> String {
    format!("{value:.3e}")
}

fn format_speedup(value: f64) -> String {
    if value >= 1e6 {
        format!("{value:.2e}")
    } else if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}")
    }
}

fn format_seconds(seconds: f64) -> String {
    const MINUTE: f64 = 60.0;
    const HOUR: f64 = 60.0 * MINUTE;
    const DAY: f64 = 24.0 * HOUR;
    let years = seconds / SECONDS_PER_YEAR;

    if seconds < 0.001 {
        format!("{:.1} ms", seconds * 1e3)
    } else if seconds < 1.0 {
        format!("{:.0} ms", seconds * 1e3)
    } else if seconds < MINUTE {
        format!("{seconds:.1} s")
    } else if seconds < HOUR {
        format!("{:.1} min", seconds / MINUTE)
    } else if seconds < DAY {
        format!("{:.1} hr", seconds / HOUR)
    } else if years < 1.0 {
        format!("{:.1} days", seconds / DAY)
    } else if years < 1_000.0 {
        format!("{years:.2} years")
    } else if years < 1_000_000.0 {
        format!("{:.1} thousand years", years / 1_000.0)
    } else if years < 1_000_000_000.0 {
        format!("{:.2} million years", years / 1_000_000.0)
    } else {
        format!("{years:.2e} years")
    }
}

fn format_attack_seconds(seconds: f64) -> String {
    format!("{:.2e} yr", seconds / SECONDS_PER_YEAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn parses_valid_options() {
        let config = parse_args_from(args(&[
            "--seed",
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
            "--attacker-cores",
            "1000",
            "--attacker-speedup",
            "100",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(config.attacker_cores, 1000.0);
        assert_eq!(config.attacker_speedup, 100.0);
        assert_eq!(config.seed.unwrap()[1], 1);
    }

    #[test]
    fn rejects_bad_adversary_assumptions() {
        for bad in ["0", "-1", "nan", "inf"] {
            assert!(parse_args_from(args(&["--attacker-cores", bad])).is_err());
            assert!(parse_args_from(args(&["--attacker-speedup", bad])).is_err());
        }
        assert!(parse_args_from(args(&["--attacker-cores", "1.5"])).is_err());
        assert!(parse_args_from(args(&["--attacker-speedup", "1.5"])).is_ok());
    }

    #[test]
    fn rejects_missing_values_and_unknown_args() {
        assert!(parse_args_from(args(&["--seed"])).is_err());
        assert!(parse_args_from(args(&["--unknown"])).is_err());
    }
}
