//! orient_png <in.png>...: for each page, whether its staff lines are taken
//! to run down as it is (they should not), and whether it is taken for a
//! page on its side once turned a quarter either way (it should be, when the
//! turned picture is wider than tall). A line a page, then the counts.
use fermata_scan_reader::orient::{lines_run_down, sideways, turned};
use std::fs;

fn main() {
    let (mut pages, mut down, mut wide, mut seen) = (0, 0, 0, 0);
    for path in std::env::args().skip(1) {
        let d = png::Decoder::new(fs::File::open(&path).unwrap());
        let mut r = d.read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size()];
        let info = r.next_frame(&mut buf).unwrap();
        let (w, h) = (info.width as usize, info.height as usize);
        let px = &buf[..info.buffer_size()];
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => px.to_vec(),
            png::ColorType::Rgb => px
                .chunks_exact(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            png::ColorType::GrayscaleAlpha => px
                .chunks_exact(2)
                .flat_map(|p| [p[0], p[0], p[0], p[1]])
                .collect(),
            c => panic!("{c:?}"),
        };
        let as_is = lines_run_down(&rgba, w, h);
        let (once, w1, h1) = turned(&rgba, w, h);
        let clockwise = sideways(&once, w1, h1);
        let (twice, w2, h2) = turned(&once, w1, h1);
        let (thrice, w3, h3) = turned(&twice, w2, h2);
        let anticlockwise = sideways(&thrice, w3, h3);
        println!("{path}: {w}x{h} down as it is {as_is}; on its side seen {clockwise} {anticlockwise}");
        pages += 1;
        down += as_is as usize;
        {
            wide += 2;
            seen += clockwise as usize + anticlockwise as usize;
        }
    }
    println!("{pages} pages: {down} taken for lines down as they are; turned onto their side, {seen} of {wide} seen");
}
