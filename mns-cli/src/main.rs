use std::ffi::{OsStr, OsString};
use std::io::{self, IsTerminal, Read, Write};
use std::time::Instant;

use mns::{
    AvatarError, GenerateProgress, PairName, WordCount, generate_name, generate_name_with_progress,
};

const USAGE: &str = "\
Usage: mns-namegen [OPTIONS] [TEXT]

Generate a three-word MNS name from TEXT, or read TEXT from standard input
when no TEXT is given. The input is hashed with BLAKE3 before mining.

Pass --words 2 with --ordinal N to encode an allocator-assigned ordinal as a
two-word name instead. Offchain callers are responsible for unique ordinals.

When stdout is a terminal, the name is shown beside its terminal avatar.
When stdout is redirected it receives the plain one-line name; pass --avatar
to also render the avatar card to stderr. Progress is shown on stderr only
when stderr is a terminal. With no TEXT and an interactive stdin, this help is
printed with an error.

Options:
  -w, --words <2|3>  name length (default: 3)
      --ordinal <N>  ordinal for --words 2
  -a, --avatar       force the avatar card (stderr when stdout is redirected)
  -h, --help         show this help
  --                 treat the following argument as TEXT

Examples:
  mns-namegen \"hello\"
  printf 'hello' | mns-namegen
  mns-namegen --words 2 --ordinal 42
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

#[derive(Debug, PartialEq, Eq)]
struct Options {
    show_help: bool,
    show_avatar: bool,
    words: WordCount,
    ordinal: Option<u64>,
    positionals: Vec<OsString>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            show_help: false,
            show_avatar: false,
            words: WordCount::default(),
            ordinal: None,
            positionals: Vec::new(),
        }
    }
}

fn parse_options(args: impl IntoIterator<Item = OsString>) -> Result<Options, String> {
    let args: Vec<OsString> = args.into_iter().collect();
    let mut options = Options::default();
    let mut positional_only = false;
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        if positional_only {
            options.positionals.push(arg.clone());
            index += 1;
            continue;
        }

        match arg.to_str() {
            Some("-h" | "--help") => options.show_help = true,
            Some("-a" | "--avatar") => options.show_avatar = true,
            Some("--") => positional_only = true,
            Some("-w" | "--words") => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "missing value for --words".to_string())?;
                options.words = parse_word_count(value)?;
                index += 1;
            }
            Some(value) if value.starts_with("--words=") => {
                options.words = parse_word_count(OsStr::new(&value[8..]))?;
            }
            Some("--ordinal") => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "missing value for --ordinal".to_string())?;
                options.ordinal = Some(parse_ordinal(value)?);
                index += 1;
            }
            Some(value) if value.starts_with("--ordinal=") => {
                options.ordinal = Some(parse_ordinal(OsStr::new(&value[10..]))?);
            }
            Some(option) if option.starts_with('-') && option != "-" => {
                return Err(format!("unknown option: {option}"));
            }
            _ => options.positionals.push(arg.clone()),
        }
        index += 1;
    }

    Ok(options)
}

fn parse_word_count(value: &OsStr) -> Result<WordCount, String> {
    match value.to_str() {
        Some("2") => Ok(WordCount::Two),
        Some("3") => Ok(WordCount::Three),
        _ => Err(format!(
            "invalid word count: {} (expected 2 or 3)",
            value.to_string_lossy()
        )),
    }
}

fn parse_ordinal(value: &OsStr) -> Result<u64, String> {
    value
        .to_str()
        .ok_or_else(|| "ordinal must be a non-negative integer".to_string())?
        .parse()
        .map_err(|_| format!("invalid ordinal: {}", value.to_string_lossy()))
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
    let options = match parse_options(std::env::args_os().skip(1)) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("error: {message}\n\n{USAGE}");
            std::process::exit(2);
        }
    };

    if options.show_help {
        print!("{USAGE}");
        return;
    }
    if options.positionals.len() > 1 {
        eprintln!("error: expected at most one argument\n\n{USAGE}");
        std::process::exit(2);
    }

    let avatar_destination = avatar_output(io::stdout().is_terminal(), options.show_avatar);

    match options.words {
        WordCount::Two => {
            let Some(ordinal) = options.ordinal else {
                eprintln!("error: --words 2 requires --ordinal <N>\n\n{USAGE}");
                std::process::exit(2);
            };
            if !options.positionals.is_empty() {
                eprintln!("error: --words 2 takes --ordinal, not TEXT\n\n{USAGE}");
                std::process::exit(2);
            }
            let started = Instant::now();
            let name = match PairName::from_ordinal(ordinal) {
                Ok(name) => name,
                Err(error) => {
                    eprintln!("error: {error}");
                    std::process::exit(1);
                }
            };
            eprintln!(
                "Name generation took {:.3}s",
                started.elapsed().as_secs_f64()
            );
            emit_name(&name.to_string(), avatar_destination, || {
                Ok(render_pair_terminal_card(&name))
            });
        }
        WordCount::Three => {
            if options.ordinal.is_some() {
                eprintln!("error: --ordinal is only valid with --words 2\n\n{USAGE}");
                std::process::exit(2);
            }
            let input = read_input(options.positionals);
            let progress_enabled = io::stderr().is_terminal();
            if progress_enabled {
                eprintln!("Searching for a three-word name (expected ~16,777,216 HashWX calls)...");
            }

            let started = Instant::now();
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
            let elapsed = started.elapsed();

            match result {
                Ok(name) => {
                    eprintln!("Name generation took {:.3}s", elapsed.as_secs_f64());
                    emit_name(&name, avatar_destination, || render_terminal_card(&name));
                }
                Err(error) => {
                    eprintln!("error: {error}");
                    std::process::exit(1);
                }
            }
        }
    }
}

fn read_input(positionals: Vec<OsString>) -> Vec<u8> {
    match positionals.into_iter().next() {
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
    }
}

fn emit_name<F>(name: &str, destination: AvatarOutput, render_card: F)
where
    F: FnOnce() -> Result<String, AvatarError>,
{
    match destination {
        AvatarOutput::StdoutCard => match render_card() {
            Ok(card) => println!("\n{card}\n"),
            Err(error) => {
                println!("{name}");
                eprintln!("warning: could not render avatar: {error}");
            }
        },
        AvatarOutput::StderrCard => {
            println!("{name}");
            let _ = io::stdout().flush();
            match render_card() {
                Ok(card) => eprintln!("\n{card}\n"),
                Err(error) => eprintln!("warning: could not render avatar: {error}"),
            }
        }
        AvatarOutput::None => println!("{name}"),
    }
}

fn render_pair_terminal_card(name: &PairName) -> String {
    let rendered = name.to_string();
    let words: Vec<&str> = rendered.split('-').collect();
    let labels = [format!("{}-", words[0]), words[1].to_string()];
    render_labels_beside_avatar(&name.render_avatar_terminal(), &labels)
}

fn render_terminal_card(name: &str) -> Result<String, AvatarError> {
    let avatar = mns::render_avatar_terminal(name)?;
    let words: Vec<&str> = name.split('-').collect();
    if words.len() != 3 {
        return Err(AvatarError::InvalidName);
    }
    let labels = [
        format!("{}-", words[0]),
        format!("{}-", words[1]),
        words[2].to_string(),
    ];
    Ok(render_labels_beside_avatar(&avatar, &labels))
}

fn render_labels_beside_avatar(avatar: &str, labels: &[String]) -> String {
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
    lines.join("\n")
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
    fn default_word_count_is_three() {
        assert_eq!(WordCount::default(), WordCount::Three);
        let options = parse_options(Vec::new()).unwrap();
        assert_eq!(options.words, WordCount::Three);
    }

    #[test]
    fn parses_two_word_ordinal_options() {
        let options = parse_options([
            OsString::from("--words"),
            OsString::from("2"),
            OsString::from("--ordinal"),
            OsString::from("42"),
        ])
        .unwrap();
        assert_eq!(options.words, WordCount::Two);
        assert_eq!(options.ordinal, Some(42));
        assert!(options.positionals.is_empty());

        let options =
            parse_options([OsString::from("--words=2"), OsString::from("--ordinal=42")]).unwrap();
        assert_eq!(options.words, WordCount::Two);
        assert_eq!(options.ordinal, Some(42));
    }

    #[test]
    fn rejects_invalid_option_values() {
        assert!(parse_options([OsString::from("--words"), OsString::from("4")]).is_err());
        assert!(parse_options([OsString::from("--ordinal"), OsString::from("x")]).is_err());
        assert!(parse_options([OsString::from("--words")]).is_err());
    }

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
    fn terminal_card_for_pair_places_name_beside_avatar() {
        let name = PairName::from_ordinal(0).unwrap();
        let card = render_pair_terminal_card(&name);
        let lines: Vec<&str> = card.lines().collect();
        assert_eq!(lines.len(), 6);
        assert!(lines[2].ends_with("  mafojefo-"), "{:?}", lines[2]);
        assert!(lines[3].ends_with("  logivada"), "{:?}", lines[3]);
        assert_eq!(lines[2].chars().count(), 11 + 2 + 9);
    }

    #[test]
    fn terminal_card_rejects_an_invalid_name() {
        assert_eq!(
            render_terminal_card("not-a-mns-name"),
            Err(AvatarError::InvalidName)
        );
    }
}
