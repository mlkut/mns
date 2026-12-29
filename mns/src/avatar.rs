//! 72-bit avatars for the default three-word MNS names.
//!
//! The layout is the 72-bit primary sibling of the optional two-word
//! extension's 48-bit pair avatar:
//!   1. 72 avatar bits fill 12 source rows with widths 4,5,6,7,7,7,7,7,7,6,5,4.
//!   2. The 7 source columns (left half plus centre) mirror to 13 columns.
//!   3. The silhouette is a 13×12 rounded disc.
//!
//! The 72-bit avatar input is derived from the name value through an
//! invertible linear transform documented in `design/avatars.md`. This
//! keeps the name codec unchanged while making one-character name edits
//! change many avatar cells.
//!
//! Avatar bits are read most-significant first, row-major from the top-left
//! source cell. A centre-column bit lights 1 cell; every other bit lights 2
//! (itself and its mirror). See `design/avatars.md` for the full layout.
use std::fmt;

use crate::luts::{PREFIX_EXTRA_VOWEL, PREFIXES, SUFFIX_EXTRA_VOWEL, SUFFIXES};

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

/// Columns of the public invertible 72×72 GF(2) avatar mixing matrix.
///
/// `AVATAR_MIX_COLUMNS[i]` is the 72-bit image of input bit `i` (bit 0 is the
/// least-significant bit). The avatar input is the XOR of the columns selected
/// by the set bits of the name value. The matrix was chosen so every feasible
/// one-character name edit changes at least 24 bits (43 cells). The exhaustive
/// measurements and design rationale are in `design/avatars.md`.
const AVATAR_MIX_COLUMNS: [u128; 72] = [
    0xa38c_859e_034f_88e9_e6,
    0x6cd0_51f7_0c99_d39b_6d,
    0x8f14_abc8_3363_23b9_4d,
    0x82fa_56f4_6b94_0669_34,
    0x3c08_89a7_5422_4203_52,
    0xf100_72e6_ad03_9c18_0a,
    0xa40b_b302_36f4_8421_e7,
    0x99e3_3e5e_1246_cb24_ef,
    0xec0c_4f2f_2719_a4b3_6b,
    0x7764_4859_60e9_cc76_f7,
    0x696c_5127_50d4_7c6a_61,
    0xf05d_0567_9d16_0c66_39,
    0x007d_9dd0_17a8_5df5_df,
    0x1384_ed5a_4257_ffd5_5a,
    0x8d5c_a279_3694_c0d3_d9,
    0x4614_3885_9d0b_f5b1_6e,
    0x4d5b_141f_a3e7_2866_4f,
    0xdc10_d9ba_3697_58b2_23,
    0x455e_9378_4a04_a103_74,
    0x1950_4a29_8e4e_3099_d7,
    0x86e0_68f1_bb11_d650_91,
    0xa263_116f_0eaf_c6e0_73,
    0x0e13_1abd_70a1_e01a_5d,
    0xc639_f89b_c5fe_17d0_f8,
    0xe238_25dd_5393_bb29_3c,
    0x5699_6ef7_9f34_9c6e_04,
    0x8292_b410_78c5_33c3_58,
    0xdd67_3b9a_9ccd_d961_78,
    0x1b16_1f8f_1ca8_56fb_65,
    0x9e23_5d7a_caa1_1a84_4c,
    0xa8f3_be81_2a75_dbf1_3f,
    0xe1ca_ea6f_590e_f232_8b,
    0x3deb_359e_752c_b4e2_db,
    0x0547_cf96_853b_dd68_b5,
    0xa51c_83fd_d902_a52a_01,
    0xc220_718b_4da2_e277_8d,
    0x96ff_9ad4_d6a1_84b8_05,
    0x99e5_86ad_17ca_1913_fe,
    0xd264_baa2_92d8_c3a8_81,
    0x7c82_9f72_04f0_0238_c0,
    0x5029_7099_b693_7d43_69,
    0x559e_0dc2_ad73_509b_00,
    0x1ea7_80cb_3fa2_368b_cf,
    0xbbab_d870_6192_7c71_0c,
    0xd087_4394_d322_b4a3_0b,
    0x8203_7336_4f43_9448_b8,
    0x4c55_a3e5_56a0_591b_7d,
    0xd416_a30c_7504_8a5d_4d,
    0x8b09_76f6_47d8_a712_05,
    0xe2c0_1c7a_41be_93c1_c7,
    0xfcdd_343e_9503_25c3_59,
    0xa28d_9825_9c25_1c69_aa,
    0xa1f5_0ad6_44cf_8f92_1b,
    0x162d_087e_6327_b3f9_3e,
    0xc453_3072_dbe1_5cb3_fd,
    0x2065_afef_56fc_068a_7e,
    0xde76_f3f5_0406_cb98_11,
    0x06c8_0f30_5093_1906_96,
    0xdf28_4f26_cf98_c314_e9,
    0x6625_44ee_fb9b_dc6e_a9,
    0x97b3_f4df_1f3c_8e06_bf,
    0x1a51_df03_091e_3072_67,
    0x17c9_3bdb_437e_efa9_a0,
    0x33bd_b134_a4fc_c9a7_f1,
    0xaabd_7592_52a4_7c55_19,
    0x6861_1200_6afb_ab9a_be,
    0xdc55_f224_99ca_a9e0_52,
    0x6cc8_5d85_618f_adba_f0,
    0x0ed8_d3a7_77c0_821f_33,
    0x17aa_12dd_d3f2_b6b9_54,
    0x22ce_6504_d9d8_1bd7_7e,
    0x3111_00eb_7359_4171_b3,
];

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

/// Returns the 72-bit value drawn by the avatar for `name`.
///
/// This is the name value mixed by the invertible `AVATAR_MIX_COLUMNS` matrix,
/// not the raw value returned by [`name_value`].
pub fn avatar_value(name: &str) -> Result<u128, AvatarError> {
    Ok(mix_value(name_value(name)?))
}

fn mix_value(value: u128) -> u128 {
    let mut remaining = value & MASK_72;
    let mut mixed = 0u128;
    while remaining != 0 {
        let bit = remaining.trailing_zeros() as usize;
        mixed ^= AVATAR_MIX_COLUMNS[bit];
        remaining &= remaining - 1;
    }
    mixed
}

/// Renders the name as a 13×12 mirrored pixel-grid SVG using `currentColor`,
/// like the optional pair-name extension's two-word avatar renderer.
pub fn render_avatar_svg(name: &str) -> Result<String, AvatarError> {
    render_avatar_svg_with_color(name, "currentColor")
}

/// Same as [`render_avatar_svg`] but with a custom fill color.
///
/// `fill` is inserted into the SVG's CSS and must be a valid, trusted CSS color.
pub fn render_avatar_svg_with_color(name: &str, fill: &str) -> Result<String, AvatarError> {
    let value = avatar_value(name)?;
    Ok(render_value_svg(value, fill))
}

/// Renders the name as a compact Unicode half-block avatar for a terminal.
pub fn render_avatar_terminal(name: &str) -> Result<String, AvatarError> {
    let value = avatar_value(name)?;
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
    fn decodes_known_three_word_names() {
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
            assert_eq!(avatar_value(bad), Err(AvatarError::InvalidName), "{bad:?}");
            assert_eq!(
                render_avatar_terminal(bad),
                Err(AvatarError::InvalidName),
                "{bad:?}"
            );
        }
    }

    fn changed_cells(left: u128, right: u128) -> usize {
        let left = lit_cells(left);
        let right = lit_cells(right);
        (0..ROWS)
            .flat_map(|r| (0..COLS).map(move |c| (r, c)))
            .filter(|&(r, c)| left[r][c] != right[r][c])
            .count()
    }

    #[test]
    fn avatar_mix_has_frozen_test_vectors() {
        assert_eq!(avatar_value(BASE_NAME), Ok(0x754d_6ef5_b411_2e9e_39));
        assert_eq!(
            avatar_value("negunihu-powanajo-himojady"),
            Ok(0x4945_e752_e033_6c9d_6b)
        );
        assert_eq!(
            avatar_value("bowulusy-buhopafy-pufisuzy"),
            Ok(0x7b1e_59ce_1f24_acc0_91)
        );
        assert_eq!(
            avatar_value("bowulusa-buhopafy-pufisuzy"),
            Ok(0xf017_2f38_58fc_0bd2_94)
        );
    }

    #[test]
    fn avatar_mix_matrix_has_full_rank() {
        let mut rows = AVATAR_MIX_COLUMNS;
        let mut rank = 0usize;
        for bit in 0..72 {
            let Some(pivot) = (rank..72).find(|&row| (rows[row] >> bit) & 1 == 1) else {
                continue;
            };
            rows.swap(rank, pivot);
            for row in 0..72 {
                if row != rank && (rows[row] >> bit) & 1 == 1 {
                    rows[row] ^= rows[rank];
                }
            }
            rank += 1;
        }
        assert_eq!(rank, 72);
    }

    #[test]
    fn known_avatars_have_expected_pixels() {
        let base = avatar_value(BASE_NAME).unwrap();
        let near = avatar_value(NEAR_NAME).unwrap();
        assert_eq!(lit_count(base), 71);
        assert_eq!(lit_count(near), 67);
        assert_eq!(changed_cells(base, near), 64);
    }

    #[test]
    fn one_character_typos_change_many_avatar_cells() {
        let base = avatar_value(BASE_NAME).unwrap();
        let typo = avatar_value("negunihu-powanajo-himojady").unwrap();
        assert_eq!(changed_cells(base, typo), 44);

        let base = avatar_value("bowulusy-buhopafy-pufisuzy").unwrap();
        let typo = avatar_value("bowulusa-buhopafy-pufisuzy").unwrap();
        assert_eq!(changed_cells(base, typo), 65);
    }

    fn piece_edit_deltas(pieces: &[&str; 1024]) -> std::collections::BTreeSet<u32> {
        use std::collections::{BTreeSet, HashMap};

        let index: HashMap<&str, u32> = pieces
            .iter()
            .enumerate()
            .map(|(i, piece)| (*piece, i as u32))
            .collect();
        let mut deltas = BTreeSet::new();
        for (original_index, piece) in pieces.iter().enumerate() {
            let original = piece.as_bytes();
            for position in 0..3 {
                let alphabet: &[u8] = if position == 1 {
                    b"aeiou"
                } else {
                    b"bdfghjklmnprstvwz"
                };
                for &letter in alphabet {
                    if letter == original[position] {
                        continue;
                    }
                    let mut mutated = original.to_vec();
                    mutated[position] = letter;
                    let mutated = std::str::from_utf8(&mutated).unwrap();
                    if let Some(&other_index) = index.get(mutated) {
                        deltas.insert(original_index as u32 ^ other_index);
                    }
                }
            }
        }
        deltas
    }

    #[test]
    fn every_feasible_one_character_edit_meets_the_documented_bounds() {
        use std::collections::BTreeSet;

        let prefix_deltas = piece_edit_deltas(&PREFIXES);
        let suffix_deltas = piece_edit_deltas(&SUFFIXES);
        let mut deltas = BTreeSet::new();
        for shift in [48u32, 24, 0] {
            for &delta in &prefix_deltas {
                deltas.insert(u128::from(delta) << (shift + 14));
            }
            for &delta in &suffix_deltas {
                deltas.insert(u128::from(delta) << (shift + 2));
            }
            for delta in [1u128, 2, 3] {
                deltas.insert(delta << (shift + 12));
                deltas.insert(delta << shift);
            }
        }
        assert_eq!(deltas.len(), 5_862);

        let mut min_bits = u32::MAX;
        let mut max_bits = 0;
        let mut min_cells = usize::MAX;
        let mut max_cells = 0;
        for delta in deltas {
            let mixed = mix_value(delta);
            let bits = mixed.count_ones();
            let cells = lit_cells(mixed).iter().flatten().filter(|&&on| on).count();
            min_bits = min_bits.min(bits);
            max_bits = max_bits.max(bits);
            min_cells = min_cells.min(cells);
            max_cells = max_cells.max(cells);
        }
        assert_eq!((min_bits, max_bits), (24, 52));
        assert_eq!((min_cells, max_cells), (43, 97));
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
        assert_eq!(svg.matches("<rect").count(), 71);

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
