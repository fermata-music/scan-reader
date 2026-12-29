//! align_txt <in.musicxml> <out.musicxml>: a saved page reading with its
//! bars lined up (`align::align`), for measuring the rule without reading
//! the page again.
use fermata_scan_reader::align::align;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("align_txt <in.musicxml> <out.musicxml>");
        std::process::exit(2);
    }
    let text = std::fs::read_to_string(&args[1]).unwrap();
    std::fs::write(&args[2], align(&text)).unwrap();
}
