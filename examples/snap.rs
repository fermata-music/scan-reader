//! snap <page.scan.musicxml> <page.heads.json> <out.musicxml>: a reading
//! with each note's place set on its notehead (`place::snap`), for measuring.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&args[1]).unwrap();
    let heads: Vec<[f64; 4]> = std::fs::read_to_string(&args[2])
        .unwrap()
        .trim_matches(|c| c == '[' || c == ']')
        .split("], [")
        .filter(|s| !s.trim().is_empty())
        .map(|b| {
            let v: Vec<f64> = b.split(',').map(|n| n.trim().parse().unwrap()).collect();
            [v[0], v[1], v[2], v[3]]
        })
        .collect();
    std::fs::write(&args[3], fermata_scan_reader::place::snap(&text, &heads)).unwrap();
}
