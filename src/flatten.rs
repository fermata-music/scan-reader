//! A photo of a page that is askew or curled, laid flat before it is read.
//!
//! Ported from Partsong's `flatten.js` (Betwixt Limited, AGPL-3.0) at
//! 8ef749e: the slope of the staff lines is measured in small patches all
//! over the photo; the page is turned by the usual one, and a smooth curve
//! through what is left says how far each point has to move up or down for
//! the lines to run level. No model. A page that is nearly flat already is
//! left as it was taken: making its picture again only softens it.
//!
//! Fermata's own, not in Partsong's: a photo taken from one side leaves the
//! page's uprights leaning once its lines run level (stems, barlines). How
//! far they lean is measured on the flattened page and its rows are slid
//! until they stand: the reader knows a piano's two staves by the barlines
//! that run straight down through both.
//!
//! The flattened picture is the page from then on: every place the reader
//! hands back is on it, so a host shows and reads words from that picture.

const SMALL: usize = 1600; // analysis size, long side: a staff line is 1-2 pixels
const N: usize = 72; // a patch
const STEP: usize = 48; // from one patch to the next
const MOST_SLOPE: f64 = 0.4; // lines rising or falling more than this aren't looked for
const INK: f32 = 0.05; // darker than its paper by this much is a line
const KNOTS: usize = 9; // points across the music, between which the slope changes evenly
const PAPER: f32 = 0.45; // paper at least this bright, against the page's: darker is the table
const ENOUGH: usize = 60; // patches with lines in, to know a page's shape by
/// What is worth putting right: degrees askew, and how much the slope
/// changes across the page.
pub const TURNED: f64 = 4.0;
pub const BENT: f64 = 0.15;
/// How far the uprights lean (across, for each pixel down) for a page
/// that is otherwise flat to be made again; and the least put right on a
/// page that is being made again anyway.
pub const LEANT: f64 = 0.04;
const LEAN: f64 = 0.01;
const MOST_LEAN: f64 = 0.3;
const BAND: usize = 96; // rows of the small page over which an upright is looked for
const MOST: f64 = 4200.0; // the longest side a page is read at
const COARSE: f64 = 0.02;
const CELL: usize = 8;

/// What was found of a page's shape.
#[derive(Clone, Copy, Debug)]
pub struct Said {
    /// Degrees the page is turned.
    pub turn: f64,
    /// How much the lines' slope changes across the page.
    pub bend: f64,
    /// Patches with staff lines in.
    pub patches: usize,
    /// How far the uprights lean once the lines run level: pixels across
    /// for each pixel down (to the right going down is more than 0).
    pub lean: f64,
}

/// A page laid flat: RGBA pixels.
pub struct Flat {
    pub rgba: Vec<u8>,
    pub w: usize,
    pub h: usize,
}

struct Small {
    a: Vec<f32>,
    w: usize,
    h: usize,
    scale: f64,
}

/// The photo's brightness, made small.
fn smaller(px: &[u8], w0: usize, h0: usize) -> Small {
    let scale = (SMALL as f64 / w0.max(h0) as f64).min(1.0);
    let w = ((w0 as f64 * scale).floor() as usize).max(1);
    let h = ((h0 as f64 * scale).floor() as usize).max(1);
    let mut a = vec![0f64; w * h];
    let mut n = vec![0u32; w * h];
    let col: Vec<usize> = (0..w0)
        .map(|x| ((x as f64 * scale).floor() as usize).min(w - 1))
        .collect();
    for y in 0..h0 {
        let row = ((y as f64 * scale).floor() as usize).min(h - 1) * w;
        for x in 0..w0 {
            let i = (y * w0 + x) * 4;
            let j = row + col[x];
            a[j] += 0.299 * px[i] as f64 + 0.587 * px[i + 1] as f64 + 0.114 * px[i + 2] as f64;
            n[j] += 1;
        }
    }
    let a = a
        .iter()
        .zip(&n)
        .map(|(v, &n)| (v / n.max(1) as f64) as f32)
        .collect();
    Small { a, w, h, scale }
}

struct Paper {
    p: Vec<f32>,
    bw: usize,
    bright: f32,
}

/// How bright the paper is, a value for each 8 x 8 block: the brightest
/// near it, smoothed.
fn paper_of(a: &[f32], w: usize, h: usize) -> Paper {
    let (bw, bh) = (w.div_ceil(8), h.div_ceil(8));
    let mut p = vec![0f32; bw * bh];
    for y in 0..h {
        for x in 0..w {
            let b = (y >> 3) * bw + (x >> 3);
            p[b] = p[b].max(a[y * w + x]);
        }
    }
    let near = |from: &[f32], most: bool| -> Vec<f32> {
        let mut out = vec![0f32; bw * bh];
        for y in 0..bh {
            for x in 0..bw {
                let (mut v, mut n) = (0f64, 0f64);
                for j in y.saturating_sub(1)..=(y + 1).min(bh - 1) {
                    for i in x.saturating_sub(1)..=(x + 1).min(bw - 1) {
                        let q = from[j * bw + i] as f64;
                        v = if most { v.max(q) } else { v + q };
                        n += 1.0;
                    }
                }
                out[y * bw + x] = (if most { v } else { v / n }) as f32;
            }
        }
        out
    };
    let p = near(&near(&p, true), false);
    let mut sorted = p.clone();
    sorted.sort_by(f32::total_cmp);
    let bright = sorted[((p.len() as f64 * 0.95).floor() as usize).min(p.len() - 1)];
    Paper { p, bw, bright }
}

/// Thin dark strokes only, each as a part of its paper's brightness: what a
/// stroke 7 pixels tall or more would fill in is taken off (noteheads, a
/// table).
fn strokes(a: &[f32], w: usize, h: usize, paper: &Paper) -> Vec<f32> {
    let mut sm = vec![0f32; w * h];
    for y in 0..h {
        let (up, at, down) = (y.saturating_sub(1) * w, y * w, (y + 1).min(h - 1) * w);
        for x in 0..w {
            let (l, r) = (x.saturating_sub(1), (x + 1).min(w - 1));
            let row = |o: usize| {
                0.166 * a[o + l] as f64 + 0.668 * a[o + x] as f64 + 0.166 * a[o + r] as f64
            };
            sm[at + x] = (0.166 * row(up) + 0.668 * row(at) + 0.166 * row(down)) as f32;
        }
    }
    let column = |from: &[f32], least: bool| -> Vec<f32> {
        let mut out = vec![0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut v = from[y * w + x];
                for j in y.saturating_sub(3)..=(y + 3).min(h - 1) {
                    let q = from[j * w + x];
                    if if least { q < v } else { q > v } {
                        v = q;
                    }
                }
                out[y * w + x] = v;
            }
        }
        out
    };
    let mut filled = column(&column(&sm, false), true);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let d = (filled[i] - sm[i]) / paper.p[(y >> 3) * paper.bw + (x >> 3)].max(1.0);
            filled[i] = if d < INK { 0.0 } else { d.min(0.4) };
        }
    }
    filled
}

#[derive(Clone, Copy)]
struct Patch {
    x: f64,
    y: f64,
    slope: f64,
    weight: f64,
}

/// The slope of the lines in each patch that has some, in small pixels.
fn slopes(small: &Small) -> Vec<Patch> {
    let (a, w, h) = (&small.a, small.w, small.h);
    let paper = paper_of(a, w, h);
    let d = strokes(a, w, h, &paper);
    let bins_n = (N as f64 * (1.0 + MOST_SLOPE)).ceil() as usize * 3 + 12;
    let mut bins = vec![0f32; bins_n];
    let mut once = vec![0f32; bins_n];
    let mut ink: Vec<(f64, f64, f32)> = Vec::with_capacity(N * N);
    // The rows' darkness, added up along this slope: a comb of sharp lines
    // when it is the lines' own.
    let mut sharp = |ink: &[(f64, f64, f32)], slope: f64| -> f64 {
        bins.fill(0.0);
        let from = (N as f64 / 2.0) * MOST_SLOPE + 1.0;
        for &(x, y, v) in ink {
            let at = (((y - slope * x + from) * 3.0) + 0.5).floor() as isize + 3;
            if at >= 0 && (at as usize) < bins_n {
                bins[at as usize] += v;
            }
        }
        // (smoothed, twice over five thirds of a pixel: else a slope of
        // none, which every row falls exactly on, looks sharpest)
        let mut s = 0f64;
        for i in 0..bins_n {
            s += bins[i] as f64 - if i >= 5 { bins[i - 5] as f64 } else { 0.0 };
            once[i] = s as f32;
        }
        s = 0.0;
        let k = 3.0 / 25.0 / N as f64;
        let (mut e, mut p1, mut p2, mut p3) = (0f64, 0f64, 0f64, 0f64);
        for i in 0..bins_n {
            s += once[i] as f64 - if i >= 5 { once[i - 5] as f64 } else { 0.0 };
            let v = s * k;
            e += (v - p3) * (v - p3);
            (p1, p2, p3) = (v, p1, p2);
        }
        e
    };
    let mut found = Vec::new();
    let tries = (MOST_SLOPE / COARSE).round() as isize;
    let mut top = 0;
    while top + N <= h {
        let mut left = 0;
        while left + N <= w {
            let (t, l) = (top, left);
            left += STEP;
            if paper.p[((t + N / 2) >> 3) * paper.bw + ((l + N / 2) >> 3)] < PAPER * paper.bright {
                continue; // the table
            }
            ink.clear();
            let mut sum = 0f64;
            for y in 0..N {
                for x in 0..N {
                    let v = d[(t + y) * w + l + x];
                    if v != 0.0 {
                        ink.push((x as f64 - N as f64 / 2.0, y as f64, v));
                        sum += v as f64;
                    }
                }
            }
            if sum < N as f64 / 2.0 {
                continue;
            }
            let e: Vec<f64> = (-tries..=tries)
                .map(|t| sharp(&ink, t as f64 * COARSE))
                .collect();
            let mut best = 0;
            for (i, v) in e.iter().enumerate() {
                if *v > e[best] {
                    best = i;
                }
            }
            if best == 0 || best == e.len() - 1 {
                continue;
            }
            // Closer, and between two tries by the curve through the best three.
            let c = (best as isize - tries) as f64 * COARSE;
            let f = [
                e[best - 1],
                sharp(&ink, c - COARSE / 2.0),
                e[best],
                sharp(&ink, c + COARSE / 2.0),
                e[best + 1],
            ];
            let mut m = 0;
            for i in 0..5 {
                if f[i] > f[m] {
                    m = i;
                }
            }
            let m = m.clamp(1, 3);
            let bend = f[m - 1] - 2.0 * f[m] + f[m + 1];
            let within = if bend < 0.0 {
                (0.5 * (f[m - 1] - f[m + 1]) / bend).clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let slope = c + (COARSE / 2.0) * (m as f64 - 2.0 + within);
            let mut sorted = e.clone();
            sorted.sort_by(f64::total_cmp);
            let usual = sorted[e.len() >> 1];
            if f[m] < 0.01 || f[m] < 2.5 * usual {
                continue; // no lines, or as much one way as another
            }
            found.push(Patch {
                x: (l + N / 2) as f64,
                y: (t + N / 2) as f64,
                slope,
                weight: f[m].min(0.1),
            });
        }
        top += STEP;
    }
    found
}

fn at(mut values: Vec<f64>, part: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    values[((values.len() as f64 * part).floor() as usize).min(values.len() - 1)]
}

fn solve(a: &mut [Vec<f64>], b: &mut [f64]) {
    let n = b.len();
    for i in 0..n {
        let mut p = i;
        for r in i + 1..n {
            if a[r][i].abs() > a[p][i].abs() {
                p = r;
            }
        }
        a.swap(i, p);
        b.swap(i, p);
        for r in i + 1..n {
            let f = a[r][i] / a[i][i];
            if f == 0.0 {
                continue;
            }
            for c in i..n {
                a[r][c] -= f * a[i][c];
            }
            b[r] -= f * b[i];
        }
    }
    for i in (0..n).rev() {
        for c in i + 1..n {
            b[i] -= a[i][c] * b[c];
        }
        b[i] /= a[i][i];
    }
}

/// The slope anywhere on the page, from the patches'.
struct Fit {
    c: Vec<f64>,
    lo: f64,
    hi: f64,
    top: f64,
    foot: f64,
    h: f64,
    bend: f64,
}

impl Fit {
    fn place(&self, x: f64, y: f64) -> (usize, f64, f64) {
        let t = ((x - self.lo) / (self.hi - self.lo)).clamp(0.0, 1.0) * (KNOTS - 1) as f64;
        let i = (t.floor() as usize).min(KNOTS - 2);
        (
            i,
            t - i as f64,
            (y.max(self.top).min(self.foot) / self.h) * 2.0 - 1.0,
        )
    }

    fn slope(&self, x: f64, y: f64) -> f64 {
        let (i, t, v) = self.place(x, y);
        let c = &self.c;
        (1.0 - t) * (c[i] + v * c[KNOTS + i]) + t * (c[i + 1] + v * c[KNOTS + i + 1])
    }
}

/// A value at each knot across the music and how much it changes from the
/// page's top to its foot. A patch far from the rest (words, a beam) counts
/// for less each time round.
fn fit(found: &[Patch], h: f64) -> Fit {
    let xs = || found.iter().map(|f| f.x).collect::<Vec<_>>();
    let ys = || found.iter().map(|f| f.y).collect::<Vec<_>>();
    let lo = at(xs(), 0.01);
    let mut fit = Fit {
        c: vec![0.0; 2 * KNOTS],
        lo,
        hi: at(xs(), 0.99).max(lo + 1.0),
        top: at(ys(), 0.01),
        foot: at(ys(), 0.99),
        h,
        bend: 0.0,
    };
    struct Row {
        at: [usize; 4],
        by: [f64; 4],
        slope: f64,
        weight: f64,
        w: f64,
        fit: f64,
    }
    let mut rows: Vec<Row> = found
        .iter()
        .map(|f| {
            let (i, t, v) = fit.place(f.x, f.y);
            Row {
                at: [i, i + 1, KNOTS + i, KNOTS + i + 1],
                by: [1.0 - t, t, (1.0 - t) * v, t * v],
                slope: f.slope,
                weight: f.weight,
                w: f.weight,
                fit: 0.0,
            }
        })
        .collect();
    let total = found.iter().map(|f| f.weight).sum::<f64>() / 20.0;
    for round in 0..12 {
        let mut a = vec![vec![0f64; 2 * KNOTS]; 2 * KNOTS];
        let mut b = vec![0f64; 2 * KNOTS];
        for r in &rows {
            for i in 0..4 {
                b[r.at[i]] += r.w * r.by[i] * r.slope;
                for j in 0..4 {
                    a[r.at[i]][r.at[j]] += r.w * r.by[i] * r.by[j];
                }
            }
        }
        // Smooth: neighbouring knots change alike, and the change down the
        // page is small.
        let mut alike = |from: usize, by: &[f64], much: f64| {
            for i in 0..by.len() {
                for j in 0..by.len() {
                    a[from + i][from + j] += much * total * by[i] * by[j];
                }
            }
        };
        for i in 0..KNOTS - 2 {
            alike(i, &[1.0, -2.0, 1.0], 0.15);
            alike(KNOTS + i, &[1.0, -2.0, 1.0], 1.0);
        }
        for i in 0..KNOTS - 1 {
            alike(KNOTS + i, &[-1.0, 1.0], 0.15);
        }
        for i in 0..KNOTS {
            alike(KNOTS + i, &[1.0], 0.1);
        }
        for (i, row) in a.iter_mut().enumerate() {
            row[i] += 1e-9;
        }
        solve(&mut a, &mut b);
        for r in &mut rows {
            r.fit = (0..4).map(|i| r.by[i] * b[r.at[i]]).sum();
        }
        let off = (2.5 * at(rows.iter().map(|r| (r.slope - r.fit).abs()).collect(), 0.5))
            .max(0.006)
            * if round < 4 { 3.0 } else { 1.0 };
        for r in &mut rows {
            let q = (r.slope - r.fit) / off;
            r.w = r.weight / ((1.0 + q * q) * (1.0 + q * q));
        }
        fit.c = b;
    }
    let fitted = || rows.iter().map(|r| r.fit).collect::<Vec<_>>();
    fit.bend = at(fitted(), 0.97) - at(fitted(), 0.03);
    fit
}

/// How a photo's page lies: where on the small photo each corner of the
/// flattened page's cells is.
struct Shape {
    turn: f64,
    bend: f64,
    w: usize,
    h: usize,
    patches: usize,
    cols: usize,
    lines: Vec<Vec<f32>>,
    frame: (f64, f64),
    photo: (f64, f64),
    cos: f64,
    sin: f64,
}

impl Shape {
    fn corner(&self, i: usize, j: usize) -> (f64, f64) {
        let i = i.min(self.cols - 1);
        let x = (i * CELL) as f64 - self.frame.0 / 2.0;
        let y = self.lines[j.min(self.lines.len() - 1)][i] as f64 - self.frame.1 / 2.0;
        (
            x * self.cos - y * self.sin + self.photo.0 / 2.0,
            x * self.sin + y * self.cos + self.photo.1 / 2.0,
        )
    }

    /// Row `v` of the flattened page (small pixels): where on the small
    /// photo it meets each cell's left side.
    fn row(&self, v: f64) -> Vec<(f64, f64)> {
        let c = v / CELL as f64;
        let j = c.floor().max(0.0) as usize;
        let t = c - j as f64;
        (0..=self.cols)
            .map(|i| {
                let (a, d) = (self.corner(i, j), self.corner(i, j + 1));
                (a.0 + (d.0 - a.0) * t, a.1 + (d.1 - a.1) * t)
            })
            .collect()
    }
}

/// Where on the small photo the point `u` along a [`Shape::row`] is: evenly
/// across its cell, and on past the first and the last.
fn along(row: &[(f64, f64)], u: f64) -> (f64, f64) {
    let c = u / CELL as f64;
    let i = (c.floor().max(0.0) as usize).min(row.len().saturating_sub(3));
    let f = c - i as f64;
    let (a, b) = (row[i], row[i + 1]);
    (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
}

/// How far the flattened page's uprights lean: across, for each pixel down.
/// Thin dark strokes with paper on both sides are counted column by column,
/// in bands of rows, with the rows slid by each lean in turn: the lean that
/// gathers them into the fewest columns is theirs. 0 where none stands out.
fn lean_of(small: &Small, s: &Shape) -> f64 {
    let (w, h) = (s.w, s.h);
    if w < 16 || h < BAND {
        return 0.0;
    }
    let mut g = vec![f32::NAN; w * h];
    for y in 0..h {
        let row = s.row(y as f64);
        for x in 0..w {
            let (sx, sy) = along(&row, x as f64);
            if sx >= 0.0 && sy >= 0.0 && sx < small.w as f64 && sy < small.h as f64 {
                g[y * w + x] = small.a[sy as usize * small.w + sx as usize];
            }
        }
    }
    let mut ink: Vec<(f64, f64, usize)> = Vec::new();
    for y in 0..h {
        let band = y / BAND;
        let down = y as f64 - (band * BAND + BAND / 2) as f64;
        for x in 3..w - 3 {
            let (l, c, r) = (g[y * w + x - 3], g[y * w + x], g[y * w + x + 3]);
            let side = l.min(r);
            // (false for a place past the photo's edge: not a number)
            if side - c > 0.15 * side.max(1.0) {
                ink.push((x as f64, down, band));
            }
        }
    }
    let room = (MOST_LEAN * BAND as f64).ceil() as usize + 1;
    let wide = w + 2 * room;
    let mut columns = vec![0u32; wide * h.div_ceil(BAND)];
    let mut gathered = |lean: f64| -> f64 {
        columns.fill(0);
        for &(x, down, band) in &ink {
            let c = (x - lean * down + room as f64).round() as usize;
            columns[band * wide + c.min(wide - 1)] += 1;
        }
        columns.iter().map(|&n| (n as f64).powi(2)).sum()
    };
    let n = (MOST_LEAN / 0.01).round() as i64;
    let tried: Vec<(f64, f64)> = (-n..=n)
        .map(|i| {
            let lean = i as f64 * 0.01;
            (lean, gathered(lean))
        })
        .collect();
    // (of leans that gather as much, the least: an upright that stands
    // gathers as well slid by a hair either way)
    let better = |b: (f64, f64), t: (f64, f64)| {
        if t.1 > b.1 || (t.1 == b.1 && t.0.abs() < b.0.abs()) {
            t
        } else {
            b
        }
    };
    let best = tried.iter().fold((0.0, 0.0), |b, &t| better(b, t));
    let usual = at(tried.iter().map(|t| t.1).collect(), 0.5);
    if best.1 < 1.2 * usual {
        return 0.0;
    }
    (-4..=4)
        .map(|i| {
            let lean = best.0 + i as f64 * 0.002;
            (lean, gathered(lean))
        })
        .fold(best, better)
        .0
}

fn shape(small: &Small) -> Option<Shape> {
    let (w, h) = (small.w as f64, small.h as f64);
    let found = slopes(small);
    if found.len() < ENOUGH {
        return None;
    }
    // The usual slope, by weight.
    let mut order = found.clone();
    order.sort_by(|a, b| a.slope.total_cmp(&b.slope));
    let mut half = order.iter().map(|f| f.weight).sum::<f64>() / 2.0;
    let usual = order
        .iter()
        .find(|f| {
            half -= f.weight;
            half <= 0.0
        })
        .unwrap_or(&order[order.len() - 1])
        .slope;
    let turn = usual.atan();
    let (cos, sin) = (turn.cos(), turn.sin());
    // The page turned upright, in a frame that holds all of the photo.
    let fw = (w * cos + h * sin.abs()).ceil();
    let fh = (h * cos + w * sin.abs()).ceil();
    let upright: Vec<Patch> = found
        .iter()
        .map(|f| {
            let (x, y) = (f.x - w / 2.0, f.y - h / 2.0);
            Patch {
                x: x * cos + y * sin + fw / 2.0,
                y: y * cos - x * sin + fh / 2.0,
                slope: (f.slope.atan() - turn).tan(),
                weight: f.weight,
            }
        })
        .collect();
    let fit = fit(&upright, fh);
    // Each row of the flattened page is a line followed across the turned
    // one, from its middle outwards.
    let cols = (fw / CELL as f64).ceil() as usize + 1;
    let mid = cols >> 1;
    let cell = CELL as f64;
    let follow = |v: f64| -> Vec<f32> {
        let mut line = vec![0f32; cols];
        line[mid] = v as f32;
        for i in mid + 1..cols {
            let before = line[i - 1] as f64;
            line[i] = (before + cell * fit.slope((i - 1) as f64 * cell, before)) as f32;
        }
        for i in (0..mid).rev() {
            let after = line[i + 1] as f64;
            line[i] = (after - cell * fit.slope((i + 1) as f64 * cell, after)) as f32;
        }
        line
    };
    // (Room above and below for what moves past the frame's edges.)
    let most = follow(0.0).iter().fold(0f32, |m, &v| m.max(v)) as f64;
    let least = follow(fh).iter().fold(f32::INFINITY, |m, &v| m.min(v)) as f64;
    let above = (fh / 8.0).min(most.max(0.0));
    let below = (fh / 8.0).min((fh - least).max(0.0));
    let tall = (fh + above + below).ceil();
    let mut lines = Vec::new();
    let mut v = 0.0;
    while v <= tall + cell {
        lines.push(follow(v - above));
        v += cell;
    }
    Some(Shape {
        turn: turn.to_degrees(),
        bend: fit.bend,
        w: fw as usize,
        h: tall as usize,
        patches: found.len(),
        cols,
        lines,
        frame: (fw, fh),
        photo: (w, h),
        cos,
        sin,
    })
}

/// The photo's pixels (RGBA) as those of its page laid flat, or `None` for
/// a page that is left as it was taken; and what was found of its shape
/// (`None` when there is too little music to say).
pub fn flatten(px: &[u8], w0: usize, h0: usize) -> (Option<Flat>, Option<Said>) {
    if w0 < 2 || h0 < 2 || px.len() != w0 * h0 * 4 {
        return (None, None);
    }
    let small = smaller(px, w0, h0);
    let Some(s) = shape(&small) else {
        return (None, None);
    };
    let lean = lean_of(&small, &s);
    let said = Some(Said {
        turn: s.turn,
        bend: s.bend,
        patches: s.patches,
        lean,
    });
    if s.turn.abs() < TURNED && s.bend < BENT && lean.abs() < LEANT {
        return (None, said);
    }
    let lean = if lean.abs() < LEAN { 0.0 } else { lean };
    // (Room either side for the rows that slide past the frame's edges.)
    let pad = lean.abs() * s.h as f64 / 2.0;
    let wide = s.w as f64 + 2.0 * pad;
    let k = (1.0 / small.scale).min(MOST / wide.max(s.h as f64)); // small pixels to the page's
    let w = (wide * k).floor() as usize;
    let h = (s.h as f64 * k).floor() as usize;
    let mut out = vec![0u8; w * h * 4];
    // Past the photo's edges: the colour round them (lines drawn out from
    // them could be taken for staves).
    let (mut edge, mut n) = ([0f64; 3], 0f64);
    let mut add = |x: usize, y: usize| {
        for (c, e) in edge.iter_mut().enumerate() {
            *e += px[(y * w0 + x) * 4 + c] as f64;
        }
        n += 1.0;
    };
    for x in (0..w0).step_by(8) {
        add(x, 0);
        add(x, h0 - 1);
    }
    for y in (0..h0).step_by(8) {
        add(0, y);
        add(w0 - 1, y);
    }
    let edge = edge.map(|v| (v / n).round().clamp(0.0, 255.0) as u8);
    let up = 1.0 / small.scale;
    for y in 0..h {
        let v = y as f64 / k;
        let row = s.row(v);
        let slide = lean * (v - s.h as f64 / 2.0) - pad;
        for x in 0..w {
            let (sx, sy) = along(&row, x as f64 / k + slide);
            let (sx, sy) = (sx * up - 0.5, sy * up - 0.5);
            let o = (y * w + x) * 4;
            out[o + 3] = 255;
            if sx < 0.0 || sy < 0.0 || sx >= (w0 - 1) as f64 || sy >= (h0 - 1) as f64 {
                out[o..o + 3].copy_from_slice(&edge);
                continue;
            }
            let (ix, iy) = (sx as usize, sy as usize);
            let (fx, fy) = (sx - ix as f64, sy - iy as f64);
            let p = (iy * w0 + ix) * 4;
            let q = p + w0 * 4;
            let ks = [
                (1.0 - fx) * (1.0 - fy),
                fx * (1.0 - fy),
                (1.0 - fx) * fy,
                fx * fy,
            ];
            for ch in 0..3 {
                let v = px[p + ch] as f64 * ks[0]
                    + px[p + 4 + ch] as f64 * ks[1]
                    + px[q + ch] as f64 * ks[2]
                    + px[q + 4 + ch] as f64 * ks[3];
                out[o + ch] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    (Some(Flat { rgba: out, w, h }), said)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of staves, `turn` degrees askew and its lines bowed by `bow`
    /// pixels at the middle, on a darker table; its barlines lean by `lean`
    /// across for each pixel down.
    fn page(w: usize, h: usize, turn: f64, bow: f64) -> Vec<u8> {
        leaning(w, h, turn, bow, 0.0)
    }

    fn leaning(w: usize, h: usize, turn: f64, bow: f64, lean: f64) -> Vec<u8> {
        let (sin, cos) = turn.to_radians().sin_cos();
        let mut px = vec![255u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f64 - w as f64 / 2.0, y as f64 - h as f64 / 2.0);
                // where this pixel is on the flat page
                let u = dx * cos + dy * sin;
                let mut v = dy * cos - dx * sin;
                v -= bow * (1.0 - (2.0 * u / w as f64).powi(2));
                let on_page = u.abs() < w as f64 * 0.42 && v.abs() < h as f64 * 0.42;
                let staff = (v + h as f64).rem_euclid(120.0);
                let line = on_page
                    && staff < 60.0
                    && (staff.rem_euclid(12.0) - 6.0).abs() < 1.0
                    && u.abs() < w as f64 * 0.38;
                let bar = on_page
                    && staff < 60.0
                    && u.abs() < w as f64 * 0.38
                    && (u - lean * v + w as f64).rem_euclid(150.0) < 2.0;
                let g = if line || bar {
                    20
                } else if on_page {
                    235
                } else {
                    90
                };
                px[(y * w + x) * 4..(y * w + x) * 4 + 3].fill(g);
            }
        }
        px
    }

    #[test]
    fn a_flat_page_is_left_as_it_was_taken() {
        let px = page(1200, 1600, 0.0, 0.0);
        let (flat, said) = flatten(&px, 1200, 1600);
        assert!(flat.is_none());
        let said = said.expect("staves enough to say");
        assert!(said.turn.abs() < 0.5, "{said:?}");
        assert!(said.bend < 0.03, "{said:?}");
    }

    #[test]
    fn a_page_askew_is_turned_upright() {
        let px = page(1200, 1600, 7.0, 0.0);
        let (flat, said) = flatten(&px, 1200, 1600);
        assert!((said.unwrap().turn - 7.0).abs() < 0.6, "{said:?}");
        let flat = flat.expect("turned");
        let (again, said) = flatten(&flat.rgba, flat.w, flat.h);
        assert!(again.is_none(), "{said:?}");
        assert!(said.unwrap().turn.abs() < 0.6, "{said:?}");
    }

    #[test]
    fn a_page_seen_from_one_side_has_its_uprights_stood_up() {
        let px = leaning(1200, 1600, 0.0, 0.0, 0.12);
        let (flat, said) = flatten(&px, 1200, 1600);
        assert!((said.unwrap().lean - 0.12).abs() < 0.015, "{said:?}");
        let flat = flat.expect("made again");
        let (again, said) = flatten(&flat.rgba, flat.w, flat.h);
        assert!(again.is_none(), "{said:?}");
        assert!(said.unwrap().lean.abs() < 0.015, "{said:?}");
    }

    #[test]
    fn a_curled_page_is_laid_flat() {
        let px = page(1200, 1600, 0.0, 70.0);
        let (flat, said) = flatten(&px, 1200, 1600);
        assert!(said.unwrap().bend >= BENT, "{said:?}");
        let flat = flat.expect("laid flat");
        let (_, said) = flatten(&flat.rgba, flat.w, flat.h);
        assert!(said.unwrap().bend < 0.06, "{said:?}");
    }
}
