//! A page's bars lined up across its staves by where they are, not by count.
//!
//! homr reads a page staff by staff, and now and then splits one bar in two
//! on one staff, or misses a barline, or a bar: that staff then has another
//! number of bars than the others, and whoever lays the staves one over the
//! other by counting has it a bar out for the rest of the page. Here the
//! page is put right before it is handed back, line of music by line of
//! music: an empty bar too many goes, a bar that starts where the other
//! staves are still in the bar before is joined to that bar, and a staff a
//! bar short has rests to the end of its line, so its next line starts with
//! the others.
//!
//! This is Partsong's rule (`score.js` at 8ef749e: `alignBars`,
//! `alignBarsWholePage`, `alignSegment`, `barTolerance`, `carryMarks`;
//! Betwixt Limited, AGPL-3.0), written over the MusicXML itself rather than
//! over Partsong's score, since this crate has no score of its own.

/// One bar of one part, as its text and what the rule needs of it.
#[derive(Clone)]
struct Bar {
    /// `<measure ...>` to `</measure>`.
    text: String,
    new_system: bool,
    /// Notes and rests (grace notes left out): none is an empty bar.
    notes: usize,
    /// Its leftmost note on the page.
    x0: Option<f64>,
    /// Its rightmost.
    x1: Option<f64>,
    /// In quarter notes: how far its notes run, or the time signature's bar
    /// where it has none.
    length: f64,
    /// In divisions: where the last note written ends, and the furthest any
    /// note runs.
    cursor: f64,
    extent: f64,
    divisions: f64,
    staves: usize,
}

/// What a part carries from bar to bar.
struct Carried {
    divisions: f64,
    staves: usize,
    bar: f64,
}

fn value(text: &str, tag: &str) -> Option<f64> {
    let open = format!("<{tag}>");
    let from = text.find(&open)? + open.len();
    let to = from + text[from..].find('<')?;
    text[from..to].trim().parse().ok()
}

/// The element that starts `text`, through its closing tag.
fn element<'a>(text: &'a str, tag: &str) -> &'a str {
    let close = format!("</{tag}>");
    match text.find(&close) {
        Some(end) => &text[..end + close.len()],
        None => text,
    }
}

impl Bar {
    fn parse(text: &str, carried: &mut Carried) -> Bar {
        let (mut notes, mut x0, mut x1) = (0, None::<f64>, None::<f64>);
        let (mut cursor, mut extent, mut last) = (0.0f64, 0.0f64, 0.0f64);
        let mut at = 0;
        while let Some(i) = text[at..].find('<') {
            let rest = &text[at + i..];
            if rest.starts_with("<note>") || rest.starts_with("<note ") {
                let note = element(rest, "note");
                at += i + note.len();
                if note.contains("<grace") {
                    continue;
                }
                notes += 1;
                let duration = value(note, "duration").unwrap_or(0.0);
                if note.contains("<chord") {
                    extent = extent.max(last + duration);
                } else {
                    last = cursor;
                    cursor += duration;
                    extent = extent.max(cursor);
                }
                if let Some(x) = position(note) {
                    x0 = Some(x0.map_or(x, |was| was.min(x)));
                    x1 = Some(x1.map_or(x, |was| was.max(x)));
                }
            } else if rest.starts_with("<backup>") {
                let el = element(rest, "backup");
                cursor -= value(el, "duration").unwrap_or(0.0);
                at += i + el.len();
            } else if rest.starts_with("<forward>") {
                let el = element(rest, "forward");
                cursor += value(el, "duration").unwrap_or(0.0);
                extent = extent.max(cursor);
                at += i + el.len();
            } else if rest.starts_with("<attributes>") {
                let el = element(rest, "attributes");
                if let Some(d) = value(el, "divisions").filter(|d| *d > 0.0) {
                    carried.divisions = d;
                }
                if let Some(s) = value(el, "staves") {
                    carried.staves = carried.staves.max(s as usize);
                }
                if let (Some(beats), Some(kind)) = (value(el, "beats"), value(el, "beat-type")) {
                    if kind > 0.0 {
                        carried.bar = beats * 4.0 / kind;
                    }
                }
                at += i + el.len();
            } else {
                at += i + 1;
            }
        }
        Bar {
            text: text.to_string(),
            new_system: text.contains("<print new-system=\"yes\""),
            notes,
            x0,
            x1,
            length: if extent > 0.0 {
                extent / carried.divisions
            } else {
                carried.bar
            },
            cursor,
            extent,
            divisions: carried.divisions,
            staves: carried.staves,
        }
    }

    /// Where the bar's own text starts and ends inside its tags.
    fn inner(&self) -> std::ops::Range<usize> {
        let from = self.text.find('>').map_or(0, |i| i + 1);
        let to = self.text.rfind("</measure>").unwrap_or(self.text.len());
        from..to.max(from)
    }

    /// Put `what` first in the bar.
    fn lead(&mut self, what: &str) {
        let at = self.inner().start;
        self.text.insert_str(at, what);
    }

    /// Put `what` last in the bar.
    fn trail(&mut self, what: &str) {
        let at = self.inner().end;
        self.text.insert_str(at, what);
    }

    /// Take out every `tag` element that `wanted` says, in order.
    fn take(&mut self, tag: &str, wanted: fn(&str) -> bool) -> String {
        let (open, mut out, mut at) = (format!("<{tag}"), String::new(), 0);
        while let Some(i) = self.text[at..].find(&open) {
            let start = at + i;
            let el = element(&self.text[start..], tag).to_string();
            if wanted(&el) {
                self.text.replace_range(start..start + el.len(), "");
                out.push_str(&el);
                at = start;
            } else {
                at = start + el.len();
            }
        }
        out
    }

    fn mark_new_system(&mut self) {
        if !self.new_system {
            self.lead("<print new-system=\"yes\" />");
            self.new_system = true;
        }
    }

    /// `next` joined on: its notes follow this bar's.
    fn join(&mut self, next: &Bar) {
        let mut more = String::new();
        if self.cursor < self.extent {
            more.push_str(&format!(
                "<forward><duration>{}</duration></forward>",
                self.extent - self.cursor
            ));
        }
        let mut body = next.text[next.inner()].to_string();
        while let Some(i) = body.find("<print") {
            let end = body[i..].find("/>").map_or(body.len(), |e| i + e + 2);
            body.replace_range(i..end, "");
        }
        more.push_str(&body);
        self.trail(&more);
        self.cursor = self.extent + next.cursor;
        self.extent += next.extent;
        self.length += next.length;
        self.notes += next.notes;
    }

    /// The bar as two, the second from the first note at or right of `x` in
    /// each of its voices (a voice is what stands between two steps back,
    /// a piano's two staves two voices at least): none where no voice has
    /// a note before `x` and one at or after it. A voice wholly on one side
    /// stays there. The steps back are written again, each as long as the
    /// voice before it in its half.
    fn halves(&self, x: f64) -> Option<(Bar, Bar)> {
        let inner = self.inner();
        // (the voices: the text between the steps back)
        let mut voices: Vec<&str> = Vec::new();
        let mut at = inner.start;
        while let Some(i) = self.text[at..inner.end].find("<backup>") {
            voices.push(&self.text[at..at + i]);
            at += i + element(&self.text[at + i..], "backup").len();
        }
        voices.push(&self.text[at..inner.end]);
        // (how long a stretch of a voice is, in divisions)
        let long = |text: &str| {
            let (mut at, mut sum) = (0, 0.0);
            while let Some(i) = text[at..].find('<') {
                let rest = &text[at + i..];
                let (tag, counts) = if rest.starts_with("<note>") || rest.starts_with("<note ") {
                    let note = element(rest, "note");
                    ("note", !note.contains("<chord") && !note.contains("<grace"))
                } else if rest.starts_with("<forward>") {
                    ("forward", true)
                } else {
                    at += i + 1;
                    continue;
                };
                let el = element(rest, tag);
                if counts {
                    sum += value(el, "duration").unwrap_or(0.0);
                }
                at += i + el.len();
            }
            sum
        };
        let (mut first, mut second) = (Vec::new(), Vec::new());
        let mut cut_any = false;
        for voice in voices {
            let (mut at, mut seen, mut split) = (0, 0, None);
            while let Some(i) = voice[at..].find("<note") {
                let start = at + i;
                let note = element(&voice[start..], "note");
                let head = !note.contains("<chord") && !note.contains("<grace");
                if head && position(note).is_some_and(|p| p >= x) {
                    split = Some(start);
                    cut_any |= seen > 0;
                    break;
                }
                seen += usize::from(head);
                at = start + note.len();
            }
            let split = split.unwrap_or(voice.len());
            first.push(&voice[..split]);
            second.push(&voice[split..]);
        }
        if !cut_any {
            return None;
        }
        let written = |halves: &[&str]| {
            let mut text = String::new();
            let mut before: Option<f64> = None;
            for half in halves {
                let length = long(half);
                if let Some(back) = before.filter(|b| *b > 0.0 && length > 0.0) {
                    text.push_str(&format!("<backup><duration>{back}</duration></backup>"));
                    before = None;
                }
                text.push_str(half);
                if length > 0.0 {
                    before = Some(length);
                }
            }
            text
        };
        let mut carried = Carried {
            divisions: self.divisions,
            staves: self.staves,
            bar: self.length / 2.0,
        };
        let open = &self.text[..inner.start];
        let first = format!("{open}{}</measure>", written(&first));
        let second = format!("<measure number=\"0\">{}</measure>", written(&second));
        let a = Bar::parse(&first, &mut carried);
        let b = Bar::parse(&second, &mut carried);
        Some((a, b))
    }

    /// A bar of rest as long as `like`, for a part that has none here.
    fn rest(like: &Bar, of: &Bar) -> Bar {
        let duration = (like.length * of.divisions).round().max(1.0);
        let mut text = String::from("<measure number=\"0\">");
        for staff in 1..=of.staves.max(1) {
            if staff > 1 {
                text.push_str(&format!("<backup><duration>{duration}</duration></backup>"));
            }
            text.push_str(&format!(
                "<note><rest measure=\"yes\" /><duration>{duration}</duration><voice>{}</voice><staff>{staff}</staff></note>",
                4 * staff - 3
            ));
        }
        text.push_str("</measure>");
        Bar {
            text,
            new_system: false,
            notes: 0,
            x0: None,
            x1: None,
            length: like.length,
            cursor: duration,
            extent: duration,
            ..of.clone()
        }
    }
}

/// A note's `imgpos` x.
fn position(note: &str) -> Option<f64> {
    let from = note.find("<!-- imgpos:")? + "<!-- imgpos:".len();
    note[from..].split(',').next()?.trim().parse().ok()
}

/// A barline that ends a section: a backward repeat, or an ending's end.
fn ends(barline: &str) -> bool {
    barline.contains("direction=\"backward\"")
        || (barline.contains("<ending")
            && (barline.contains("type=\"stop\"") || barline.contains("type=\"discontinue\"")))
}

/// A barline that starts one: a forward repeat, or an ending's start.
fn starts(barline: &str) -> bool {
    !ends(barline)
        && (barline.contains("direction=\"forward\"")
            || (barline.contains("<ending") && barline.contains("type=\"start\"")))
}

fn any(_: &str) -> bool {
    true
}

/// A bar that goes leaves its marks: the ends of sections to the bar before
/// it, the starts and whatever it said of clef, key and time to the bar
/// after it (to the bar before, where none is after).
fn carry(bars: &mut [Bar], from: usize, before: Option<usize>, after: Option<usize>) {
    let ended = bars[from].take("barline", ends);
    let started = bars[from].take("barline", starts);
    let said = bars[from].take("attributes", any);
    if let Some(b) = before {
        bars[b].trail(&ended);
    }
    match (after, before) {
        (Some(a), _) => {
            bars[a].lead(&said);
            bars[a].trail(&started);
        }
        (None, Some(b)) => {
            bars[b].trail(&said);
            bars[b].trail(&started);
        }
        (None, None) => {}
    }
}

/// Empty bars dropped while the part has bars too many: reading artefacts,
/// as round a repeat's endings.
fn drop_empty(mut bars: Vec<Bar>, extra: &mut usize, lines: bool) -> Vec<Bar> {
    let mut gone = vec![false; bars.len()];
    for i in 0..bars.len() {
        if bars[i].notes > 0 || *extra == 0 {
            continue;
        }
        *extra -= 1;
        gone[i] = true;
        let before = (0..i).rev().find(|&k| bars[k].notes > 0);
        let sounding = (i + 1..bars.len()).find(|&k| bars[k].notes > 0);
        let after = if lines {
            sounding.or((i + 1 < bars.len()).then_some(i + 1))
        } else {
            sounding
        };
        carry(&mut bars, i, before, after);
        if let (true, true, Some(a)) = (lines, bars[i].new_system, after) {
            bars[a].mark_new_system();
        }
    }
    let mut keep = gone.iter();
    bars.retain(|_| !*keep.next().unwrap());
    bars
}

/// The bars of one line of music, part by part, with the bars too many
/// taken out and the parts too short filled. The count the line should have
/// is the commonest among the parts with notes here.
fn line(parts: Vec<Vec<Bar>>, tol: f64) -> Vec<Vec<Bar>> {
    let all: Vec<usize> = parts.iter().map(Vec::len).collect();
    if all.windows(2).all(|w| w[0] == w[1]) {
        return parts;
    }
    let sounding = |bars: &&Vec<Bar>| bars.iter().any(|b| b.notes > 0);
    let mut with_notes: Vec<&Vec<Bar>> = parts.iter().filter(sounding).collect();
    if with_notes.is_empty() {
        with_notes = parts.iter().collect();
    }
    let pool: Vec<usize> = with_notes.iter().map(|bars| bars.len()).collect();
    let filled: Vec<usize> = with_notes
        .iter()
        .map(|bars| bars.iter().filter(|b| b.notes > 0).count())
        .collect();
    let often = |list: &[usize], c: usize| list.iter().filter(|&&x| x == c).count();
    // A tie goes to the count more parts have, empty ones too, then to the
    // count of bars with notes in them, then to the first part.
    let mut order = pool.clone();
    order.sort_by(|&a, &b| {
        often(&pool, b)
            .cmp(&often(&pool, a))
            .then(often(&all, b).cmp(&often(&all, a)))
            .then(often(&filled, b).cmp(&often(&filled, a)))
    });
    let mut mode = order[0];
    // Two counts that nothing above tells apart (a voice and a piano, say):
    // Partsong takes the first part's. Where the part with fewer bars has
    // none at an end of the line, where the other has one, it lacks that
    // bar (a bar of rest not read) and the other has not one too many.
    let tied = |c: usize| {
        often(&pool, c) == often(&pool, mode)
            && often(&all, c) == often(&all, mode)
            && often(&filled, c) == often(&filled, mode)
    };
    if let Some(more) = pool.iter().copied().filter(|&c| c > mode && tied(c)).max() {
        let short = with_notes.iter().find(|bars| bars.len() == mode);
        let long = with_notes.iter().find(|bars| bars.len() == more);
        if let (Some(short), Some(long)) = (short, long) {
            if lacks_at_an_end(short, long, tol) {
                mode = more;
            }
        }
    }
    // The parts with the commonest count may each have missed a barline, at
    // different places: each then has a bar twice as long as the bars of a
    // part with more, none of which is long. The count with more is the
    // line's, and the long bars are cut where the others' barlines are.
    let unit = |bars: &[Bar]| {
        let mut l: Vec<f64> = bars.iter().filter(|b| b.notes > 0).map(|b| b.length).collect();
        l.sort_by(f64::total_cmp);
        l.get(l.len() / 2).copied()
    };
    let even = |bars: &&&Vec<Bar>| {
        unit(bars).is_some_and(|u| bars.iter().all(|b| b.notes == 0 || b.length <= u * 1.25))
    };
    let longer: Vec<&&Vec<Bar>> = with_notes.iter().filter(|b| b.len() > mode).collect();
    if let Some(long) = longer.iter().copied().filter(even).min_by_key(|b| b.len()) {
        let u = unit(long).unwrap_or(0.0);
        let doubled = |bars: &&&Vec<Bar>| bars.iter().any(|b| b.notes > 0 && b.length >= u * 1.75);
        let short: Vec<&&Vec<Bar>> = with_notes.iter().filter(|b| b.len() == mode).collect();
        if u > 0.0 && short.iter().all(doubled) {
            mode = long.len();
        }
    }
    let like: Vec<Bar> = with_notes
        .iter()
        .find(|bars| bars.len() == mode)
        .map(|bars| (*bars).clone())
        .unwrap_or_default();

    parts
        .iter()
        .map(|bars| {
            if bars.len() < mode {
                fill(cut(bars.clone(), &like, tol), &like)
            } else if bars.len() > mode {
                let mut extra = bars.len() - mode;
                let bars = drop_empty(bars.clone(), &mut extra, true);
                merge(bars, &like, extra, tol, true)
            } else {
                bars.clone()
            }
        })
        .collect()
}

/// Each of `short`'s bars on the bar of `long` that starts nearest it, in
/// order, no two on one: the index in `long` for each.
fn matched(short: &[Bar], long: &[Bar]) -> Vec<usize> {
    let (n, m) = (short.len(), long.len());
    let cost = |i: usize, j: usize| match (short[i].x0, long[j].x0) {
        (Some(a), Some(b)) => (a - b).abs(),
        _ => 0.0,
    };
    // best[i][j]: the first i bars placed among the first j
    let mut best = vec![vec![f64::INFINITY; m + 1]; n + 1];
    best[0].fill(0.0);
    for i in 1..=n {
        for j in i..=m {
            best[i][j] = best[i][j - 1].min(best[i - 1][j - 1] + cost(i - 1, j - 1));
        }
    }
    let mut out = vec![0; n];
    let (mut i, mut j) = (n, m);
    while i > 0 {
        if j > i && best[i][j] == best[i][j - 1] {
            j -= 1;
        } else {
            out[i - 1] = j - 1;
            i -= 1;
            j -= 1;
        }
    }
    out
}

/// Whether `short` has no bar where `long` starts or ends the line: its
/// bars sit on a run of `long`'s, and none of its notes is as far right as
/// the bars of `long` after that run.
fn lacks_at_an_end(short: &[Bar], long: &[Bar], tol: f64) -> bool {
    if short.is_empty() || short.len() >= long.len() || short.iter().any(|b| b.x0.is_none()) {
        return false;
    }
    let on = matched(short, long);
    if on.windows(2).any(|w| w[1] != w[0] + 1) {
        return false;
    }
    let after = long.get(on[on.len() - 1] + 1).and_then(|b| b.x0);
    match (after, short.iter().filter_map(|b| b.x1).fold(None, |a: Option<f64>, x| Some(a.map_or(x, |a| a.max(x))))) {
        (Some(next), Some(reach)) => reach < next - tol,
        (Some(_), None) => false,
        (None, _) => true,
    }
}

/// A part with bars too few on a line: a bar of its that runs on over a
/// place where `like` starts a bar the part has none for, and is long
/// enough for two, is cut there (a barline not read), each of its voices
/// at its first note that stands at or after the place.
fn cut(mut bars: Vec<Bar>, like: &[Bar], tol: f64) -> Vec<Bar> {
    let mut l: Vec<f64> = like.iter().filter(|b| b.notes > 0).map(|b| b.length).collect();
    l.sort_by(f64::total_cmp);
    let Some(unit) = l.get(l.len() / 2).copied() else {
        return bars;
    };
    while bars.len() < like.len() && !bars.is_empty() && bars.iter().all(|b| b.x0.is_some()) {
        let on = matched(&bars, like);
        let found = (0..bars.len()).find_map(|k| {
            let next = on.get(k + 1).copied().unwrap_or(like.len());
            let at = like.get(on[k] + 1).and_then(|b| b.x0)?;
            (next > on[k] + 1 && bars[k].length >= unit * 1.75)
                .then(|| bars[k].halves(at - tol))
                .flatten()
                .map(|halves| (k, halves))
        });
        let Some((k, (a, b))) = found else {
            break;
        };
        bars.splice(k..=k, [a, b]);
    }
    bars
}

/// A part with bars too few on a line gets rests where it has none, by
/// where its bars are on the page (Partsong puts them at the line's end),
/// so its later lines stay in step. Half the bars or fewer of a line of four or more is
/// likely not music at all (print showing through from the back, taken for
/// a staff): rests throughout, timed as the others.
fn fill(mut bars: Vec<Bar>, like: &[Bar]) -> Vec<Bar> {
    let (Some(first), Some(last)) = (bars.first().cloned(), bars.last().cloned()) else {
        return bars;
    };
    let none_kept = like.len() >= 4 && bars.len() * 2 <= like.len();
    if !none_kept {
        return placed(bars, like);
    }
    let mut filler: Vec<Bar> = like.iter().map(|l| Bar::rest(l, &last)).collect();
    let (mut ended, mut started, mut said) = (String::new(), String::new(), String::new());
    for bar in &mut bars {
        said.push_str(&bar.take("attributes", any));
        ended.push_str(&bar.take("barline", ends));
    }
    started.push_str(&bars[0].take("barline", starts));
    if first.new_system {
        filler[0].mark_new_system();
    }
    bars.clear();
    // (the line's first bar says the clef and key; its last ends the section)
    filler[0].lead(&said);
    filler[0].trail(&started);
    if let Some(bar) = filler.last_mut() {
        bar.trail(&ended);
    }
    bars.extend(filler);
    bars
}

/// The part's bars each where it is on the page among `like`'s, a bar of
/// rest wherever it has none.
fn placed(mut bars: Vec<Bar>, like: &[Bar]) -> Vec<Bar> {
    let on = matched(&bars, like);
    let of = bars[bars.len() - 1].clone();
    // what the line's first bar says goes first, what ends it last
    let (mut said, mut ended, mut first) = (String::new(), String::new(), false);
    if on[0] > 0 {
        said = bars[0].take("attributes", any);
        first = bars[0].new_system;
        while let Some(i) = bars[0].text.find("<print") {
            let end = bars[0].text[i..].find("/>").map_or(bars[0].text.len(), |e| i + e + 2);
            bars[0].text.replace_range(i..end, "");
        }
        bars[0].new_system = false;
    }
    if on[on.len() - 1] + 1 < like.len() {
        ended = bars.last_mut().unwrap().take("barline", ends);
    }
    let mut out: Vec<Bar> = Vec::with_capacity(like.len());
    let mut mine = bars.into_iter().zip(on).peekable();
    for (j, l) in like.iter().enumerate() {
        match mine.next_if(|(_, at)| *at == j) {
            Some((bar, _)) => out.push(bar),
            None => out.push(Bar::rest(l, &of)),
        }
    }
    out[0].lead(&said);
    if first {
        out[0].mark_new_system();
    }
    if let Some(bar) = out.last_mut() {
        bar.trail(&ended);
    }
    out
}

/// Bars too many joined to the bar before: one that starts on the same row
/// after it, but clearly before the next bar of the part gone by (`like`).
/// Within one line of music (`lines`), a bar past the last of `like` that
/// starts after the bar before is the end of that bar.
fn merge(bars: Vec<Bar>, like: &[Bar], mut extra: usize, tol: f64, lines: bool) -> Vec<Bar> {
    let mut out: Vec<Bar> = Vec::new();
    for bar in bars {
        let next = like.get(out.len()).and_then(|b| b.x0);
        let joins = match (out.last(), bar.x0) {
            (Some(prev), Some(x0)) if extra > 0 => match (prev.x0, next) {
                (Some(px0), Some(next)) => x0 > px0 && x0 < next - tol,
                (Some(px0), None) => lines && x0 > px0,
                _ => false,
            },
            _ => false,
        };
        if joins {
            extra -= 1;
            let mut bar = bar;
            let ended = bar.take("barline", ends);
            let started = bar.take("barline", starts);
            let prev = out.last_mut().unwrap();
            prev.join(&bar);
            prev.trail(&ended);
            prev.trail(&started);
        } else {
            out.push(bar);
        }
    }
    out
}

/// Where the parts do not mark the same lines of music: the whole page at
/// once, against the first part that has the commonest count.
fn whole(parts: Vec<Vec<Bar>>, tol: f64) -> Vec<Vec<Bar>> {
    let counts: Vec<usize> = parts.iter().map(Vec::len).collect();
    let often = |c: usize| counts.iter().filter(|&&x| x == c).count();
    let mut order = counts.clone();
    order.sort_by(|&a, &b| often(b).cmp(&often(a)));
    let mode = order[0];
    let like = parts.iter().find(|bars| bars.len() == mode).cloned().unwrap_or_default();
    parts
        .into_iter()
        .map(|bars| {
            if bars.len() <= mode {
                return bars;
            }
            let mut extra = bars.len() - mode;
            let bars = drop_empty(bars, &mut extra, false);
            merge(bars, &like, extra, tol, false)
        })
        .collect()
}

/// A page's reading with its bars lined up across the parts. A page whose
/// parts agree on how many bars they have is handed back as it is.
pub fn align(musicxml: &str) -> String {
    // each part's bars, and where they are in the text
    let mut parts: Vec<Vec<Bar>> = Vec::new();
    let mut spans: Vec<std::ops::Range<usize>> = Vec::new();
    let mut from = musicxml.find("</part-list>").unwrap_or(0);
    while let Some(i) = musicxml[from..].find("<part ") {
        let start = from + i;
        let end = musicxml[start..].find("</part>").map_or(musicxml.len(), |e| start + e);
        let mut carried = Carried {
            divisions: 1.0,
            staves: 1,
            bar: 4.0,
        };
        let (mut bars, mut span, mut at) = (Vec::new(), None::<std::ops::Range<usize>>, start);
        while let Some(m) = musicxml[at..end].find("<measure") {
            let m = at + m;
            let text = element(&musicxml[m..end], "measure");
            bars.push(Bar::parse(text, &mut carried));
            at = m + text.len();
            span = Some(span.map_or(m..at, |s| s.start..at));
        }
        if let Some(span) = span {
            parts.push(bars);
            spans.push(span);
        }
        from = end;
    }
    if parts.len() < 2 || parts.windows(2).all(|w| w[0].len() == w[1].len()) {
        return musicxml.to_string();
    }

    // 3% of the width the page's notes span
    let xs = || parts.iter().flatten().filter_map(|b| b.x0);
    let left = xs().fold(f64::INFINITY, f64::min);
    let right = musicxml
        .match_indices("<!-- imgpos:")
        .filter_map(|(i, _)| position(&musicxml[i..]))
        .fold(f64::NEG_INFINITY, f64::max);
    let tol = if right > left { (right - left) * 0.03 } else { 0.0 };

    let lines = |bars: &[Bar]| {
        let mut out: Vec<Vec<Bar>> = Vec::new();
        for (i, bar) in bars.iter().enumerate() {
            if i == 0 || bar.new_system {
                out.push(Vec::new());
            }
            out.last_mut().unwrap().push(bar.clone());
        }
        out
    };
    let split: Vec<Vec<Vec<Bar>>> = parts.iter().map(|bars| lines(bars)).collect();
    let n = split[0].len();
    let aligned: Vec<Vec<Bar>> = if n < 2 || split.iter().any(|s| s.len() != n) {
        whole(parts, tol)
    } else {
        let mut aligned = vec![Vec::new(); split.len()];
        for k in 0..n {
            let here = split.iter().map(|s| s[k].clone()).collect();
            for (j, bars) in line(here, tol).into_iter().enumerate() {
                aligned[j].extend(bars);
            }
        }
        aligned
    };

    let mut out = String::with_capacity(musicxml.len());
    let mut at = 0;
    for (bars, span) in aligned.iter().zip(&spans) {
        out.push_str(&musicxml[at..span.start]);
        for (i, bar) in bars.iter().enumerate() {
            out.push_str(&numbered(&bar.text, i + 1));
        }
        at = span.end;
    }
    out.push_str(&musicxml[at..]);
    out
}

/// The bar with its number set.
fn numbered(bar: &str, number: usize) -> String {
    let tag = bar.find('>').unwrap_or(0);
    let Some(from) = bar[..tag].find("number=\"").map(|i| i + "number=\"".len()) else {
        return bar.to_string();
    };
    let to = from + bar[from..].find('"').unwrap_or(0);
    format!("{}{number}{}", &bar[..from], &bar[to..])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar of quarter notes at the places `xs`; `first` starts a line.
    fn bar(xs: &[u32], first: bool) -> String {
        let mut out = String::from("<measure number=\"9\">");
        if first {
            out.push_str("<print new-system=\"yes\" />");
        }
        for x in xs {
            out.push_str(&format!(
                "<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><staff>1</staff><!-- imgpos: {x}, 100 --></note>"
            ));
        }
        out.push_str("</measure>");
        out
    }

    fn page(parts: &[Vec<String>]) -> String {
        let mut out = String::from("<score-partwise><part-list><score-part id=\"P1\"><part-name>Voice</part-name></score-part></part-list>");
        for (i, bars) in parts.iter().enumerate() {
            out.push_str(&format!("<part id=\"P{}\">", i + 1));
            out.push_str(&bars.concat());
            out.push_str("</part>");
        }
        out.push_str("</score-partwise>");
        out
    }

    fn counts(musicxml: &str) -> Vec<usize> {
        musicxml
            .split("<part ")
            .skip(1)
            .map(|p| p.matches("<measure").count())
            .collect()
    }

    /// Two lines of music, three bars each, as every part should have them.
    fn right() -> Vec<String> {
        vec![
            bar(&[100, 200], false),
            bar(&[400, 500], false),
            bar(&[700, 800], false),
            bar(&[100, 200], true),
            bar(&[400, 500], false),
            bar(&[700, 800], false),
        ]
    }

    #[test]
    fn a_page_whose_parts_agree_is_left_alone() {
        let given = page(&[right(), right(), right()]);
        assert_eq!(align(&given), given);
    }

    #[test]
    fn a_bar_split_in_two_is_joined_again() {
        // the second part's first bar was read as two: 100 | 200
        let mut split = right();
        split.splice(0..1, [bar(&[100], false), bar(&[200], false)]);
        let got = align(&page(&[right(), split, right()]));
        assert_eq!(counts(&got), [6, 6, 6]);
        let second = got.split("<part ").nth(2).unwrap();
        let first_bar = &second[..second.find("</measure>").unwrap()];
        assert_eq!(first_bar.matches("<note>").count(), 2, "{first_bar}");
        assert!(second.contains("number=\"6\"") && !second.contains("number=\"7\""));
    }

    #[test]
    fn parts_that_each_missed_a_barline_are_cut_where_the_others_have_it() {
        // two parts of three each read two of the first line's bars as one,
        // not the same two: the count most parts have is not the line's
        let mut early = right();
        early.splice(0..2, [bar(&[100, 200, 400, 500], false)]);
        let mut late = right();
        late.splice(1..3, [bar(&[400, 500, 700, 800], false)]);
        let got = align(&page(&[early, right(), late]));
        assert_eq!(counts(&got), [6, 6, 6]);
        for part in got.split("<part ").skip(1) {
            let notes: Vec<usize> = (part.split("<measure").skip(1))
                .map(|bar| bar.matches("<note>").count())
                .collect();
            assert_eq!(notes, [2; 6], "{part}");
        }
    }

    #[test]
    fn a_piano_that_missed_a_lines_barlines_is_cut_in_both_hands() {
        // (a piano read its first line as one bar: the right hand's six
        // quarters, a step back, the left hand's six)
        let hand = |staff: u32| -> String {
            [100, 200, 400, 500, 700, 800]
                .iter()
                .map(|x| {
                    format!(
                        "<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>{}</voice><staff>{staff}</staff><!-- imgpos: {x}, 100 --></note>",
                        4 * staff - 3
                    )
                })
                .collect()
        };
        let one = format!(
            "<measure number=\"1\"><attributes><staves>2</staves></attributes>{}<backup><duration>6</duration></backup>{}</measure>",
            hand(1),
            hand(2)
        );
        let mut piano = right();
        piano.splice(0..3, [one]);
        let got = align(&page(&[right(), right(), piano]));
        assert_eq!(counts(&got), [6, 6, 6]);
        let piano = got.split("<part ").nth(3).unwrap();
        for bar in piano.split("<measure").skip(1).take(3) {
            // (two notes a hand, the step back as long as the hand's bar)
            assert_eq!(bar.matches("<note>").count(), 4, "{bar}");
            assert_eq!(bar.matches("<staff>2</staff>").count(), 2, "{bar}");
            assert_eq!(
                bar.matches("<backup><duration>2</duration></backup>").count(),
                1,
                "{bar}"
            );
        }
    }

    #[test]
    fn a_part_a_bar_short_on_a_line_rests_to_its_end() {
        // the third part lacks the first line's last bar
        let mut short = right();
        short.remove(2);
        let got = align(&page(&[right(), right(), short]));
        assert_eq!(counts(&got), [6, 6, 6]);
        let third = got.split("<part ").nth(3).unwrap();
        let bars: Vec<&str> = third.split("<measure").skip(1).collect();
        assert!(bars[2].contains("<rest measure=\"yes\" />"), "{}", bars[2]);
        assert!(bars[2].contains("<duration>2</duration>"), "{}", bars[2]);
        // and its second line still starts where the others' does
        assert!(bars[3].contains("new-system"));
    }

    #[test]
    fn a_part_that_lacks_a_lines_first_bar_rests_there() {
        // a voice and a piano; the voice's rest in the second line's first
        // bar was not read, and its bars sit over the piano's later ones
        let mut voice = right();
        voice.remove(3);
        voice[3] = bar(&[400, 500], true);
        let got = align(&page(&[voice, right()]));
        assert_eq!(counts(&got), [6, 6]);
        let first = got.split("<part ").nth(1).unwrap();
        let bars: Vec<&str> = first.split("<measure").skip(1).collect();
        assert!(bars[3].contains("<rest measure=\"yes\" />"), "{}", bars[3]);
        assert!(bars[3].contains("new-system") && !bars[4].contains("new-system"));
        assert!(bars[4].contains("imgpos: 400"), "{}", bars[4]);
    }

    #[test]
    fn an_empty_bar_too_many_goes_and_its_repeat_stays() {
        let mut more = right();
        more.insert(
            2,
            "<measure number=\"3\"><barline location=\"right\"><repeat direction=\"backward\" /></barline></measure>".to_string(),
        );
        let got = align(&page(&[right(), more, right()]));
        assert_eq!(counts(&got), [6, 6, 6]);
        let second = got.split("<part ").nth(2).unwrap();
        let bars: Vec<&str> = second.split("<measure").skip(1).collect();
        assert!(bars[1].contains("direction=\"backward\""), "{}", bars[1]);
    }

    #[test]
    fn a_staff_that_is_hardly_there_rests_throughout_its_line() {
        // four bars a line, and one part with a single bar on the first
        let four = |first: bool| {
            vec![
                bar(&[100], first),
                bar(&[300], false),
                bar(&[500], false),
                bar(&[700], false),
            ]
        };
        let full: Vec<String> = [four(false), four(true)].concat();
        let ghost: Vec<String> = [vec![bar(&[100], false)], four(true)].concat();
        let got = align(&page(&[full.clone(), full, ghost]));
        assert_eq!(counts(&got), [8, 8, 8]);
        let third = got.split("<part ").nth(3).unwrap();
        let bars: Vec<&str> = third.split("<measure").skip(1).collect();
        assert!(bars[..4].iter().all(|b| b.contains("<rest measure=\"yes\" />")));
        assert!(bars[4].contains("<pitch>"));
    }
}
