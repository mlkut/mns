use std::ffi::OsString;
use std::io::{self, IsTerminal, Read, Write};

use mns_namegen::{
    AvatarError, GenerateProgress, generate_name, generate_name_with_progress,
    render_avatar_terminal,
};

const USAGE: &str = "\
Usage: mns-namegen [OPTIONS] [TEXT]

Generate a three-word MNS name from TEXT, or read TEXT from standard input
when no TEXT is given. The input is hashed with BLAKE3 before mining.

When stdout is a terminal, the name is shown beside its terminal avatar.
When stdout is redirected it receives the plain one-line name; pass --avatar
to also render the avatar card to stderr. Progress is shown on stderr only
when stderr is a terminal. With no TEXT and an interactive stdin, this help is
printed with an error.

Options:
  -a, --avatar   force the avatar card (stderr when stdout is redirected)
  -h, --help     show this help
  --             treat the following argument as TEXT

Examples:
  mns-namegen \"hello\"
  printf 'hello' | mns-namegen
  mns-namegen --avatar \"hello\"
";

const SPINNER: [char; 4] = ['|', '/', '-', '\\'];
const BAR_WIDTH: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AvatarOutput {
    StdoutCard,
    StderrCard,
    None,
}

fn avatar_output(stdout_is_tty: bool, avatar_requested: bool) -> AvatarOutput {
    if stdout_is_tty {
        AvatarOutput::StdoutCard
    } else if avatar_requested {
        AvatarOutput::StderrCard
    } else {
        AvatarOutput::None
    }
}

fn main() {
    let mut show_avatar = false;
    let mut show_help = false;
    let mut positional_only = false;
    let mut positionals: Vec<OsString> = Vec::new();

    for arg in std::env::args_os().skip(1) {
        if !positional_only {
            match arg.to_str() {
                Some("-h" | "--help") => {
                    show_help = true;
                    continue;
                }
                Some("-a" | "--avatar") => {
                    show_avatar = true;
                    continue;
                }
                Some("--") => {
                    positional_only = true;
                    continue;
                }
                Some(option) if option.starts_with('-') && option != "-" => {
                    eprintln!("error: unknown option: {option}\n\n{USAGE}");
                    std::process::exit(2);
                }
                _ => {}
            }
        }
        positionals.push(arg);
    }

    if show_help {
        print!("{USAGE}");
        return;
    }
    if positionals.len() > 1 {
        eprintln!("error: expected at most one argument\n\n{USAGE}");
        std::process::exit(2);
    }

    let input = match positionals.pop() {
        Some(arg) => match arg.into_string() {
            Ok(text) => text.into_bytes(),
            Err(_) => {
                eprintln!("error: input text must be valid UTF-8");
                std::process::exit(2);
            }
        },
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

    let progress_enabled = io::stderr().is_terminal();
    let avatar_destination = avatar_output(io::stdout().is_terminal(), show_avatar);
    if progress_enabled {
        eprintln!("Searching for a three-word name (expected ~1,048,576 HashWX calls)...");
    }

    let result = if progress_enabled {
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
        Ok(name) => match avatar_destination {
            AvatarOutput::StdoutCard => match render_terminal_card(&name) {
                Ok(card) => println!("\n{card}\n"),
                Err(error) => {
                    println!("{name}");
                    eprintln!("warning: could not render avatar: {error}");
                }
            },
            AvatarOutput::StderrCard => {
                println!("{name}");
                let _ = io::stdout().flush();
                match render_terminal_card(&name) {
                    Ok(card) => eprintln!("\n{card}\n"),
                    Err(error) => eprintln!("warning: could not render avatar: {error}"),
                }
            }
            AvatarOutput::None => println!("{name}"),
        },
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    }
}

fn render_terminal_card(name: &str) -> Result<String, AvatarError> {
    let avatar = render_avatar_terminal(name)?;
    let words: Vec<&str> = name.split('-').collect();
    if words.len() != 3 {
        return Err(AvatarError::InvalidName);
    }
    let labels = [
        format!("{}-", words[0]),
        format!("{}-", words[1]),
        words[2].to_string(),
    ];
    let avatar_lines: Vec<&str> = avatar.lines().collect();
    let start = avatar_lines.len().saturating_sub(labels.len()) / 2;
    let mut lines = Vec::with_capacity(avatar_lines.len());

    for (row, avatar_line) in avatar_lines.iter().enumerate() {
        if let Some(label) = row.checked_sub(start).and_then(|i| labels.get(i)) {
            lines.push(format!("{avatar_line}  {label}"));
        } else {
            lines.push(avatar_line.trim_end().to_string());
        }
    }
    Ok(lines.join("\n"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avatar_output_follows_stdout_and_explicit_request() {
        assert_eq!(avatar_output(false, false), AvatarOutput::None);
        assert_eq!(avatar_output(false, true), AvatarOutput::StderrCard);
        assert_eq!(avatar_output(true, false), AvatarOutput::StdoutCard);
        assert_eq!(avatar_output(true, true), AvatarOutput::StdoutCard);
    }

    #[test]
    fn terminal_card_places_the_name_beside_the_avatar() {
        let card = render_terminal_card("negunihu-powanajo-himojajy").unwrap();
        let lines: Vec<&str> = card.lines().collect();
        assert_eq!(lines.len(), 6);
        assert!(lines[1].ends_with("  negunihu-"), "{:?}", lines[1]);
        assert!(lines[2].ends_with("  powanajo-"), "{:?}", lines[2]);
        assert!(lines[3].ends_with("  himojajy"), "{:?}", lines[3]);
        assert!(!lines[0].contains("negunihu"));
        assert_eq!(lines[1].chars().count(), 13 + 2 + 9);
    }

    #[test]
    fn terminal_card_rejects_an_invalid_name() {
        assert_eq!(
            render_terminal_card("not-a-mns-name"),
            Err(AvatarError::InvalidName)
        );
    }
}
