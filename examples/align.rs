//! A page's reading with its bars lined up across the staves (`align.rs`),
//! for trying the rule on readings already made:
//!
//!     cargo run --release --example align -- page.musicxml out.musicxml

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(from), Some(to)) = (args.next(), args.next()) else {
        eprintln!("align <page.musicxml> <out.musicxml>");
        std::process::exit(2);
    };
    let given = std::fs::read_to_string(&from).expect("the reading");
    let lined = fermata_scan_reader::align::align(&given);
    std::fs::write(&to, &lined).expect("the reading lined up");
    if lined != given {
        println!("{from}: lined up");
    }
}
