//! classmap <models dir> <out dir> <page.png>... : the class the staff finder
//! gives each pixel of a page (`Job::class_map`), written at the page's own
//! size as an 8-bit grey PNG whose values are the classes (0 to 5), in
//! <out dir>/<song folder>-<page>.classes.png. A trial's tool: for erasing
//! the music from the bands the words are read in.
use fermata_scan_reader::Reader;
use std::fs;
use std::path::Path;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("classmap <models dir> <out dir> <page.png>...");
        std::process::exit(2);
    }
    let dir = &args[1];
    let out = Path::new(&args[2]);
    let model = |start: &str| {
        let f = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                let n = p.file_name().unwrap().to_string_lossy().into_owned();
                n.starts_with(start) && n.ends_with(".onnx")
            })
            .unwrap_or_else(|| panic!("no {start}*.onnx in {dir}"));
        fs::read(f).unwrap()
    };
    let reader = Reader::new(
        &model("segnet_308"),
        &model("encoder_pytorch_model_617"),
        &model("decoder_pytorch_model_617"),
        &model("staff_pieces_h1"),
        &model("staff_relations_pdmx2"),
    )
    .unwrap();
    for path in &args[3..] {
        let d = png::Decoder::new(fs::File::open(path).unwrap());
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
        let t = Instant::now();
        let mut job = reader.open(&rgba, w, h).unwrap();
        for i in 0..job.tiles() {
            job.tile(i).unwrap();
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let (map, mw, mh, [x0, y0, sx, sy]) = job.class_map().expect("a page too small for a tile");
        // Each page pixel takes the class of the map's pixel it falls in.
        let mut page = vec![0u8; w * h];
        for y in 0..h {
            let my = ((y as f64 - y0) * sy).floor();
            if my < 0.0 || my >= mh as f64 {
                continue;
            }
            for x in 0..w {
                let mx = ((x as f64 - x0) * sx).floor();
                if mx < 0.0 || mx >= mw as f64 {
                    continue;
                }
                page[y * w + x] = map[my as usize * mw + mx as usize];
            }
        }
        let p = Path::new(path);
        let song = p
            .parent()
            .and_then(|d| d.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name = format!(
            "{song}-{}.classes.png",
            p.file_stem().unwrap().to_string_lossy()
        );
        let file = fs::File::create(out.join(&name)).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        e.set_color(png::ColorType::Grayscale);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&page).unwrap();
        println!("{name}: page {w}x{h}, map {mw}x{mh} at ({x0}, {y0}) scale {sx:.4} {sy:.4}, {} tiles in {ms:.0} ms", job.tiles());
    }
}
