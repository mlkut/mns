//! 48-bit pair avatars, rendered from [`PairName`]'s internal value.
//!
//! Pair avatars are the two-word extension's smaller sibling of the default
//! three-word avatar in [`crate::avatar`]:
//!   1. 48 bits fill 11 source rows of widths 2,4,5,5,5,6,5,5,5,4,2.
//!   2. The 6 source columns mirror to 11 columns (6·2−1).
//!   3. An 11-row symmetric circle silhouette consumes the 48 bits row-major:
//!      rounded tips top and bottom, fullest in the middle.
use crate::pair::PairName;

const ROWS: usize = 11;
const COLS: usize = 11;
const MARGIN: f32 = 16.0;
const CELL: f32 = 26.0;
const BOARD: f32 = MARGIN * 2.0 + COLS as f32 * CELL; // 318
const MASK_48: u64 = (1u64 << 48) - 1;

// Circle silhouette: which source columns appear in each of the 11 rows.
// A centered disk of radius 5 over the 11×11 grid, rounded tips on top and
// bottom and the fullest rows in the middle (sum == 48 bits).
const ROW_COLS: [&[usize]; ROWS] = [
    &[4, 5],
    &[2, 3, 4, 5],
    &[1, 2, 3, 4, 5],
    &[1, 2, 3, 4, 5],
    &[1, 2, 3, 4, 5],
    &[0, 1, 2, 3, 4, 5],
    &[1, 2, 3, 4, 5],
    &[1, 2, 3, 4, 5],
    &[1, 2, 3, 4, 5],
    &[2, 3, 4, 5],
    &[4, 5],
];

fn lit_cells(value: u64) -> [[bool; COLS]; ROWS] {
    let value = value & MASK_48;
    let mut lit = [[false; COLS]; ROWS];
    let mut bit: usize = 0;
    for (r, cols) in ROW_COLS.iter().enumerate() {
        for &c in *cols {
            if (value >> bit) & 1 == 1 {
                lit[r][c] = true;
                lit[r][COLS - 1 - c] = true;
            }
            bit += 1;
        }
    }
    lit
}

fn render_value_svg(value: u64, fill: &str) -> String {
    let lit = lit_cells(value);
    let mut rects = String::new();
    for (r, row) in lit.iter().enumerate() {
        for (c, &on) in row.iter().enumerate() {
            if on {
                let x = MARGIN + c as f32 * CELL + 0.5;
                let y = MARGIN + r as f32 * CELL + 0.5;
                rects.push_str(&format!(
                    r#"<rect class="mns-avatar-pixel" x="{x}" y="{y}" width="25" height="25"/>"#,
                ));
            }
        }
    }

    format!(
        r#"<svg class="mns-avatar" width="100%" height="100%" viewBox="0 0 {BOARD} {BOARD}" xmlns="http://www.w3.org/2000/svg"><style>.mns-avatar-pixel{{fill:{fill}}}</style>{rects}</svg>"#,
        fill = fill,
    )
}

fn render_value_terminal(value: u64) -> String {
    let lit = lit_cells(value);
    let mut lines = Vec::with_capacity(ROWS.div_ceil(2));
    for r in (0..ROWS).step_by(2) {
        let top = lit[r];
        let bottom = if r + 1 < ROWS {
            lit[r + 1]
        } else {
            [false; COLS]
        };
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

impl PairName {
    /// Renders the value as an 11×11 mirrored pixel grid SVG using `currentColor`.
    pub fn render_avatar_svg(&self) -> String {
        self.render_avatar_svg_with_color("currentColor")
    }

    /// Same as [`PairName::render_avatar_svg`] but with a custom fill color.
    ///
    /// `fill` is inserted into the SVG's CSS and must be a valid, trusted CSS color.
    pub fn render_avatar_svg_with_color(&self, fill: &str) -> String {
        render_value_svg(self.as_u64(), fill)
    }

    /// Renders the pair name as a compact Unicode half-block avatar for a terminal.
    pub fn render_avatar_terminal(&self) -> String {
        render_value_terminal(self.as_u64())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_has_the_pair_shape_and_style() {
        let name = PairName::from_ordinal(0).unwrap();
        let svg = name.render_avatar_svg();
        assert!(svg.starts_with(r#"<svg class="mns-avatar""#));
        assert!(svg.contains(r#"viewBox="0 0 318 318""#));
        assert!(svg.contains(".mns-avatar-pixel{fill:currentColor}"));

        let colored = name.render_avatar_svg_with_color("#4b6cff");
        assert!(colored.contains(".mns-avatar-pixel{fill:#4b6cff}"));
    }

    #[test]
    fn terminal_avatar_is_six_lines_of_half_blocks() {
        let avatar = PairName::from_ordinal(0).unwrap().render_avatar_terminal();
        let lines: Vec<&str> = avatar.lines().collect();
        assert_eq!(lines.len(), 6);
        assert!(lines.iter().all(|line| line.chars().count() <= COLS));
        assert!(avatar.chars().any(|c| matches!(c, '█' | '▀' | '▄')));
    }

    #[test]
    fn all_ones_lights_the_full_silhouette() {
        let lit = lit_cells(MASK_48);
        let count = lit.iter().flatten().filter(|&&on| on).count();
        assert_eq!(count, 85);
    }
}
