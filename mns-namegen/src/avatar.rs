//! 72-bit trio avatars, rendered from a three-word MNS name.
//!
//! The layout is the 72-bit sibling of [`mns::Name`]'s 48-bit pair avatar:
//!   1. 72 bits fill 12 source rows with widths 4,5,6,7,7,7,7,7,7,6,5,4.
//!   2. The 7 source columns (left half plus centre) mirror to 13 columns.
//!   3. The silhouette is a 13×12 rounded disc.
//!
//! Bits are read most-significant first, row-major from the top-left source
//! cell. A centre-column bit lights 1 cell; every other bit lights 2 (itself
//! and its mirror). See `design/trio-avatars.md` for the full rationale.
use std::fmt;

use mns::{PREFIX_EXTRA_VOWEL, PREFIXES, SUFFIX_EXTRA_VOWEL, SUFFIXES};

const ROWS: usize = 12;
const COLS: usize = 13;
const CENTER_COL: usize = 6;
const MARGIN: f32 = 16.0;
const CELL: f32 = 26.0;
const BOARD_W: f32 = MARGIN * 2.0 + COLS as f32 * CELL; // 370
const BOARD_H: f32 = MARGIN * 2.0 + ROWS as f32 * CELL; // 344

/// Source cells per row, left edge through the centre column. Sums to 72.
const ROW_WIDTHS: [usize; ROWS] = [4, 5, 6, 7, 7, 7, 7, 7, 7, 6, 5, 4];

const MASK_72: u128 = (1u128 << 72) - 1;

/// Error returned when a string is not a valid three-word MNS name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarError {
    /// The input is not three valid MNS words joined by dashes.
    InvalidName,
}

impl fmt::Display for AvatarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AvatarError::InvalidName => f.write_str("not a valid three-word MNS name"),
        }
    }
}

impl std::error::Error for AvatarError {}

/// Decode a three-word MNS name into its 72-bit internal value.
pub fn name_value(name: &str) -> Result<u128, AvatarError> {
    if !name.is_ascii() {
        return Err(AvatarError::InvalidName);
    }
    let mut words = name.split('-');
    let first = words.next().ok_or(AvatarError::InvalidName)?;
    let second = words.next().ok_or(AvatarError::InvalidName)?;
    let third = words.next().ok_or(AvatarError::InvalidName)?;
    if words.next().is_some() {
        return Err(AvatarError::InvalidName);
    }

    let first = u128::from(decode_word(first)?);
    let second = u128::from(decode_word(second)?);
    let third = u128::from(decode_word(third)?);
    Ok((first << 48) | (second << 24) | third)
}

/// Renders the name as a 13×12 mirrored pixel-grid SVG, like
/// [`mns::Name::render_avatar_svg`] does for a two-word name.
pub fn render_avatar_svg(name: &str) -> Result<String, AvatarError> {
    render_avatar_svg_with_color(name, "currentColor")
}

/// Same as [`render_avatar_svg`] but with a custom fill color.
///
/// `fill` is inserted into the SVG's CSS and must be a valid, trusted CSS color.
pub fn render_avatar_svg_with_color(name: &str, fill: &str) -> Result<String, AvatarError> {
    let value = name_value(name)?;
    Ok(render_value_svg(value, fill))
}

/// Renders the name as a compact Unicode half-block avatar for a terminal.
pub fn render_avatar_terminal(name: &str) -> Result<String, AvatarError> {
    let value = name_value(name)?;
    Ok(render_value_terminal(value))
}

fn decode_word(word: &str) -> Result<u32, AvatarError> {
    let bytes = word.as_bytes();
    if bytes.len() != 8 {
        return Err(AvatarError::InvalidName);
    }
    let prefix = std::str::from_utf8(&bytes[0..3]).map_err(|_| AvatarError::InvalidName)?;
    let suffix = std::str::from_utf8(&bytes[4..7]).map_err(|_| AvatarError::InvalidName)?;

    let mid = PREFIX_EXTRA_VOWEL
        .iter()
        .position(|&c| c == bytes[3])
        .ok_or(AvatarError::InvalidName)? as u32;
    let end = SUFFIX_EXTRA_VOWEL
        .iter()
        .position(|&c| c == bytes[7])
        .ok_or(AvatarError::InvalidName)? as u32;
    let prefix_idx = PREFIXES
        .iter()
        .position(|&p| p == prefix)
        .ok_or(AvatarError::InvalidName)? as u32;
    let suffix_idx = SUFFIXES
        .iter()
        .position(|&s| s == suffix)
        .ok_or(AvatarError::InvalidName)? as u32;

    Ok((prefix_idx << 14) | (mid << 12) | (suffix_idx << 2) | end)
}

fn lit_cells(value: u128) -> [[bool; COLS]; ROWS] {
    let value = value & MASK_72;
    let mut lit = [[false; COLS]; ROWS];
    let mut bits = (0..72).rev().map(|bit| (value >> bit) & 1 == 1);

    for (r, &width) in ROW_WIDTHS.iter().enumerate() {
        let start = CENTER_COL + 1 - width;
        for c in start..=CENTER_COL {
            let on = bits.next().expect("72 bits fill 72 source cells");
            if on {
                lit[r][c] = true;
                lit[r][COLS - 1 - c] = true;
            }
        }
    }
    lit
}

fn render_value_svg(value: u128, fill: &str) -> String {
    let lit = lit_cells(value);
    let mut rects = String::new();
    for (r, row) in lit.iter().enumerate() {
        for (c, &on) in row.iter().enumerate() {
            if !on {
                continue;
            }
            let x = MARGIN + c as f32 * CELL + 0.5;
            let y = MARGIN + r as f32 * CELL + 0.5;
            rects.push_str(&format!(
                r#"<rect class="mns-avatar-pixel" x="{x}" y="{y}" width="25" height="25"/>"#,
            ));
        }
    }

    format!(
        r#"<svg class="mns-avatar" width="100%" height="100%" viewBox="0 0 {BOARD_W} {BOARD_H}" xmlns="http://www.w3.org/2000/svg"><style>.mns-avatar-pixel{{fill:{fill}}}</style>{rects}</svg>"#,
    )
}

fn render_value_terminal(value: u128) -> String {
    let lit = lit_cells(value);
    let mut lines = Vec::with_capacity(ROWS / 2);
    for [top, bottom] in lit.as_chunks::<2>().0 {
        let mut line = String::with_capacity(COLS);
        for c in 0..COLS {
            line.push(match (top[c], bottom[c]) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        lines.push(line);
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE_NAME: &str = "negunihu-powanajo-himojajy";
    const NEAR_NAME: &str = "tokumufu-powunajo-jidojady";

    fn lit_count(value: u128) -> usize {
        lit_cells(value).iter().flatten().filter(|&&on| on).count()
    }

    #[test]
    fn decodes_known_trio_names() {
        assert_eq!(name_value(BASE_NAME), Ok(0x92b8e3a9d8aa4724f8));
        assert_eq!(name_value(NEAR_NAME), Ok(0xd2b863a9f8aa5724e8));
        assert_eq!(
            name_value("bowulusy-buhopafy-pufisuzy"),
            Ok(0x0cb7b40de950aa8b88)
        );
    }

    #[test]
    fn rejects_invalid_names() {
        for bad in [
            "",
            "negunihu-powanajo",
            "negunihu-powanajo-himojajy-extra",
            "negunihu-powanajo-himojajx",
            "negunihu--himojajy",
            "NEGUNIHU-powanajo-himojajy",
            "xaxunihu-powanajo-himojajy",
            "negenihu-powanajo-himojajy",
            "negunihu-powanajo-himoxaxy",
            "negunihu-powanajo-himojaje",
            "negunihu-powanajo-himojaj",
            "negunihu-powanajo-himojajjy",
            "né gunihu-powanajo-himojajy",
        ] {
            assert_eq!(name_value(bad), Err(AvatarError::InvalidName), "{bad:?}");
            assert_eq!(
                render_avatar_svg(bad),
                Err(AvatarError::InvalidName),
                "{bad:?}"
            );
            assert_eq!(
                render_avatar_svg_with_color(bad, "#000"),
                Err(AvatarError::InvalidName),
                "{bad:?}"
            );
            assert_eq!(
                render_avatar_terminal(bad),
                Err(AvatarError::InvalidName),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn known_avatars_have_expected_pixels() {
        let base = name_value(BASE_NAME).unwrap();
        let near = name_value(NEAR_NAME).unwrap();
        assert_eq!(lit_count(base), 63);
        assert_eq!(lit_count(near), 66);

        let base_lit = lit_cells(base);
        let near_lit = lit_cells(near);
        let changed = (0..ROWS)
            .flat_map(|r| (0..COLS).map(move |c| (r, c)))
            .filter(|&(r, c)| base_lit[r][c] != near_lit[r][c])
            .count();
        assert_eq!(changed, 9);
    }

    #[test]
    fn center_bits_light_one_cell_and_others_light_two() {
        // Bit 0 is the bottom-row centre cell: one lit pixel.
        assert_eq!(lit_count(1), 1);
        assert!(lit_cells(1)[11][6]);

        // Bit 71 is the top-row outer source cell: itself + mirror.
        assert_eq!(lit_count(1u128 << 71), 2);
        let top = lit_cells(1u128 << 71);
        assert!(top[0][3]);
        assert!(top[0][9]);
    }

    #[test]
    fn every_single_bit_avatar_is_left_right_symmetric() {
        for bit in 0..72 {
            let lit = lit_cells(1u128 << bit);
            for (r, row) in lit.iter().enumerate() {
                for (c, &on) in row.iter().enumerate() {
                    assert_eq!(
                        on,
                        row[COLS - 1 - c],
                        "asymmetry at bit {bit}, row {r}, col {c}"
                    );
                }
            }
        }
    }

    #[test]
    fn all_ones_value_lights_the_full_silhouette() {
        let all = MASK_72;
        assert_eq!(lit_count(all), 132);
        let svg = render_value_svg(all, "#000");
        assert_eq!(svg.matches("<rect").count(), 132);
    }

    #[test]
    fn svg_has_the_expected_shape_and_style() {
        let svg = render_avatar_svg(BASE_NAME).unwrap();
        assert!(svg.starts_with(r#"<svg class="mns-avatar""#));
        assert!(svg.contains(r#"viewBox="0 0 370 344""#));
        assert!(svg.contains(".mns-avatar-pixel{fill:currentColor}"));
        assert_eq!(svg.matches("<rect").count(), 63);

        let colored = render_avatar_svg_with_color(BASE_NAME, "#4b6cff").unwrap();
        assert!(colored.contains(".mns-avatar-pixel{fill:#4b6cff}"));

        let top_svg = render_value_svg(1u128 << 71, "#000");
        assert!(top_svg.contains(r#"<rect class="mns-avatar-pixel" x="94.5" y="16.5""#));
        assert!(top_svg.contains(r#"<rect class="mns-avatar-pixel" x="250.5" y="16.5""#));
    }

    #[test]
    fn terminal_avatar_is_six_lines_of_half_blocks() {
        let all = render_value_terminal(MASK_72);
        let lines: Vec<&str> = all.lines().collect();
        assert_eq!(lines.len(), 6);
        assert!(lines.iter().all(|line| line.chars().count() <= 13));
        assert_eq!(lines[2], "█".repeat(13));
        assert_eq!(lines[3], "█".repeat(13));
    }

    #[test]
    fn terminal_avatar_orientation_matches_the_grid() {
        let top_lines: Vec<String> = render_value_terminal(1u128 << 71)
            .lines()
            .map(str::to_string)
            .collect();
        assert_eq!(top_lines.len(), 6);
        assert_eq!(top_lines[0].chars().nth(3), Some('▀'));
        assert_eq!(top_lines[0].chars().nth(9), Some('▀'));

        let bottom_lines: Vec<String> = render_value_terminal(1)
            .lines()
            .map(str::to_string)
            .collect();
        assert_eq!(bottom_lines.len(), 6);
        assert_eq!(bottom_lines[5].chars().nth(6), Some('▄'));
    }

    #[test]
    fn terminal_avatar_for_example_has_six_lines() {
        let avatar = render_avatar_terminal(BASE_NAME).unwrap();
        assert_eq!(avatar.lines().count(), 6);
        assert!(avatar.lines().all(|line| line.chars().count() <= 13));
        assert!(avatar.chars().any(|c| matches!(c, '█' | '▀' | '▄')));
    }
}
