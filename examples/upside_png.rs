//! upside_png <models dir> <page.png>... : for each page as it is and turned
//! half round, where its clefs and keys stand (`Job::clefs_lean`) and
//! whether it is plainly upright. A line a page, then the counts.
use fermata_scan_reader::Reader;
use std::fs;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("upside_png <models dir> <page.png>...");
        std::process::exit(2);
    }
    let dir = &args[1];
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
    let t = Instant::now();
    let reader = Reader::new(
        &model("segnet_308"),
        &model("encoder_pytorch_model_617"),
        &model("decoder_pytorch_model_617"),
        &model("staff_pieces_h1"),
        &model("staff_relations_pdmx2"),
    )
    .unwrap();
    println!("models loaded in {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
    let (mut pages, mut wrong, mut missed) = (0, 0, 0);
    for path in &args[2..] {
        let d = png::Decoder::new(fs::File::open(path).unwrap());
        let mut r = d.read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size()];
        let info = r.next_frame(&mut buf).unwrap();
        let (w, h) = (info.width as usize, info.height as usize);
        let px = &buf[..info.buffer_size()];
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => px.to_vec(),
            png::ColorType::Rgb => px.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
            png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            png::ColorType::GrayscaleAlpha => {
                px.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect()
            }
            c => panic!("{c:?}"),
        };
        let (mut said, mut first) = (String::new(), 0);
        for (name, px) in [("as it is", rgba.clone()), ("turned", fermata_scan_reader::orient::half_turned(&rgba))] {
            let mut job = reader.open(&px, w, h).unwrap();
            for i in 0..job.tiles() {
                job.tile(i).unwrap();
            }
            let lean = job.clefs_lean().unwrap_or((0, 0));
            said += &format!(" {name} {lean:?} upright {};", job.upright());
            if name == "turned" {
                // (looked at both ways up: the way with more at the left wins)
                missed += (job.upright() || lean.0 >= first) as usize;
            } else {
                first = lean.0;
                wrong += !job.upright() as usize;
            }
        }
        pages += 1;
        println!("{path}:{said}");
    }
    println!("{pages} pages: {wrong} not plainly upright as they are (looked at both ways); turned half round, {missed} left on their heads");
}
