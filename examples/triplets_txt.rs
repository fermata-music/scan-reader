//! triplets_txt <in.musicxml> <out.musicxml>: a saved page reading with its
//! unmarked triplets written as triplets (`triplets::triplets`), for
//! measuring the rule without reading the page again.
use fermata_scan_reader::triplets::triplets;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("triplets_txt <in.musicxml> <out.musicxml>");
        std::process::exit(2);
    }
    let text = std::fs::read_to_string(&args[1]).unwrap();
    std::fs::write(&args[2], triplets(&text)).unwrap();
}
