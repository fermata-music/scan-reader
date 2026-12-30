//! Fermata's reader of scanned and photographed sheet music.
//!
//! One page of pixels in, MusicXML out, with where every note and staff is on
//! the page (homr's `imgpos` and Partsong's `staff-box` comments). The models
//! are homr's (Christian Liebhardt, AGPL-3.0), run by homr-rs (Paul Fremantle,
//! AGPL-3.0); the page analysis and the grouping of staves into systems are
//! Partsong's `partsong-omr` (AGPL-3.0). This crate is the small driver round
//! them, AGPL-3.0 as they are: a [`Reader`] that holds the models and a
//! [`Job`] that takes a page through its steps, so a host can say how far it
//! is and stop between any two.
//!
//! It knows nothing of Fermata's score model, review or app: what it hands
//! back is homr's own reading. Turning that into a score a person reviews is
//! the app's work, in its own code and under its own licence.
//!
//! The steps of a page, as Partsong's reader takes them:
//!
//! ```text
//! Reader::open(rgba, w, h)      the page laid flat, cut into the staff finder's tiles
//! Job::tiles(), Job::tile(i)    the staff finder over tile i
//! Job::find_staves()            staves and systems from what it saw
//! Job::next()                   Next::Staff: a staff waits to be read; Next::Done(musicxml)
//! Job::read_staff()             the encoder and the decoder over that staff
//! ```

use homr_rs::decoder::Decoder;
use homr_rs::encoder::Encoder;
use homr_rs::preprocess::{Bgr, WIN};
use homr_rs::relations::RelationModels;
use homr_rs::segnet::Segnet;
use partsong_omr::Page;

pub mod align;
pub mod doubt;
pub mod flatten;
pub mod orient;
pub mod place;
pub mod triplets;

#[cfg(target_arch = "wasm32")]
mod wasm;

/// homr's end-of-sequence token (homr/transformer/configs.py).
const EOS_TOKEN: usize = 2;

/// homr's five models, loaded once.
pub struct Reader {
    segnet: Segnet,
    relations: RelationModels,
    encoder: Encoder,
    decoder: Decoder,
}

/// The staff finder alone, for a host that spreads a page's tiles over
/// several workers: each holds one of these and none of the other models.
pub struct TileFinder(Segnet);

impl TileFinder {
    pub fn new(segnet: &[u8]) -> Result<TileFinder, String> {
        Ok(TileFinder(
            Segnet::from_onnx(segnet).map_err(|e| format!("the staff finder: {e}"))?,
        ))
    }

    /// A tile's input ([`Job::tile_input`]) to a class a pixel ([`Job::set_tile`]).
    pub fn classes(&self, input: &[f32]) -> Result<Vec<u8>, String> {
        self.0.classes(input)
    }
}

/// [`Job::beside`] from the layout's JSON: midway between where the read
/// page's staves end and where the staves beside them begin; none where
/// there are none beside, or they do not lie clear to the right.
pub fn beside(layout: &str) -> Option<f64> {
    // (every staff's box is `[x0, y0, x1, y1]`)
    let boxes = |text: &str| -> Vec<[f64; 4]> {
        (text.split('[').filter_map(|part| {
            let mut numbers = (part.split(']').next()?.split(','))
                .map(|n| n.trim().parse::<f64>());
            let found = [
                numbers.next()?.ok()?,
                numbers.next()?.ok()?,
                numbers.next()?.ok()?,
                numbers.next()?.ok()?,
            ];
            numbers.next().is_none().then_some(found)
        }))
        .collect()
    };
    let (read, right) = layout.split_once("\"beside\":")?;
    let read = read.split("\"parts\":").next()?;
    let ends = boxes(read).iter().map(|b| b[2]).fold(f64::MIN, f64::max);
    let begins = boxes(right).iter().map(|b| b[0]).fold(f64::MAX, f64::min);
    (ends > f64::MIN && begins < f64::MAX && begins > ends).then(|| ((ends + begins) / 2.0).round())
}

/// A page (RGBA) as it is read: turned upright when it was taken on its side
/// ([`orient`]), then laid flat when it is askew or curled ([`flatten`]).
/// Nothing for a page to read as it was taken. Needs no model. The last of
/// what it gives is true for a page that was turned off its side.
pub fn lay_flat(rgba: &[u8], w: usize, h: usize) -> Option<(Vec<u8>, usize, usize, bool)> {
    let upright = orient::sideways(rgba, w, h).then(|| orient::turned(rgba, w, h));
    let flat = match &upright {
        Some((px, w, h)) => flatten::flatten(px, *w, *h).0,
        None => flatten::flatten(rgba, w, h).0,
    };
    let turned = upright.is_some();
    (flat.map(|flat| (flat.rgba, flat.w, flat.h)).or(upright)).map(|(px, w, h)| (px, w, h, turned))
}

/// What a page's job wants next.
pub enum Next {
    /// A staff waits: [`Job::read_staff`].
    Staff,
    /// The page is read: its MusicXML.
    Done(String),
}

/// What the staff finder took the page for, in per cent of its pixels: a
/// page with almost no staff lines is no music, and the host can say so.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    pub staff: f64,
    pub heads: f64,
}

/// One page on its way through the reader.
pub struct Job<'r> {
    reader: &'r Reader,
    page: Page,
    maps: Vec<Vec<u8>>,
    staves: usize,
    /// The page as the staff finder sees it, for putting what it marked
    /// back on the page given: where the cropped page starts, its size, and
    /// the size it is resized to (each `(h, w)` but the start, `(x, y)`).
    crop: (f64, f64),
    cropped: (usize, usize),
    resized: (usize, usize),
    /// The noteheads the staff finder marked ([`Job::heads`]), kept from
    /// when the staves were found.
    marked: Vec<[f64; 4]>,
    /// The page as it was before its bars were lined up ([`Job::unaligned`]).
    unaligned: Option<String>,
}

impl Reader {
    /// From the models' `.onnx` bytes: homr 1.0.0's `segnet_308`,
    /// `encoder_pytorch_model_617`, `decoder_pytorch_model_617`,
    /// `staff_pieces_h1` and `staff_relations_pdmx2`.
    pub fn new(
        segnet: &[u8],
        encoder: &[u8],
        decoder: &[u8],
        pieces: &[u8],
        relations: &[u8],
    ) -> Result<Reader, String> {
        Ok(Reader {
            segnet: Segnet::from_onnx(segnet).map_err(|e| format!("the staff finder: {e}"))?,
            relations: RelationModels::from_onnx(pieces, relations)
                .map_err(|e| format!("the system finder: {e}"))?,
            encoder: Encoder::from_onnx(encoder).map_err(|e| format!("the encoder: {e}"))?,
            decoder: Decoder::from_onnx(decoder).map_err(|e| format!("the decoder: {e}"))?,
        })
    }

    /// A page as RGBA pixels (`w * h * 4` bytes), opened: laid flat, resized
    /// and cut into tiles. Positions in the reading are in these pixels.
    pub fn open(&self, rgba: &[u8], w: usize, h: usize) -> Result<Job<'_>, String> {
        if w == 0 || h == 0 || rgba.len() != w * h * 4 {
            return Err(format!("{} bytes for a page of {w} by {h}", rgba.len()));
        }
        // cv2.imread: BGR, the alpha dropped
        let bgr = Bgr {
            w,
            h,
            data: rgba
                .chunks_exact(4)
                .flat_map(|px| [px[2], px[1], px[0]])
                .collect(),
        };
        let (cropped, crop) = homr_rs::preprocess::autocrop(&bgr);
        let resized = homr_rs::preprocess::resize_image(&cropped);
        let (crop, cropped, resized) = (
            (crop.0 as f64, crop.1 as f64),
            (cropped.h, cropped.w),
            (resized.h, resized.w),
        );
        let page = Page::open(bgr, Vec::new(), 1.0);
        let n = page.tiles();
        Ok(Job {
            reader: self,
            page,
            maps: vec![Vec::new(); n],
            staves: 0,
            crop,
            cropped,
            resized,
            marked: Vec::new(),
            unaligned: None,
        })
    }

    /// A whole page at once, each step in turn: `said` hears how far it is.
    pub fn read(
        &self,
        rgba: &[u8],
        w: usize,
        h: usize,
        said: &mut dyn FnMut(Progress),
    ) -> Result<String, String> {
        let mut job = self.open(rgba, w, h)?;
        let n = job.tiles();
        for i in 0..n {
            job.tile(i)?;
            said(Progress::Tile { done: i + 1, of: n });
        }
        job.find_staves()?;
        loop {
            match job.next()? {
                Next::Done(musicxml) => return Ok(musicxml),
                Next::Staff => {
                    job.read_staff()?;
                    said(Progress::Staff { done: job.staves });
                }
            }
        }
    }
}

/// How far a page is.
#[derive(Clone, Copy, Debug)]
pub enum Progress {
    /// The staff finder has done `done` of `of` tiles.
    Tile { done: usize, of: usize },
    /// `done` staves are read; how many there are is not known ahead.
    Staff { done: usize },
}

impl Job<'_> {
    /// How many tiles the staff finder goes over.
    pub fn tiles(&self) -> usize {
        self.maps.len()
    }

    /// The staff finder over tile `i`.
    pub fn tile(&mut self, i: usize) -> Result<(), String> {
        if i >= self.maps.len() {
            return Err(format!("tile {i} of {}", self.maps.len()));
        }
        let map = self.reader.segnet.classes(&self.page.tile(i))?;
        if map.len() != WIN * WIN {
            return Err(format!("the staff finder gave {} values a tile", map.len()));
        }
        self.maps[i] = map;
        Ok(())
    }

    /// Tile `i` as the staff finder takes it (3 x 320 x 320 values), for a
    /// host that runs the staff finder somewhere else (other workers, a GPU).
    pub fn tile_input(&self, i: usize) -> Result<Vec<f32>, String> {
        if i >= self.maps.len() {
            return Err(format!("tile {i} of {}", self.maps.len()));
        }
        Ok(self.page.tile(i))
    }

    /// What the staff finder made of tile `i` somewhere else: a class a pixel.
    pub fn set_tile(&mut self, i: usize, classes: &[u8]) -> Result<(), String> {
        if i >= self.maps.len() {
            return Err(format!("tile {i} of {}", self.maps.len()));
        }
        if classes.len() != WIN * WIN {
            return Err(format!("{} values for a tile", classes.len()));
        }
        self.maps[i] = classes.to_vec();
        Ok(())
    }

    /// What the staff finder saw, once every tile is done.
    pub fn seen(&self) -> Seen {
        let (mut staff, mut heads, mut all) = (0usize, 0usize, 0usize);
        for &c in self.maps.iter().flatten() {
            all += 1;
            match c {
                4 => staff += 1,
                2 => heads += 1,
                _ => {}
            }
        }
        let all = all.max(1) as f64;
        Seen {
            staff: 100.0 * staff as f64 / all,
            heads: 100.0 * heads as f64 / all,
        }
    }

    /// The noteheads the staff finder marked, once every tile is done: each
    /// run of marked pixels that touch as its box on the page given,
    /// `[x0, y0, x1, y1]` (a chord's heads that touch are one box).
    pub fn heads(&self) -> Vec<[f64; 4]> {
        let (h, w) = self.resized;
        if self.maps.iter().any(Vec::is_empty) || h < WIN || w < WIN {
            return Vec::new();
        }
        let merged = homr_rs::preprocess::merge_tiles(&self.maps, h, w);
        let (sx, sy) = (
            w as f64 / self.cropped.1 as f64,
            h as f64 / self.cropped.0 as f64,
        );
        let mut seen = vec![false; h * w];
        let mut out = Vec::new();
        let mut stack = Vec::new();
        for start in 0..h * w {
            if merged[start] != 2 || seen[start] {
                continue;
            }
            let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
            let mut n = 0;
            seen[start] = true;
            stack.push(start);
            while let Some(at) = stack.pop() {
                let (x, y) = (at % w, at / w);
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                n += 1;
                let mut go = |to: usize| {
                    if merged[to] == 2 && !seen[to] {
                        seen[to] = true;
                        stack.push(to);
                    }
                };
                if x > 0 {
                    go(at - 1);
                }
                if x + 1 < w {
                    go(at + 1);
                }
                if y > 0 {
                    go(at - w);
                }
                if y + 1 < h {
                    go(at + w);
                }
            }
            if n >= 12 {
                out.push([
                    x0 as f64 / sx + self.crop.0,
                    y0 as f64 / sy + self.crop.1,
                    (x1 + 1) as f64 / sx + self.crop.0,
                    (y1 + 1) as f64 / sy + self.crop.1,
                ]);
            }
        }
        out
    }

    /// Where the clefs and key signatures stand, once every tile is done:
    /// how many of their pixels lie in the left sixth of the staff lines'
    /// reach across the page, and how many in the right sixth. A page the
    /// right way up has them at the left, where every staff begins.
    pub fn clefs_lean(&self) -> Option<(usize, usize)> {
        let (map, w, _, _) = self.class_map()?;
        // (the staff lines' reach: the columns between which 96% of them lie)
        let mut lines = vec![0usize; w];
        for (i, &c) in map.iter().enumerate() {
            lines[i % w] += (c == 4) as usize;
        }
        let all: usize = lines.iter().sum();
        if all == 0 {
            return None;
        }
        let at = |share: usize| {
            let mut sum = 0;
            (lines.iter())
                .position(|n| {
                    sum += n;
                    sum * 100 >= all * share
                })
                .unwrap_or(w - 1)
        };
        let (x0, x1) = (at(2), at(98));
        let sixth = ((x1 - x0) / 6).max(1);
        let (mut left, mut right) = (0, 0);
        for (i, &c) in map.iter().enumerate() {
            if c == 3 {
                let x = i % w;
                left += (x < x0 + sixth) as usize;
                right += (x + sixth > x1) as usize;
            }
        }
        Some((left, right))
    }

    /// True for a page plainly the right way up, once every tile is done:
    /// its clefs and key signatures stand at the left ends of its staves,
    /// four times what is taken for them at the right ends. Asked of a page
    /// that was turned off its side ([`orient`]), which may have been turned
    /// the wrong way round. A page upside down has few of them anywhere (the
    /// staff finder does not know a clef on its head), so one that is not
    /// plainly upright is settled by looking at it the other way up too: the
    /// way with more of them at the left is the right one.
    pub fn upright(&self) -> bool {
        self.clefs_lean().is_some_and(|(left, right)| left > 4 * right.max(50))
    }

    /// The class the staff finder gave each pixel, once every tile is done
    /// (0 nothing, 1 stems and rests, 2 noteheads, 3 clefs and keys, 4 staff
    /// lines, 5 other symbols): the map row by row, its width and height,
    /// and how it sits on the page given, `[x0, y0, sx, sy]`: the map's
    /// pixel `(x, y)` is the page's `(x / sx + x0, y / sy + y0)`.
    pub fn class_map(&self) -> Option<(Vec<u8>, usize, usize, [f64; 4])> {
        let (h, w) = self.resized;
        if self.maps.iter().any(Vec::is_empty) || h < WIN || w < WIN {
            return None;
        }
        let merged = homr_rs::preprocess::merge_tiles(&self.maps, h, w);
        Some((
            merged,
            w,
            h,
            [
                self.crop.0,
                self.crop.1,
                w as f64 / self.cropped.1 as f64,
                h as f64 / self.cropped.0 as f64,
            ],
        ))
    }

    /// Staves and systems from the tiles; homr's own words where it finds
    /// none ("No staffs found").
    pub fn find_staves(&mut self) -> Result<(), String> {
        if let Some(i) = self.maps.iter().position(Vec::is_empty) {
            return Err(format!("tile {i} is not done"));
        }
        self.marked = self.heads();
        let maps = std::mem::take(&mut self.maps);
        let found = self.page.segment(&maps, &self.reader.relations);
        self.maps = maps;
        found
    }

    /// The page's systems before any staff is read, as Partsong's layout JSON.
    pub fn layout(&self) -> String {
        self.page.layout()
    }

    /// Where the picture holds a second page to the right of the one read
    /// (two pages of an open book taken at once: only the left one is read),
    /// the place across the picture, in its pixels, to cut it at: what is
    /// right of it is a page of its own, to be read after this one.
    pub fn beside(&self) -> Option<f64> {
        beside(&self.layout())
    }

    /// Go on until a staff has to be read, or the page is done.
    pub fn next(&mut self) -> Result<Next, String> {
        Ok(match self.page.step()? {
            // each note's place set on its notehead (place.rs), then the
            // bars lined up across the staves (align.rs), and the
            // triplets the print does not mark written as such (triplets.rs)
            Some(musicxml) => {
                let placed = place::snap(&doubt::lift(&musicxml), &self.marked);
                let lined = triplets::triplets(&align::align(&placed));
                self.unaligned = Some(placed);
                Next::Done(lined)
            }
            None => Next::Staff,
        })
    }

    /// The page as it was before its bars were lined up across the staves,
    /// once `next` gave it done: a change to that rule (align.rs) is measured
    /// on these, without the pages being read again. Given once.
    pub fn unaligned(&mut self) -> Option<String> {
        self.unaligned.take()
    }

    /// The staves read so far.
    pub fn staves(&self) -> usize {
        self.staves
    }

    /// The waiting staff through the encoder and the decoder.
    pub fn read_staff(&mut self) -> Result<(), String> {
        let context = self.reader.encoder.encode(self.page.input().0)?;
        let mut steps = self.reader.decoder.generate(&context)?;
        if steps.last().is_some_and(|s| s.tokens[0] == EOS_TOKEN) {
            steps.pop();
        }
        // (each plain note's token says how sure the decoder was: doubt.rs)
        let marks = doubt::Marks::new();
        let tokens: Vec<i32> = steps
            .iter()
            .flat_map(|s| marks.tokens(s).map(|t| t as i32))
            .collect();
        let attention: Vec<f32> = steps.iter().flat_map(|s| s.attention).collect();
        self.page.staff_result(&tokens, &attention);
        self.staves += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::beside;

    #[test]
    fn a_picture_of_two_pages_is_cut_between_them() {
        // (the left page's staves end at 2292, the right page's begin at 2786)
        let two = "{\"systems\":[[[365,628,2292,700],[391,809,2292,902]],[[286,1915,2292,1993]]],\
                   \"parts\":[1,1,2],\"beside\":[[2786,330,4818,402],[2813,801,4818,891]]}";
        assert_eq!(beside(two), Some(2539.0));
        // (one page: nothing beside)
        let one = "{\"systems\":[[[365,628,2292,700]]],\"parts\":[1]}";
        assert_eq!(beside(one), None);
        // (staves said to be beside that do not lie clear to the right: no cut)
        let over = "{\"systems\":[[[365,628,2292,700]]],\"parts\":[1],\"beside\":[[2000,330,4818,402]]}";
        assert_eq!(beside(over), None);
    }
}
