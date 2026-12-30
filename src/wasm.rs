//! The reader for a Web Worker (`web/worker.js`): the models loaded once,
//! then a page at a time through its steps, so the worker can post how far it
//! is between them and be stopped.

use wasm_bindgen::prelude::*;

use crate::{Job, Next, Reader, TileFinder};

/// The staff finder alone, for the workers that share a page's tiles.
#[wasm_bindgen]
pub struct ScanTiles(TileFinder);

#[wasm_bindgen]
impl ScanTiles {
    #[wasm_bindgen(constructor)]
    pub fn new(segnet: &[u8]) -> Result<ScanTiles, JsValue> {
        Ok(ScanTiles(TileFinder::new(segnet).map_err(js)?))
    }

    /// A tile's input to a class a pixel.
    pub fn classes(&self, input: &[f32]) -> Result<Vec<u8>, JsValue> {
        self.0.classes(input).map_err(js)
    }
}

/// The models, and the page being read. The job borrows the reader, which is
/// boxed and never moved or dropped while a job stands (`job` is declared
/// first, so it is dropped first).
#[wasm_bindgen]
pub struct ScanReader {
    job: Option<Job<'static>>,
    reader: Box<Reader>,
    musicxml: Option<String>,
    unaligned: Option<String>,
}

fn js(e: String) -> JsValue {
    JsValue::from_str(&e)
}

#[wasm_bindgen]
impl ScanReader {
    /// From the five models' `.onnx` bytes.
    #[wasm_bindgen(constructor)]
    pub fn new(
        segnet: &[u8],
        encoder: &[u8],
        decoder: &[u8],
        pieces: &[u8],
        relations: &[u8],
    ) -> Result<ScanReader, JsValue> {
        let reader = Reader::new(segnet, encoder, decoder, pieces, relations).map_err(js)?;
        Ok(ScanReader {
            job: None,
            reader: Box::new(reader),
            musicxml: None,
            unaligned: None,
        })
    }

    /// Open a page (RGBA, `w * h * 4` bytes): how many tiles the staff finder
    /// goes over.
    pub fn open(&mut self, rgba: &[u8], w: usize, h: usize) -> Result<usize, JsValue> {
        self.job = None;
        self.musicxml = None;
        // SAFETY: the reader is boxed, so its address holds while `self`
        // lives; `job` is cleared before the reader could go (field order,
        // and `close`), and nothing hands the reference out.
        let reader: &'static Reader = unsafe { &*(self.reader.as_ref() as *const Reader) };
        let job = reader.open(rgba, w, h).map_err(js)?;
        let n = job.tiles();
        self.job = Some(job);
        Ok(n)
    }

    fn job(&mut self) -> Result<&mut Job<'static>, JsValue> {
        self.job
            .as_mut()
            .ok_or_else(|| js("no page is open".into()))
    }

    /// The staff finder over tile `i`.
    pub fn tile(&mut self, i: usize) -> Result<(), JsValue> {
        self.job()?.tile(i).map_err(js)
    }

    /// Tile `i` as the staff finder takes it, to run it in another worker.
    pub fn tile_input(&mut self, i: usize) -> Result<Vec<f32>, JsValue> {
        self.job()?.tile_input(i).map_err(js)
    }

    /// What another worker's staff finder made of tile `i`.
    pub fn set_tile(&mut self, i: usize, classes: &[u8]) -> Result<(), JsValue> {
        self.job()?.set_tile(i, classes).map_err(js)
    }

    /// Staves and systems, once every tile is done. Returns the share of the
    /// page taken for staff lines, in per cent.
    pub fn find_staves(&mut self) -> Result<f64, JsValue> {
        let job = self.job()?;
        let seen = job.seen();
        job.find_staves().map_err(js)?;
        Ok(seen.staff)
    }

    /// The page's systems as JSON, after `find_staves`.
    pub fn layout(&mut self) -> Result<String, JsValue> {
        Ok(self.job()?.layout())
    }

    /// True for a page plainly the right way up, once every tile is done.
    pub fn upright(&mut self) -> Result<bool, JsValue> {
        Ok(self.job()?.upright())
    }

    /// How much of the clefs and keys stands at the left ends of the staves,
    /// once every tile is done: of a page looked at both ways up, the way
    /// with more is the right one.
    pub fn clefs_left(&mut self) -> Result<f64, JsValue> {
        Ok(self.job()?.clefs_lean().map_or(0.0, |(left, _)| left as f64))
    }

    /// Where to cut the picture when it holds a second page to the right of
    /// the one read, in its pixels, after `find_staves`; none otherwise.
    pub fn beside(&mut self) -> Result<Option<f64>, JsValue> {
        Ok(self.job()?.beside())
    }

    /// True: a staff waits for `read_staff`. False: the page is done and
    /// `musicxml` has it.
    pub fn next(&mut self) -> Result<bool, JsValue> {
        match self.job()?.next().map_err(js)? {
            Next::Staff => Ok(true),
            Next::Done(musicxml) => {
                self.musicxml = Some(musicxml);
                self.unaligned = self.job()?.unaligned();
                self.job = None;
                Ok(false)
            }
        }
    }

    /// The waiting staff through the encoder and the decoder.
    pub fn read_staff(&mut self) -> Result<(), JsValue> {
        self.job()?.read_staff().map_err(js)
    }

    /// The page's MusicXML, once `next` said false. Given once.
    pub fn musicxml(&mut self) -> Option<String> {
        self.musicxml.take()
    }

    /// The page before its bars were lined up across the staves, for
    /// measuring that rule. Given once.
    pub fn unaligned(&mut self) -> Option<String> {
        self.unaligned.take()
    }

    /// Let the open page go.
    pub fn close(&mut self) {
        self.job = None;
        self.musicxml = None;
        self.unaligned = None;
    }
}

/// A photo's page laid flat (`flatten.rs`): the picture the page is from
/// then on.
#[wasm_bindgen]
pub struct LaidFlat {
    rgba: Vec<u8>,
    w: usize,
    h: usize,
    turned: bool,
}

#[wasm_bindgen]
impl LaidFlat {
    /// True for a page that was on its side and was turned a quarter
    /// clockwise: it may stand on its head now (`Reader::upright`).
    #[wasm_bindgen(getter)]
    pub fn turned(&self) -> bool {
        self.turned
    }

    /// The flattened picture's pixels (RGBA). Given once.
    pub fn rgba(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.rgba)
    }

    #[wasm_bindgen(getter)]
    pub fn w(&self) -> usize {
        self.w
    }

    #[wasm_bindgen(getter)]
    pub fn h(&self) -> usize {
        self.h
    }
}

/// A page (RGBA) that is on its side, askew or curled, turned upright and
/// laid flat; nothing for a page to read as it was taken. Needs no model.
#[wasm_bindgen]
pub fn lay_flat(rgba: &[u8], w: usize, h: usize) -> Option<LaidFlat> {
    let (rgba, w, h, turned) = crate::lay_flat(rgba, w, h)?;
    Some(LaidFlat { rgba, w, h, turned })
}

/// A picture (RGBA) turned half round.
#[wasm_bindgen]
pub fn half_turn(rgba: &[u8]) -> Vec<u8> {
    crate::orient::half_turned(rgba)
}
