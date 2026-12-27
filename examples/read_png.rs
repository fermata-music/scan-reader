//! read_png <models dir> <page.png>... : each page's MusicXML beside it
//! (<page>.scan.musicxml), and how long each step took.
use fermata_scan_reader::{Progress, Reader};
use std::fs;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("read_png <models dir> <page.png>...");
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
    println!(
        "models loaded in {:.0} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    for path in &args[2..] {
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
        let (mut tiles_s, mut staves) = (0.0, 0);
        let read = reader.read(&rgba, w, h, &mut |p| match p {
            Progress::Tile { done, of } if done == of => tiles_s = t.elapsed().as_secs_f64(),
            Progress::Staff { done } => staves = done,
            _ => {}
        });
        match read {
            Ok(musicxml) => {
                let notes = musicxml.matches("<note>").count() + musicxml.matches("<note ").count();
                println!(
                    "{path}: {w}x{h}, {:.1} s ({tiles_s:.1} s the staff finder), {staves} staves, {notes} notes",
                    t.elapsed().as_secs_f64()
                );
                fs::write(format!("{path}.scan.musicxml"), musicxml).unwrap();
            }
            Err(e) => println!(
                "{path}: {w}x{h} failed after {:.1} s: {e}",
                t.elapsed().as_secs_f64()
            ),
        }
    }
}
