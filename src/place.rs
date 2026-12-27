//! Each note's place on the page, set on the notehead the staff finder saw.
//!
//! homr says where a note is from where its decoder was looking as it wrote
//! the note (`imgpos`), which is about a notehead out and now and then a
//! bar out. The staff finder marks the noteheads themselves. Here a staff's
//! notes, in the order they were written, are matched to the noteheads
//! along that staff from left to right, each note to a head of its own
//! near where the decoder looked, and the note's place becomes the head's.
//! A note that finds no head keeps the place it had.

/// A note that sounds, as the reading has it.
struct Onset {
    /// Where its `imgpos` numbers are in the text.
    at: std::ops::Range<usize>,
    x: f64,
    y: f64,
    /// Further notes of its chord: their `imgpos` numbers.
    chord: Vec<(std::ops::Range<usize>, f64)>,
}

fn numbers<const N: usize>(text: &str) -> Option<[f64; N]> {
    let mut out = [0.0; N];
    let mut parts = text.split(',');
    for slot in &mut out {
        *slot = parts.next()?.trim().parse().ok()?;
    }
    Some(out)
}

/// The numbers after `<!-- key:` in `note`, and where they are in it.
fn comment<'a>(note: &'a str, key: &str) -> Option<(std::ops::Range<usize>, &'a str)> {
    let open = format!("<!-- {key}:");
    let from = note.find(&open)? + open.len();
    let to = from + note[from..].find("-->")?;
    Some((from..to, &note[from..to]))
}

/// A note matched to no head costs this many staff spaces.
const ALONE: f64 = 12.0;
/// A head no note takes costs this many: on a staff of one voice every
/// head is a note's.
const SPARE: f64 = 4.0;
/// However far from a head the decoder looked, it counts for no more than
/// this: when it is out, it is out by anything.
const FAR: f64 = 8.0;
/// The decoder looks this far right of a head, in staff spaces (measured
/// on the bench's pages).
const LOOKS_RIGHT: f64 = 0.3;

/// A staff's onsets on its heads' columns: for each onset the column it
/// takes, in rising order, or none. `xs` and `cols` in staff spaces.
fn matched(xs: &[f64], cols: &[f64]) -> Vec<Option<usize>> {
    let (n, m) = (xs.len(), cols.len());
    // best[i][j]: the first i onsets placed among the first j columns
    let mut best = vec![vec![0.0f64; m + 1]; n + 1];
    for j in 1..=m {
        best[0][j] = best[0][j - 1] + SPARE;
    }
    for i in 1..=n {
        best[i][0] = best[i - 1][0] + ALONE;
        for j in 1..=m {
            let take = best[i - 1][j - 1] + (xs[i - 1] - LOOKS_RIGHT - cols[j - 1]).abs().min(FAR);
            let skip_col = best[i][j - 1] + SPARE;
            let alone = best[i - 1][j] + ALONE;
            best[i][j] = take.min(skip_col).min(alone);
        }
    }
    let mut out = vec![None; n];
    let (mut i, mut j) = (n, m);
    while i > 0 {
        if j == 0 {
            i -= 1;
            continue;
        }
        let take = best[i - 1][j - 1] + (xs[i - 1] - LOOKS_RIGHT - cols[j - 1]).abs().min(FAR);
        if best[i][j] == best[i][j - 1] + SPARE {
            j -= 1;
        } else if best[i][j] == take {
            out[i - 1] = Some(j - 1);
            i -= 1;
            j -= 1;
        } else {
            i -= 1;
        }
    }
    out
}

/// The reading with each note's `imgpos` on its notehead. `heads` are the
/// staff finder's, as boxes on the page (`Job::heads`).
pub fn snap(musicxml: &str, heads: &[[f64; 4]]) -> String {
    // The onsets, staff by staff along a system (one staff box), voice by
    // voice: a run ends where the staff box changes or the bar goes back.
    let mut runs: Vec<([f64; 4], Vec<Onset>)> = Vec::new();
    let mut open: Vec<(String, usize)> = Vec::new(); // the staff box's text, its run
    let mut from = 0;
    let mut part = 0;
    while let Some(found) = musicxml[from..].find("<note") {
        let start = from + found;
        let Some(len) = musicxml[start..].find("</note>") else {
            break;
        };
        let end = start + len;
        let between = &musicxml[from..start];
        if between.contains("<part ") {
            part += 1;
            open.clear();
        }
        if between.contains("<backup>") {
            // another voice starts over: its notes are a run of their own
            open.clear();
        }
        let note = &musicxml[start..end];
        from = end;
        if note.contains("<rest") || !note.contains("<pitch>") {
            continue;
        }
        let (Some((at, pos)), Some((_, staff))) =
            (comment(note, "imgpos"), comment(note, "staff-box"))
        else {
            continue;
        };
        let (Some([x, y]), Some(staff_box)) = (numbers::<2>(pos), numbers::<4>(staff)) else {
            continue;
        };
        let at = start + at.start..start + at.end;
        let key = format!("{part} {staff}");
        let run = match open.iter().find(|(k, _)| *k == key) {
            Some((_, run)) => *run,
            None => {
                runs.push((staff_box, Vec::new()));
                open.push((key, runs.len() - 1));
                runs.len() - 1
            }
        };
        let onsets = &mut runs[run].1;
        match onsets.last_mut() {
            Some(last) if note.contains("<chord") => last.chord.push((at, y)),
            _ => onsets.push(Onset {
                at,
                x,
                y,
                chord: Vec::new(),
            }),
        }
    }

    // Each run on its staff's heads.
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for (staff, onsets) in &runs {
        let unit = (staff[3] - staff[1]) / 4.0;
        if unit <= 0.0 {
            continue;
        }
        // The heads on or about this staff, as columns: heads over one
        // another (a chord, or two voices on a beat) are one column.
        let mut near: Vec<[f64; 4]> = (heads.iter().copied())
            .filter(|h| {
                let y = (h[1] + h[3]) / 2.0;
                y >= staff[1] - 4.0 * unit
                    && y <= staff[3] + 4.0 * unit
                    && h[2] >= staff[0] - unit
                    && h[0] <= staff[2] + unit
            })
            .collect();
        near.sort_by(|a, b| (a[0] + a[2]).total_cmp(&(b[0] + b[2])));
        let mut cols: Vec<(f64, f64)> = Vec::new(); // a column's middle and its width's sum
        let mut counts: Vec<f64> = Vec::new();
        for h in near {
            let x = (h[0] + h[2]) / 2.0;
            match cols.last_mut() {
                Some((sum, _)) if (x - *sum / counts[counts.len() - 1]).abs() < 0.6 * unit => {
                    *sum += x;
                    *counts.last_mut().expect("a column") += 1.0;
                }
                _ => {
                    cols.push((x, 0.0));
                    counts.push(1.0);
                }
            }
        }
        let cols: Vec<f64> = (cols.iter().zip(&counts))
            .map(|((sum, _), n)| sum / n)
            .collect();
        let xs: Vec<f64> = onsets.iter().map(|o| o.x / unit).collect();
        let scaled: Vec<f64> = cols.iter().map(|c| c / unit).collect();
        for (onset, col) in onsets.iter().zip(matched(&xs, &scaled)) {
            let Some(col) = col else { continue };
            let x = cols[col].round();
            edits.push((onset.at.clone(), format!(" {x}, {} ", onset.y)));
            for (at, y) in &onset.chord {
                edits.push((at.clone(), format!(" {x}, {y} ")));
            }
        }
    }
    edits.sort_by_key(|(at, _)| at.start);
    let mut out = String::with_capacity(musicxml.len());
    let mut done = 0;
    for (at, text) in edits {
        out.push_str(&musicxml[done..at.start]);
        out.push_str(&text);
        done = at.end;
    }
    out.push_str(&musicxml[done..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(x: u32, extra: &str) -> String {
        format!(
            "<note>{extra}<pitch><step>C</step><octave>5</octave></pitch>\
             <!-- imgpos: {x}, 120 --><!-- staff-box: 100, 100, 900, 140 --></note>"
        )
    }

    fn places(text: &str) -> Vec<f64> {
        text.split("<!-- imgpos:")
            .skip(1)
            .map(|t| numbers::<2>(t.split("-->").next().unwrap()).unwrap()[0])
            .collect()
    }

    #[test]
    fn notes_take_the_heads_along_their_staff_in_order() {
        // the decoder looked at 400 and 410 for two notes whose heads are
        // at 300 and 500, and to the right of the third's
        let text = format!(
            "<part id=\"P1\">{}{}{}</part>",
            note(400, ""),
            note(410, ""),
            note(712, "")
        );
        let heads = [
            [294.0, 114.0, 306.0, 126.0],
            [494.0, 114.0, 506.0, 126.0],
            [694.0, 114.0, 706.0, 126.0],
        ];
        assert_eq!(places(&snap(&text, &heads)), [300.0, 500.0, 700.0]);
    }

    #[test]
    fn a_chord_shares_its_head_and_a_note_with_none_keeps_its_place() {
        let text = format!(
            "<part id=\"P1\">{}{}{}</part>",
            note(305, ""),
            note(305, "<chord />"),
            note(880, "")
        );
        let heads = [[294.0, 104.0, 306.0, 126.0]];
        assert_eq!(places(&snap(&text, &heads)), [300.0, 300.0, 880.0]);
    }

    #[test]
    fn heads_on_another_staff_are_left_alone() {
        let text = format!("<part id=\"P1\">{}</part>", note(400, ""));
        let heads = [[394.0, 414.0, 406.0, 426.0]];
        assert_eq!(places(&snap(&text, &heads)), [400.0]);
    }
}
