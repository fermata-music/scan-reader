//! Triplets the print does not mark.
//!
//! An accompaniment in running triplets is printed with its figure "3" over
//! the first groups, or over none: the eighths are beamed in threes or sixes
//! and the reader is left to see that eighteen of them fill a bar of three
//! halves. homr reads what is printed, so such a bar comes out half as long
//! again as the same bar of the other parts, with the hand beside it spread
//! out to match, and whoever joins the pages has a bar that does not add up.
//!
//! Here, once the page's bars are lined up, a voice whose plain eighths (or
//! sixteenths) stand in runs of three, and which is as long as the other
//! parts' bar once those runs are counted as triplets, is written as
//! triplets. The other parts must say so: a part alone on its page is left
//! as it was read, and so is a bar where any voice read plainly is as long
//! as the long one. Fermata's own rule, not Partsong's.

use std::collections::HashMap;
use std::ops::Range;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Note,
    Backup,
    Forward,
}

struct Item {
    kind: Kind,
    /// In the bar's text.
    span: Range<usize>,
    duration: i64,
    /// A note or rest that takes time of its own (no chord note, no grace).
    head: bool,
    /// The value of a head that could be a triplet's: undotted, with no
    /// ratio of its own.
    plain: Option<&'static str>,
    /// A whole bar's rest.
    whole: bool,
}

/// A voice of a bar: what is written up to a step back.
struct Voice {
    items: Range<usize>,
    length: i64,
    forwards: i64,
    whole: bool,
}

struct Bar {
    /// In the part's text.
    span: Range<usize>,
    divisions: i64,
    items: Vec<Item>,
    voices: Vec<Voice>,
}

/// A length in quarter notes, as thirds of a division over the divisions.
#[derive(Clone, Copy)]
struct Length(i64, i64);

impl Length {
    fn key(self) -> (i64, i64) {
        let g = gcd(self.0.abs().max(1), self.1.max(1));
        (self.0 / g, self.1 / g)
    }
}

impl PartialEq for Length {
    fn eq(&self, other: &Length) -> bool {
        self.0 * other.1 == other.0 * self.1
    }
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

fn number(text: &str, tag: &str) -> Option<i64> {
    let open = format!("<{tag}>");
    let from = text.find(&open)? + open.len();
    let to = from + text[from..].find('<')?;
    text[from..to].trim().parse().ok()
}

fn element_end(text: &str, tag: &str) -> usize {
    let close = format!("</{tag}>");
    text.find(&close).map_or(text.len(), |end| end + close.len())
}

fn parse(part: &str) -> Vec<Bar> {
    let (mut bars, mut divisions, mut at) = (Vec::new(), 1, 0);
    while let Some(i) = part[at..].find("<measure") {
        let from = at + i;
        let to = from + element_end(&part[from..], "measure");
        let text = &part[from..to];
        divisions = number(text, "divisions").filter(|d| *d > 0).unwrap_or(divisions);
        let mut items = Vec::new();
        let mut k = 0;
        while let Some(i) = text[k..].find('<') {
            let start = k + i;
            let rest = &text[start..];
            let (kind, tag) = if rest.starts_with("<note>") || rest.starts_with("<note ") {
                (Kind::Note, "note")
            } else if rest.starts_with("<backup>") {
                (Kind::Backup, "backup")
            } else if rest.starts_with("<forward>") {
                (Kind::Forward, "forward")
            } else {
                k = start + 1;
                continue;
            };
            let end = start + element_end(rest, tag);
            let el = &text[start..end];
            let note = kind == Kind::Note;
            let head = note && !el.contains("<chord") && !el.contains("<grace");
            let tripled = el.contains("<time-modification") || el.contains("<dot");
            let plain = ["eighth", "16th"]
                .into_iter()
                .find(|v| head && !tripled && el.contains(&format!("<type>{v}</type>")));
            items.push(Item {
                kind,
                span: start..end,
                duration: number(el, "duration").unwrap_or(0),
                head,
                plain,
                whole: note && el.contains("<rest") && el.contains("measure=\"yes\""),
            });
            k = end;
        }
        let mut voices = Vec::new();
        let mut first = 0;
        for end in 0..=items.len() {
            if end < items.len() && items[end].kind != Kind::Backup {
                continue;
            }
            let of = &items[first..end];
            if of.iter().any(|i| i.head) {
                voices.push(Voice {
                    items: first..end,
                    length: of.iter().filter(|i| i.head).map(|i| i.duration).sum(),
                    forwards: of
                        .iter()
                        .filter(|i| i.kind == Kind::Forward)
                        .map(|i| i.duration)
                        .sum(),
                    whole: of.iter().any(|i| i.whole),
                });
            }
            first = end + 1;
        }
        bars.push(Bar {
            span: from..to,
            divisions,
            items,
            voices,
        });
        at = to;
    }
    bars
}

impl Bar {
    fn length(&self, voice: &Voice) -> Length {
        Length(3 * voice.length, self.divisions)
    }

    /// What the voice's plain `value`s take, where they all stand in runs of
    /// three: a third of it is what triplets would save.
    fn runs(&self, voice: &Voice, value: &str) -> Option<i64> {
        let (mut run, mut sum) = (0, 0);
        for item in self.items[voice.items.clone()].iter().filter(|i| i.head) {
            if item.plain == Some(value) {
                run += 1;
                sum += item.duration;
            } else if run % 3 != 0 {
                return None;
            } else {
                run = 0;
            }
        }
        (run % 3 == 0 && sum > 0).then_some(sum)
    }

    /// The voice as triplets of `value`, where its runs allow: how long it
    /// then is.
    fn as_triplets(&self, voice: &Voice) -> Option<(&'static str, Length)> {
        if voice.whole || voice.forwards > 0 {
            return None;
        }
        ["eighth", "16th"].into_iter().find_map(|value| {
            let sum = self.runs(voice, value)?;
            Some((value, Length(3 * voice.length - sum, self.divisions)))
        })
    }

    /// The lengths its voices have as read, the whole bar's rests and the
    /// voices with gaps left out.
    fn read(&self) -> impl Iterator<Item = (&Voice, Length)> {
        self.voices
            .iter()
            .filter(|v| !v.whole && v.forwards == 0)
            .map(|v| (v, self.length(v)))
    }
}

/// What is done to one voice of a bar.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    Triplets(&'static str),
    /// The gaps that spread it out under the long voice are taken out.
    Close,
    /// A whole bar's rest made as long as the bar.
    Rest(i64),
}

/// The bar's text with its voices changed: none where a step back is not
/// to the bar's start.
fn rewrite(text: &str, bar: &Bar, changes: &[(usize, Change)]) -> Option<String> {
    const RATIO: &str = "<time-modification><actual-notes>3</actual-notes>\
                         <normal-notes>2</normal-notes></time-modification>";
    let mut out = String::with_capacity(text.len() + 64 * changes.len());
    let mut copied = 0;
    for (v, voice) in bar.voices.iter().enumerate() {
        let change = changes.iter().find(|(i, _)| *i == v).map(|(_, c)| *c);
        let (mut saved, mut tripling) = (0, false);
        for item in &bar.items[voice.items.clone()] {
            out.push_str(&text[copied..item.span.start]);
            copied = item.span.end;
            let el = &text[item.span.clone()];
            let lasts = |el: &str, duration: i64| {
                let from = el.find("<duration>").map(|i| i + "<duration>".len());
                let to = from.and_then(|f| el[f..].find('<').map(|i| i + f));
                match (from, to) {
                    (Some(from), Some(to)) => {
                        Some(format!("{}{duration}{}", &el[..from], &el[to..]))
                    }
                    _ => None,
                }
            };
            match (change, item.kind) {
                (Some(Change::Close), Kind::Forward) => saved += item.duration,
                (Some(Change::Rest(to)), Kind::Note) if item.whole => {
                    saved += item.duration - to;
                    out.push_str(&lasts(el, to)?);
                }
                (Some(Change::Triplets(value)), Kind::Note) => {
                    // (a chord's notes go with the note they stand on)
                    if item.head {
                        tripling = item.plain == Some(value);
                    }
                    if !tripling || el.contains("<grace") {
                        out.push_str(el);
                        continue;
                    }
                    if item.duration % 3 != 0 {
                        return None;
                    }
                    let short = item.duration / 3 * 2;
                    if item.head {
                        saved += item.duration - short;
                    }
                    let mut note = lasts(el, short)?;
                    let after = note.find("</type>")? + "</type>".len();
                    let at = ["<stem", "<notehead", "<staff", "<beam", "<notations", "<lyric"]
                        .iter()
                        .filter_map(|tag| note[after..].find(tag))
                        .min()
                        .map_or(note.find("</note>")?, |i| after + i);
                    note.insert_str(at, RATIO);
                    out.push_str(&note);
                }
                _ => out.push_str(el),
            }
        }
        // (the step back that ends the voice, as much shorter as the voice)
        let Some(back) = bar.items.get(voice.items.end) else {
            continue;
        };
        out.push_str(&text[copied..back.span.start]);
        copied = back.span.end;
        let el = &text[back.span.clone()];
        if saved == 0 {
            out.push_str(el);
        } else if back.duration == voice.length + voice.forwards {
            out.push_str(&format!(
                "<backup><duration>{}</duration></backup>",
                back.duration - saved
            ));
        } else {
            return None;
        }
    }
    out.push_str(&text[copied..]);
    Some(out)
}

/// A part with every duration three times as fine, so that a third of any
/// of them is whole.
fn finer(part: &str) -> String {
    let mut out = String::with_capacity(part.len() + part.len() / 50);
    let mut rest = part;
    loop {
        let next = ["<duration>", "<divisions>"]
            .iter()
            .filter_map(|tag| rest.find(tag).map(|i| i + tag.len()))
            .min();
        let Some(from) = next else {
            break;
        };
        let to = rest[from..].find('<').map_or(rest.len(), |i| i + from);
        out.push_str(&rest[..from]);
        match rest[from..to].trim().parse::<i64>() {
            Ok(n) => out.push_str(&(3 * n).to_string()),
            Err(_) => out.push_str(&rest[from..to]),
        }
        rest = &rest[to..];
    }
    out.push_str(rest);
    out
}

/// The page with its unmarked triplets written as triplets.
pub fn triplets(musicxml: &str) -> String {
    // The parts' texts, and what lies between them.
    let mut spans = Vec::new();
    let mut at = 0;
    while let Some(i) = musicxml[at..].find("<part id=") {
        let from = at + i;
        let to = from + element_end(&musicxml[from..], "part");
        spans.push(from..to);
        at = to;
    }
    if spans.len() < 2 {
        return musicxml.to_string();
    }
    let mut texts: Vec<String> = spans.iter().map(|s| musicxml[s.clone()].to_string()).collect();
    let mut parts: Vec<Vec<Bar>> = texts.iter().map(|t| parse(t)).collect();

    // What each bar's voices are to become.
    let found = |parts: &[Vec<Bar>]| -> Vec<Vec<Vec<(usize, Change)>>> {
        let mut all: Vec<Vec<Vec<(usize, Change)>>> = parts
            .iter()
            .map(|bars| vec![Vec::new(); bars.len()])
            .collect();
        for (p, bars) in parts.iter().enumerate() {
            // (the length most of the other parts' voices have on this page)
            let mut often: HashMap<(i64, i64), usize> = HashMap::new();
            for (q, others) in parts.iter().enumerate() {
                for (_, length) in others.iter().flat_map(Bar::read).filter(|_| q != p) {
                    *often.entry(length.key()).or_default() += 1;
                }
            }
            // (none where two lengths are as common: the page does not say)
            let most = often.values().copied().max().unwrap_or(0);
            let mut commonest = often.iter().filter(|(_, n)| **n == most);
            let (Some((key, _)), None) = (commonest.next(), commonest.next()) else {
                continue;
            };
            let usual = Length(key.0, key.1);
            // (the long voices the other parts bore out, by their length)
            let mut borne: Vec<Length> = Vec::new();
            let mut alone: Vec<(usize, usize, &'static str, Length)> = Vec::new();
            for (b, bar) in bars.iter().enumerate() {
                for (v, voice) in bar.voices.iter().enumerate() {
                    let Some((value, short)) = bar.as_triplets(voice) else {
                        continue;
                    };
                    let long = bar.length(voice);
                    if short != usual {
                        continue;
                    }
                    let beside = || {
                        parts
                            .iter()
                            .enumerate()
                            .filter_map(|(q, others)| Some((q, others.get(b)?)))
                            .flat_map(|(q, other)| other.read().map(move |(w, l)| (q, other, w, l)))
                            .filter(|(q, _, w, _)| *q != p || !std::ptr::eq(*w, voice))
                    };
                    // (a voice read plainly that is as long says the bar is)
                    if beside().any(|(_, other, w, l)| l == long && other.as_triplets(w).is_none()) {
                        continue;
                    }
                    if beside().any(|(q, _, _, l)| q != p && l == short) {
                        all[p][b].push((v, Change::Triplets(value)));
                        borne.push(long);
                    } else if !beside().any(|(q, _, _, _)| q != p) {
                        alone.push((b, v, value, long));
                    }
                }
            }
            // (a bar where the other parts only rest goes by the bars where
            // they did not)
            for (b, v, value, long) in alone {
                if borne.contains(&long) {
                    all[p][b].push((v, Change::Triplets(value)));
                }
            }
            // (what was spread out or made as long as the long voice)
            for (b, bar) in bars.iter().enumerate() {
                let Some(long) = all[p][b]
                    .iter()
                    .map(|(v, _)| bar.length(&bar.voices[*v]))
                    .next()
                else {
                    continue;
                };
                let lengths = (usual.0 * bar.divisions, 3 * usual.1);
                for (v, voice) in bar.voices.iter().enumerate() {
                    if all[p][b].iter().any(|(i, _)| *i == v) {
                        continue;
                    }
                    if voice.whole && bar.length(voice) == long && lengths.0 % lengths.1 == 0 {
                        all[p][b].push((v, Change::Rest(lengths.0 / lengths.1)));
                    } else if voice.forwards > 0 && bar.length(voice) == usual {
                        all[p][b].push((v, Change::Close));
                    }
                }
            }
        }
        all
    };

    let mut changes = found(&parts);
    // A part whose thirds are not whole is written finer first.
    let mut again = false;
    for p in 0..parts.len() {
        let coarse = parts[p].iter().zip(&changes[p]).any(|(bar, of)| {
            of.iter().any(|(v, c)| {
                matches!(c, Change::Triplets(_))
                    && bar.items[bar.voices[*v].items.clone()]
                        .iter()
                        .any(|i| i.plain.is_some() && i.duration % 3 != 0)
            })
        });
        if coarse {
            texts[p] = finer(&texts[p]);
            again = true;
        }
    }
    if again {
        parts = texts.iter().map(|t| parse(t)).collect();
        changes = found(&parts);
    }

    let mut out = String::with_capacity(musicxml.len() + 1024);
    let mut copied = 0;
    for (p, span) in spans.iter().enumerate() {
        out.push_str(&musicxml[copied..span.start]);
        copied = span.end;
        let text = &texts[p];
        let mut at = 0;
        for (bar, of) in parts[p].iter().zip(&changes[p]) {
            out.push_str(&text[at..bar.span.start]);
            at = bar.span.end;
            let read = &text[bar.span.clone()];
            match (!of.is_empty()).then(|| rewrite(read, bar, of)).flatten() {
                Some(written) => out.push_str(&written),
                None => out.push_str(read),
            }
        }
        out.push_str(&text[at..]);
    }
    out.push_str(&musicxml[copied..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(value: &str, duration: i64, more: &str) -> String {
        format!(
            "<note><pitch><step>C</step><octave>4</octave></pitch><duration>{duration}</duration>\
             <voice>1</voice><type>{value}</type>{more}<staff>1</staff></note>"
        )
    }

    fn page(voice: &[String], piano: &[String], divisions: i64) -> String {
        let part = |id: &str, bars: &[String]| {
            let bars: String = bars
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    let said = if i == 0 {
                        format!("<attributes><divisions>{divisions}</divisions></attributes>")
                    } else {
                        String::new()
                    };
                    format!("<measure number=\"{}\">{said}{b}</measure>", i + 1)
                })
                .collect();
            format!("<part id=\"{id}\">{bars}</part>")
        };
        format!(
            "<score-partwise>{}{}</score-partwise>",
            part("P1", voice),
            part("P2", piano)
        )
    }

    fn lengths(musicxml: &str, part: usize) -> Vec<Vec<(i64, i64)>> {
        let from = musicxml.match_indices("<part id=").nth(part).unwrap().0;
        let text = &musicxml[from..from + element_end(&musicxml[from..], "part")];
        parse(text)
            .iter()
            .map(|bar| {
                bar.voices
                    .iter()
                    .map(|v| Length(v.length + v.forwards, bar.divisions).key())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn eighths_in_threes_that_overfill_the_bar_are_triplets() {
        // Three halves to the bar: the voice sings them, the piano has
        // eighteen eighths with no figure over them and a hand spread out
        // under them.
        let d = 2;
        let half = note("half", 2 * d, "");
        let eighths = note("eighth", d / 2, "").repeat(18);
        let spread = format!(
            "{}<forward><duration>{d}</duration></forward>",
            note("half", 2 * d, "")
        )
        .repeat(3);
        let piano = format!(
            "{eighths}<backup><duration>{}</duration></backup>{spread}",
            9 * d
        );
        let read = page(&[half.repeat(3), half.repeat(3)], &[piano.clone(), piano], d);
        let out = triplets(&read);
        // (in quarters: the piano's two voices are six each, as the voice's)
        assert_eq!(lengths(&out, 0), vec![vec![(6, 1)], vec![(6, 1)]]);
        assert_eq!(lengths(&out, 1), vec![vec![(6, 1), (6, 1)]; 2]);
        assert_eq!(out.matches("<time-modification>").count(), 36);
        assert!(out.contains("<type>eighth</type><time-modification>"));
        // (and once more changes nothing)
        assert_eq!(triplets(&out), out);
    }

    #[test]
    fn a_bar_the_other_parts_rest_in_goes_by_the_bars_they_sing() {
        let d = 6;
        let half = note("half", 2 * d, "");
        let rest = format!(
            "<note><rest measure=\"yes\" /><duration>{}</duration><voice>1</voice></note>",
            6 * d
        );
        let eighths = note("eighth", d / 2, "").repeat(18);
        // (the piano's other hand rests the whole bar, as long as it was read)
        let hand = format!(
            "{eighths}<backup><duration>{0}</duration></backup>\
             <note><rest measure=\"yes\" /><duration>{0}</duration><voice>5</voice></note>",
            9 * d
        );
        let read = page(&[rest, half.repeat(3)], &[hand, eighths], d);
        let out = triplets(&read);
        assert_eq!(lengths(&out, 1), vec![vec![(6, 1), (6, 1)], vec![(6, 1)]]);
    }

    #[test]
    fn eighths_that_fill_the_bar_stay_eighths() {
        // Three quarters to the bar and six eighths: the voice's bar is as
        // long, so nothing is a triplet, whatever a short voice beside says.
        let d = 2;
        let eighths = note("eighth", d / 2, "").repeat(6);
        let voice = format!("{}{}", note("half", 2 * d, ""), note("quarter", d, ""));
        let short = note("half", 2 * d, "");
        let read = page(
            &[voice.clone(), short, voice],
            &[eighths.clone(), eighths.clone(), eighths],
            d,
        );
        assert_eq!(triplets(&read), read);
    }

    #[test]
    fn a_part_alone_is_left_as_read() {
        let d = 2;
        let eighths = note("eighth", d / 2, "").repeat(18);
        let part = format!(
            "<score-partwise><part id=\"P1\"><measure number=\"1\">{eighths}</measure></part></score-partwise>"
        );
        assert_eq!(triplets(&part), part);
    }
}
