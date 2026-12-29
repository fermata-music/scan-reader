//! flatten_png <in.png> <out.png>: the page laid flat (`flatten::flatten`),
//! or copied as it is where it is left alone; says what was found.
use fermata_scan_reader::flatten::flatten;
use std::fs;
use std::io::BufWriter;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("flatten_png <in.png> <out.png>");
        std::process::exit(2);
    }
    let d = png::Decoder::new(fs::File::open(&args[1]).unwrap());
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
    let (flat, said) = flatten(&rgba, w, h);
    let found = match said {
        Some(s) => format!(
            "turn {:.2} bend {:.3} patches {} lean {:.3}",
            s.turn, s.bend, s.patches, s.lean
        ),
        None => "too little music to say".into(),
    };
    match flat {
        Some(f) => {
            let grey: Vec<u8> = f
                .rgba
                .chunks_exact(4)
                .map(|p| {
                    (0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64).round() as u8
                })
                .collect();
            let mut e = png::Encoder::new(
                BufWriter::new(fs::File::create(&args[2]).unwrap()),
                f.w as u32,
                f.h as u32,
            );
            e.set_color(png::ColorType::Grayscale);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(&grey).unwrap();
            println!(
                "{}: flattened {}x{} -> {}x{}; {found}",
                args[1], w, h, f.w, f.h
            );
        }
        None => {
            fs::copy(&args[1], &args[2]).unwrap();
            println!("{}: left; {found}", args[1]);
        }
    }
}
