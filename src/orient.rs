//! A page photographed on its side: staff lines that run top to bottom.
//!
//! A port of Partsong's `orient.js` (AGPL-3.0). A phone held flat over a page
//! cannot tell which way is up and often saves the photo sideways. Each small
//! patch of the picture votes by itself, for lines across or lines down, by
//! what is darker than its own paper; only patches about as bright as the
//! page vote, since a wide photo can hold more table than page.
//!
//! Partsong turns only a picture wider than it is tall. Here the picture's
//! shape is not asked: a page printed wider than tall (an oblong choir
//! edition, a nearly square scan) is tall when it lies on its side, and was
//! left there, unread. The lines' own vote was never wrong on the upright
//! pages it was measured on (0 of 311, tall and wide), so it decides alone.

/// The size the picture is judged at, its long side.
const SAMPLE: usize = 1400;
const PATCH: usize = 64;
/// Lines may rise or fall this much across a patch (about 11 degrees).
const TILT: i32 = 12;
/// Darker than the paper by less than this is paper.
const FAINT: f32 = 0.07;
/// A patch whose profile changes less than this has no lines to vote with.
const LINES: f32 = 0.03;
/// A patch darker than this much of the brightest ones is not the page.
const PAGE: f32 = 0.8;
/// Patches with lines down, at the least, to call a page sideways.
const ENOUGH: usize = 8;

/// The picture's brightness at the judging size, each pixel the mean of the
/// ones it covers.
fn luminance(rgba: &[u8], w0: usize, h0: usize) -> (Vec<f32>, usize, usize) {
    let scale = (SAMPLE as f64 / w0.max(h0) as f64).min(1.0);
    let w = ((w0 as f64 * scale).round() as usize).max(1);
    let h = ((h0 as f64 * scale).round() as usize).max(1);
    let mut lum = vec![0.0f32; w * h];
    for y in 0..h {
        let (y0, y1) = (y * h0 / h, ((y + 1) * h0 / h).max(y * h0 / h + 1).min(h0));
        for x in 0..w {
            let (x0, x1) = (x * w0 / w, ((x + 1) * w0 / w).max(x * w0 / w + 1).min(w0));
            let mut sum = 0.0f32;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = &rgba[(sy * w0 + sx) * 4..];
                    sum += 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
                }
            }
            lum[y * w + x] = sum / ((y1 - y0) * (x1 - x0)) as f32;
        }
    }
    (lum, w, h)
}

/// True for a picture (RGBA) whose staff lines run top to bottom.
pub fn sideways(rgba: &[u8], w: usize, h: usize) -> bool {
    rgba.len() >= w * h * 4 && lines_run_down(rgba, w, h)
}

/// True when the staff lines run top to bottom, whatever the picture's shape.
pub fn lines_run_down(rgba: &[u8], w0: usize, h0: usize) -> bool {
    let (lum, w, h) = luminance(rgba, w0, h0);
    let size = PATCH + 2 * TILT as usize + 2;
    // (the energy of a profile's sharp changes: high for a comb of thin lines)
    let comb = |p: &[f32]| p.windows(2).map(|d| (d[1] - d[0]).powi(2)).sum::<f32>();
    let mut papers = Vec::new();
    // (how bright its paper is, and true for lines down)
    let mut votes: Vec<(f32, bool)> = Vec::new();
    let (mut rows, mut cols) = (vec![0.0f32; size], vec![0.0f32; size]);
    for top in (0..h.saturating_sub(PATCH - 1)).step_by(PATCH) {
        for left in (0..w.saturating_sub(PATCH - 1)).step_by(PATCH) {
            let mut sample: Vec<f32> = (top..top + PATCH)
                .step_by(4)
                .flat_map(|y| (left..left + PATCH).step_by(4).map(move |x| (x, y)))
                .map(|(x, y)| lum[y * w + x])
                .collect();
            sample.sort_by(f32::total_cmp);
            let paper = sample[sample.len() * 8 / 10];
            papers.push(paper);
            if paper < 40.0 {
                continue; // (nearly black: no paper)
            }
            let mut ink: Vec<(f32, f32, f32)> = Vec::new();
            for y in 0..PATCH {
                for x in 0..PATCH {
                    let dark = 1.0 - lum[(top + y) * w + left + x] / paper;
                    if dark > FAINT {
                        ink.push((x as f32, y as f32, dark / PATCH as f32));
                    }
                }
            }
            // (the sharpest either way, at any slight tilt)
            let (mut r, mut c) = (0.0f32, 0.0f32);
            for tilt in (-TILT..=TILT).step_by(2) {
                rows.fill(0.0);
                cols.fill(0.0);
                let lean = tilt as f32 / PATCH as f32;
                for &(x, y, dark) in &ink {
                    rows[((y + x * lean).round() as i32 + TILT + 1) as usize] += dark;
                    cols[((x + y * lean).round() as i32 + TILT + 1) as usize] += dark;
                }
                r = r.max(comb(&rows));
                c = c.max(comb(&cols));
            }
            if r > LINES && r > 1.5 * c {
                votes.push((paper, false));
            }
            if c > LINES && c > 1.5 * r {
                votes.push((paper, true));
            }
        }
    }
    if papers.is_empty() {
        return false;
    }
    papers.sort_by(f32::total_cmp);
    let bright = papers[papers.len() * 95 / 100];
    let on_page: Vec<bool> = (votes.iter().filter(|(paper, _)| *paper >= PAGE * bright))
        .map(|(_, down)| *down)
        .collect();
    let down = on_page.iter().filter(|d| **d).count();
    // (clearly: turning a page that was right is worse than leaving one that was not)
    down >= ENOUGH && down > 2 * (on_page.len() - down)
}

/// The picture turned a quarter clockwise, which is what a rear camera's
/// portrait shot gets: its pixels and its new width and height.
pub fn turned(rgba: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let to = (x * h + (h - 1 - y)) * 4;
            out[to..to + 4].copy_from_slice(&rgba[(y * w + x) * 4..(y * w + x) * 4 + 4]);
        }
    }
    (out, h, w)
}

/// The picture turned half round.
pub fn half_turned(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks_exact(4).rev().flatten().copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A white page with systems of five thin lines, across or down.
    fn page(w: usize, h: usize, down: bool) -> Vec<u8> {
        let mut px = vec![255u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let (along, across) = if down { (y, x) } else { (x, y) };
                let line = across % 160 < 80 && across % 16 < 2 && along > 40;
                if line {
                    px[(y * w + x) * 4..(y * w + x) * 4 + 3].fill(20);
                }
            }
        }
        px
    }

    #[test]
    fn a_picture_with_its_staves_running_down_is_on_its_side() {
        assert!(sideways(&page(1400, 1000, true), 1400, 1000));
        // (staves across: as it should be)
        assert!(!sideways(&page(1400, 1000, false), 1400, 1000));
        // (a tall picture too: a page printed wider than tall, on its side)
        assert!(sideways(&page(1000, 1400, true), 1000, 1400));
        assert!(!sideways(&page(1000, 1400, false), 1000, 1400));
        // (a blank page has nothing to vote with)
        assert!(!sideways(&vec![255u8; 1400 * 1000 * 4], 1400, 1000));
    }

    #[test]
    fn a_quarter_turn_clockwise_puts_the_left_edge_on_top() {
        // 2 wide, 1 tall: [a b] turns into a over b
        let (a, b) = ([1, 2, 3, 255], [4, 5, 6, 255]);
        let (out, w, h) = turned(&[a, b].concat(), 2, 1);
        assert_eq!((w, h), (1, 2));
        assert_eq!(out, [a, b].concat());
        // 1 wide, 2 tall: a over b turns into [b a]
        let (out, w, h) = turned(&[a, b].concat(), 1, 2);
        assert_eq!((w, h), (2, 1));
        assert_eq!(out, [b, a].concat());
        assert_eq!(half_turned(&[a, b].concat()), [b, a].concat());
    }
}
