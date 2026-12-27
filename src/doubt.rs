//! The decoder's own doubt about a note, carried out to the reading.
//!
//! homr's decoder picks each note's rhythm, pitch and accidental as the most
//! likely of its vocabulary, and knows how likely that was. Partsong's layout
//! takes token numbers only, so the doubt rides through it as a mark no
//! print has: a note with no articulation of its own is given a combination
//! of ornaments that says how sure the decoder was, and once the page's
//! MusicXML is written the combination is taken off again and a comment
//! left in its place, `<!-- unsure: 1 -->` (least sure) to `3`. The app asks
//! the bars so marked.

use homr_rs::decoder::Step;
use homr_rs::tokens::articulation_vocab;

/// Below these the least sure of the note's rhythm, pitch, accidental and
/// voice is in band 1, 2, ... 5.
const BANDS: [f32; 5] = [0.5, 0.7, 0.85, 0.95, 0.99];
/// The rhythm head was trained with smoothed labels: a rhythm it is sure of
/// comes out near this, where the other heads come out near 1.
const RHYTHM_TOP: f32 = 0.9;
/// The combinations that stand for the bands, and what the writer makes of them.
const MARKS: [(&str, [&str; 2]); 5] = [
    ("trill_turn", ["<trill-mark", "<inverted-turn"]),
    ("mordent_trill", ["<mordent", "<trill-mark"]),
    ("mordent_staccato", ["<mordent", "<staccato"]),
    ("staccato_turn", ["<staccato", "<inverted-turn"]),
    ("tenuto_trill", ["<tenuto", "<trill-mark"]),
];

/// How likely the chosen token of one head was.
fn chosen(logits: &[f32], token: usize) -> f32 {
    let top = logits.iter().copied().fold(f32::MIN, f32::max);
    let sum: f32 = logits.iter().map(|l| (l - top).exp()).sum();
    (logits.get(token).copied().unwrap_or(f32::MIN) - top).exp() / sum
}

/// The token numbers that stand for "no articulation" and for each band.
pub struct Marks {
    plain: usize,
    bands: [usize; 5],
}

impl Marks {
    pub fn new() -> Marks {
        let vocab = articulation_vocab();
        let at = |name: &str| {
            vocab
                .iter()
                .position(|a| a == name)
                .expect("in homr's vocabulary")
        };
        Marks {
            plain: 1,
            bands: MARKS.map(|(name, _)| at(name)),
        }
    }

    /// The step's tokens, a plain note's articulation saying its band.
    pub fn tokens(&self, step: &Step) -> [usize; 6] {
        let mut tokens = step.tokens;
        if tokens[4] != self.plain {
            return tokens;
        }
        // (heads 0 to 3: rhythm, pitch, accidental, upper or lower voice)
        let sure = (0..4)
            .map(|head| {
                let p = chosen(&step.logits[head], step.tokens[head]);
                if head == 0 {
                    (p / RHYTHM_TOP).min(1.0)
                } else {
                    p
                }
            })
            .fold(1.0, f32::min);
        if let Some(band) = BANDS.iter().position(|b| sure < *b) {
            tokens[4] = self.bands[band];
        }
        tokens
    }
}

impl Default for Marks {
    fn default() -> Self {
        Self::new()
    }
}

/// `text` without the element `tag` (`<tag>...</tag>` or `<tag />`), if it holds only marks.
fn without(text: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let (Some(from), Some(to)) = (text.find(&open), text.find(&close)) else {
        return text.to_string();
    };
    format!("{}{}", &text[..from].trim_end(), &text[to + close.len()..])
}

/// The reading with each band's ornaments taken off and a comment in their place.
pub fn lift(musicxml: &str) -> String {
    let mut out = String::with_capacity(musicxml.len());
    let mut from = 0;
    while let Some(found) = musicxml[from..].find("<note") {
        let start = from + found;
        let Some(len) = musicxml[start..].find("</note>") else {
            break;
        };
        let end = start + len;
        out.push_str(&musicxml[from..start]);
        let note = &musicxml[start..end];
        from = end;
        let band = MARKS
            .iter()
            .position(|(_, tags)| tags.iter().all(|t| note.contains(t)));
        let Some(band) = band else {
            out.push_str(note);
            continue;
        };
        let mut plain = without(&without(note, "ornaments"), "articulations");
        // (a <notations> left with nothing in it goes too)
        if let (Some(a), Some(b)) = (plain.find("<notations>"), plain.find("</notations>")) {
            if plain[a + "<notations>".len()..b].trim().is_empty() {
                plain = format!(
                    "{}{}",
                    plain[..a].trim_end(),
                    &plain[b + "</notations>".len()..]
                );
            }
        }
        out.push_str(&plain);
        out.push_str(&format!("<!-- unsure: {} -->", band + 1));
    }
    out.push_str(&musicxml[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_likeliest_of_two_is_how_sure() {
        let p = chosen(&[0.0, 0.0], 0);
        assert!((p - 0.5).abs() < 1e-6, "{p}");
        assert!(chosen(&[9.0, 0.0, 0.0], 0) > 0.99);
    }

    #[test]
    fn a_bands_ornaments_become_a_comment_and_the_notes_own_marks_stay() {
        let note = |inside: &str| {
            format!("<note><pitch><step>C</step></pitch><notations>{inside}</notations><!-- imgpos: 1, 2 --></note>")
        };
        let text = format!(
            "<part>{}{}{}{}</part>",
            note("<ornaments><trill-mark /><inverted-turn /></ornaments>"),
            note("<tied type=\"start\" /><articulations><mordent /></articulations><ornaments><trill-mark /></ornaments>"),
            note("<articulations><staccato /></articulations>"),
            note("<ornaments><trill-mark /></ornaments>"),
        );
        let out = lift(&text);
        let notes: Vec<&str> = out.split("<note>").skip(1).collect();
        assert!(
            notes[0].contains("<!-- unsure: 1 -->") && !notes[0].contains("notations"),
            "{out}"
        );
        assert!(
            notes[1].contains("<!-- unsure: 2 -->") && notes[1].contains("<tied"),
            "{out}"
        );
        assert!(
            !notes[1].contains("mordent") && !notes[1].contains("trill"),
            "{out}"
        );
        // (a staccato or a trill of the print's own is no mark)
        assert!(
            notes[2].contains("<staccato") && !notes[2].contains("unsure"),
            "{out}"
        );
        assert!(
            notes[3].contains("<trill-mark") && !notes[3].contains("unsure"),
            "{out}"
        );
    }
}
