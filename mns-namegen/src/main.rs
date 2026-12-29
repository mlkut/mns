use std::io::{self, IsTerminal, Read, Write};

use mns_namegen::{GenerateProgress, generate_name, generate_name_with_progress};

const USAGE: &str = "\
Usage: mns-namegen [TEXT]

Generate a 3-word MNS name from TEXT, or from standard input when TEXT is
omitted. The input is hashed with BLAKE3 before mining.

Examples:
  mns-namegen \"hello\"
  printf 'hello' | mns-namegen
";

const SPINNER: [char; 4] = ['|', '/', '-', '\\'];
const BAR_WIDTH: usize = 20;

fn main() {
    let mut args = std::env::args().skip(1);
    let input = match args.next() {
        Some(arg) if arg == "-h" || arg == "--help" => {
            print!("{USAGE}");
            return;
        }
        Some(arg) => {
            if args.next().is_some() {
                eprintln!("error: expected at most one argument\n\n{USAGE}");
                std::process::exit(2);
            }
            arg.into_bytes()
        }
        None if io::stdin().is_terminal() => {
            eprintln!("error: no input text provided\n\n{USAGE}");
            std::process::exit(2);
        }
        None => {
            let mut input = Vec::new();
            if let Err(error) = io::stdin().read_to_end(&mut input) {
                eprintln!("error: failed to read standard input: {error}");
                std::process::exit(1);
            }
            input
        }
    };

    let interactive = io::stderr().is_terminal();
    if interactive {
        eprintln!("Searching for a 3-word name (expected ~1,048,576 HashWX calls)...");
    }

    let result = if interactive {
        let mut frame = 0usize;
        let result = generate_name_with_progress(&input, |progress| {
            draw_progress(progress, frame);
            frame = frame.wrapping_add(1);
        });
        clear_progress();
        result
    } else {
        generate_name(&input)
    };

    match result {
        Ok(name) => println!("{name}"),
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    }
}

fn draw_progress(progress: GenerateProgress, frame: usize) {
    let fraction = progress.attempts as f64 / progress.expected_attempts as f64;
    let filled = (fraction.min(1.0) * BAR_WIDTH as f64).floor() as usize;
    let bar = format!("{}{}", "#".repeat(filled), "-".repeat(BAR_WIDTH - filled));
    let status = if fraction >= 1.0 {
        "past mean".to_string()
    } else {
        format!("{:.0}% of mean", fraction * 100.0)
    };
    let mean_secs = progress.expected_attempts as f64 / progress.hashes_per_sec;
    let spinner = SPINNER[frame % SPINNER.len()];

    let mut err = io::stderr();
    let _ = write!(
        err,
        "\r\x1b[2K{spinner} grinding [{bar}] {status} | {:.1}s | {}/s | mean ~{:.1}s",
        progress.elapsed.as_secs_f64(),
        format_rate(progress.hashes_per_sec),
        mean_secs,
    );
    let _ = err.flush();
}

fn clear_progress() {
    let mut err = io::stderr();
    let _ = write!(err, "\r\x1b[2K");
    let _ = err.flush();
}

fn format_rate(rate: f64) -> String {
    if rate >= 1e9 {
        format!("{:.2}G", rate / 1e9)
    } else if rate >= 1e6 {
        format!("{:.1}M", rate / 1e6)
    } else if rate >= 1e3 {
        format!("{:.1}k", rate / 1e3)
    } else {
        format!("{rate:.0}")
    }
}
