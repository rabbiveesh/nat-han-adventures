//! Tap a tune in: type its pitches roughly, then tap its rhythm, and get MML.
//!
//! The pitches are typed as note names, each the nearest to the one before (so a tune is
//! mostly letters): `c d e f g`, `g a b > c` (`>`/`<`: the next note an octave up/down from
//! the nearest), `c'` / `c,` (the same, on one note), `o5 c` (that octave exactly), `c+`/`c#`
//! sharp, `c-` flat. A new line (or `/`) starts a phrase; `|` is ignored (for the eye); `;`
//! comments to the end of the line.
//!
//! Then a [`Take`] records the taps (press: a note starts, release: it stops), in seconds
//! from beat 1 of the take, against a click or a recording, and [`snap`] puts them on the
//! grid at a tempo: straight 8ths or 16ths, 8th triplets, or [`Grid::Auto`], straight or
//! triplet beat by beat, whichever fits that beat's taps. Swung 8ths are heard where the band
//! swings them (`swing`, as in a `.song`) and written straight. [`mml`] writes the notes in
//! whole bars, ready for a channel of a `.song`.
//!
//! The music editor's Tap view and the web tapper both run this.

use std::fmt;

/// A typed pitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pitch {
    /// MIDI note (60 = `o4 c`).
    pub note: u8,
    /// Which phrase (line) it's in, from 0.
    pub phrase: usize,
    /// Byte offset of its letter in the text.
    pub at: usize,
}

/// A typo in the pitches, at a byte offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PitchError {
    pub at: usize,
    pub msg: String,
}

impl fmt::Display for PitchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at character {})", self.msg, self.at + 1)
    }
}

const LOW: i32 = 12;
const HIGH: i32 = 119;

/// Parse typed pitches; the first note is the one nearest `start` (a MIDI note).
pub fn parse_pitches(text: &str, start: u8) -> Result<Vec<Pitch>, PitchError> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut prev = start as i32;
    let mut phrase = 0usize;
    let mut shift = 0i32; // octaves, from `>` `<`, for the next note
    let mut exact: Option<i32> = None; // `oN`, for the next note
    let mut in_phrase = false;
    let mut i = 0;
    let err = |at: usize, msg: String| PitchError { at, msg };
    while i < b.len() {
        let c = b[i] as char;
        match c {
            ';' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            '\n' | '/' => {
                if in_phrase {
                    phrase += 1;
                    in_phrase = false;
                }
            }
            ' ' | '\t' | '\r' | '|' | ',' | '\'' => {
                if c == ',' || c == '\'' {
                    return Err(err(i, format!("`{c}` goes right after a note")));
                }
            }
            '>' => shift += 1,
            '<' => shift -= 1,
            'o' | 'O' => {
                let s = i + 1;
                let mut e = s;
                while e < b.len() && b[e].is_ascii_digit() {
                    e += 1;
                }
                let o: i32 = text[s..e].parse().map_err(|_| err(i, "`o` wants an octave number, like o4".into()))?;
                if o > 8 {
                    return Err(err(i, format!("octave {o} is too high (o0..o8)")));
                }
                exact = Some(o);
                i = e;
                continue;
            }
            'a'..='g' | 'A'..='G' => {
                let at = i;
                let pc = match c.to_ascii_lowercase() {
                    'c' => 0,
                    'd' => 2,
                    'e' => 4,
                    'f' => 5,
                    'g' => 7,
                    'a' => 9,
                    _ => 11,
                };
                let mut acc = 0;
                let mut marks = 0;
                i += 1;
                while i < b.len() {
                    match b[i] {
                        b'#' | b'+' => acc += 1,
                        b'-' => acc -= 1,
                        b'\'' => marks += 1,
                        b',' => marks -= 1,
                        _ => break,
                    }
                    i += 1;
                }
                let pc = pc + acc;
                let note = match exact.take() {
                    Some(o) => (o + 1) * 12 + pc,
                    None => {
                        // The nearest to the one before (a tritone goes up).
                        let base = prev - (prev - pc).rem_euclid(12);
                        let up = base + 12;
                        let near = if prev - base < up - prev { base } else { up };
                        near + 12 * (shift + marks)
                    }
                };
                shift = 0;
                if !(LOW..=HIGH).contains(&note) {
                    return Err(err(at, "that note is out of range (o0 c .. o8 b)".into()));
                }
                out.push(Pitch { note: note as u8, phrase, at });
                prev = note;
                in_phrase = true;
                continue;
            }
            _ => return Err(err(i, format!("`{c}` isn't a note (a-g, # or -, ' or ,, > <, o4, new line for a phrase)"))),
        }
        i += 1;
    }
    Ok(out)
}

/// The first pitch of each phrase (indexes into the parsed pitches).
pub fn phrase_starts(pitches: &[Pitch]) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, p) in pitches.iter().enumerate() {
        if i == 0 || pitches[i - 1].phrase != p.phrase {
            out.push(i);
        }
    }
    out
}

/// One tap: press and release, seconds from beat 1 of the take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tap {
    pub on: f64,
    pub off: f64,
}

/// The taps of a take, and the key held now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Take {
    pub taps: Vec<Tap>,
    pub down: Option<f64>,
}

impl Take {
    /// A press at `t` (a press while held lets go first).
    pub fn press(&mut self, t: f64) {
        self.release(t);
        self.down = Some(t);
    }

    pub fn release(&mut self, t: f64) {
        if let Some(on) = self.down.take() {
            self.taps.push(Tap { on, off: t.max(on) });
        }
    }

    /// Keep the first `n` taps (to tap again from the `n`th note on).
    pub fn keep(&mut self, n: usize) {
        self.taps.truncate(n);
        self.down = None;
    }

    /// Where to start the click (seconds from beat 1) to tap again from tap `n`: a bar
    /// before the bar that tap was in (or the last tap kept), never before the start.
    pub fn resume_secs(&self, n: usize, bpm: f64, bar_beats: f64) -> f64 {
        let at = self.taps.get(n).or(n.checked_sub(1).and_then(|k| self.taps.get(k))).map_or(0.0, |t| t.on);
        let beat = at * bpm / 60.0;
        let bar = (beat / bar_beats).floor() - 1.0;
        (bar.max(0.0) * bar_beats * 60.0 / bpm).max(0.0)
    }
}

/// What the taps snap to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grid {
    Eighth,
    Sixteenth,
    Triplet,
    /// Straight 16ths or 8th triplets, beat by beat, whichever fits that beat's taps better.
    Auto,
}

impl Grid {
    pub const ALL: [Grid; 4] = [Grid::Auto, Grid::Eighth, Grid::Sixteenth, Grid::Triplet];

    pub fn label(self) -> &'static str {
        match self {
            Grid::Eighth => "8ths",
            Grid::Sixteenth => "16ths",
            Grid::Triplet => "triplets",
            Grid::Auto => "auto",
        }
    }

    pub fn parse(s: &str) -> Option<Grid> {
        Grid::ALL.into_iter().find(|g| g.label() == s || (s == "8" && *g == Grid::Eighth) || (s == "16" && *g == Grid::Sixteenth) || (s == "3" && *g == Grid::Triplet))
    }
}

/// How taps become notes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub bpm: f64,
    /// The song's swing (0: straight; 1/3: triplet swing): where an off-beat 8th is heard.
    pub swing: f64,
    pub grid: Grid,
    /// Each note held to the next (unless let go a beat or more before it).
    pub legato: bool,
    /// Seconds taken off every tap (taps come late by about the reaction to the sound).
    pub latency: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { bpm: 120.0, swing: 0.0, grid: Grid::Auto, legato: false, latency: 0.0 }
    }
}

/// A note, on the grid: beats from beat 1 of the take, as written (straight 8ths).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snapped {
    pub start: f64,
    pub dur: f64,
    pub note: u8,
    /// Its beat went triplet.
    pub triplet: bool,
}

impl Snapped {
    pub fn end(&self) -> f64 {
        self.start + self.dur
    }
}

const EPS: f64 = 1e-6;

/// A beat's grid: (where it's heard, where it's written) in the beat, from 0.
fn slots(grid: Grid, swing: f64) -> Vec<(f64, f64)> {
    let q = 0.5 + swing.clamp(0.0, 0.9) * 0.5;
    match grid {
        Grid::Eighth => vec![(0.0, 0.0), (q, 0.5), (1.0, 1.0)],
        Grid::Sixteenth | Grid::Auto => vec![(0.0, 0.0), (0.25, 0.25), (q, 0.5), (0.75f64.max(q + 0.05).min(0.95), 0.75), (1.0, 1.0)],
        Grid::Triplet => vec![(0.0, 0.0), (1.0 / 3.0, 1.0 / 3.0), (2.0 / 3.0, 2.0 / 3.0), (1.0, 1.0)],
    }
}

/// `b` (heard, beats) snapped on `grid`: (written, error).
fn snap_on(b: f64, grid: Grid, swing: f64) -> (f64, f64) {
    let k = b.floor();
    let f = b - k;
    slots(grid, swing).into_iter().map(|(h, w)| (k + w, (f - h).abs())).min_by(|a, b| a.1.total_cmp(&b.1)).expect("slots")
}

/// The written slot after `x` on `grid`.
fn next_slot(x: f64, grid: Grid) -> f64 {
    let step = match grid {
        Grid::Eighth => 0.5,
        Grid::Triplet => 1.0 / 3.0,
        _ => 0.25,
    };
    ((x + EPS) / step).floor() * step + step
}

/// How much better a triplet beat must fit (beats of error, summed over the beat's taps)
/// before auto calls it triplet: straight is the default.
const TRIPLET_MARGIN: f64 = 0.04;

/// The taps as notes: the `i`th tap plays the `i`th pitch (taps past the pitches repeat the
/// last, or middle C if there are none).
pub fn snap(taps: &[Tap], pitches: &[Pitch], s: &Settings) -> Vec<Snapped> {
    let bps = s.bpm.max(1.0) / 60.0;
    let beat = |t: f64| ((t - s.latency) * bps).max(0.0);
    let ons: Vec<f64> = taps.iter().map(|t| beat(t.on)).collect();
    // Each beat's grid: an onset belongs to the beat it's nearest the start of.
    let owner = |b: f64| (b + 0.125).floor();
    let beat_grid = |k: f64| -> Grid {
        match s.grid {
            Grid::Auto => {
                let mine: Vec<f64> = ons.iter().copied().filter(|b| owner(*b) == k).collect();
                let err = |g| mine.iter().map(|b| snap_on(*b, g, s.swing).1).sum::<f64>();
                if mine.len() >= 2 && err(Grid::Triplet) + TRIPLET_MARGIN < err(Grid::Sixteenth) { Grid::Triplet } else { Grid::Sixteenth }
            }
            g => g,
        }
    };
    let mut out: Vec<Snapped> = Vec::with_capacity(taps.len());
    for (i, t) in taps.iter().enumerate() {
        let b = ons[i];
        let g = beat_grid(owner(b));
        let mut start = snap_on(b, g, s.swing).0;
        if let Some(p) = out.last()
            && start <= p.start + EPS
        {
            start = next_slot(p.start, g);
        }
        let off = beat(t.off);
        let og = beat_grid(owner(off));
        let mut end = snap_on(off, og, s.swing).0;
        if end <= start + EPS {
            end = next_slot(start, g);
        }
        let note = pitches.get(i).or(pitches.last()).map_or(60, |p| p.note);
        out.push(Snapped { start, dur: end - start, note, triplet: g == Grid::Triplet });
    }
    // Never overlapping; legato: held to the next unless let go a beat or more before it.
    for i in 1..out.len() {
        let next = out[i].start;
        let p = &mut out[i - 1];
        if p.end() > next + EPS || (s.legato && next - p.end() < 1.0 - EPS) {
            p.dur = next - p.start;
        }
    }
    out
}

/// Length tokens, longest first: (beats, MML length).
const LENGTHS: [(f64, &str); 14] = [
    (4.0, "1"),
    (3.0, "2."),
    (2.0, "2"),
    (1.5, "4."),
    (4.0 / 3.0, "3"),
    (1.0, "4"),
    (0.75, "8."),
    (2.0 / 3.0, "6"),
    (0.5, "8"),
    (1.0 / 3.0, "12"),
    (0.25, "16"),
    (1.0 / 6.0, "24"),
    (0.125, "32"),
    (1.0 / 12.0, "48"),
];

/// `d` beats as length tokens to tie, longest first (straight lengths only, if `d` is a
/// whole number of 32nds).
fn lengths(d: f64) -> Vec<&'static str> {
    let straight = ((d * 8.0).round() - d * 8.0).abs() < 1e-6;
    let mut out = Vec::new();
    let mut rem = d;
    while rem > EPS && out.len() < 32 {
        match LENGTHS.iter().filter(|(b, _)| !straight || ((b * 8.0).round() - b * 8.0).abs() < 1e-6).find(|(b, _)| *b <= rem + EPS) {
            Some((b, t)) => {
                out.push(*t);
                rem -= b;
            }
            None => break,
        }
    }
    out
}

const NAMES: [&str; 12] = ["c", "c+", "d", "e-", "e", "f", "f+", "g", "g+", "a", "b-", "b"];

/// The notes as MML in whole bars of `bar_beats` (at least `min_bars`), four bars a line.
pub fn mml(notes: &[Snapped], bar_beats: f64, min_bars: usize) -> String {
    let end = notes.iter().map(Snapped::end).fold(0.0, f64::max);
    let bars = ((end / bar_beats - EPS).ceil().max(0.0) as usize).max(min_bars).max(1);
    let mut out: Vec<Vec<String>> = vec![Vec::new(); bars];
    let mut octave = i32::MIN;
    let mut k = 0;
    for (b, bar) in out.iter_mut().enumerate() {
        let (t0, t1) = (b as f64 * bar_beats, (b + 1) as f64 * bar_beats);
        let mut t = t0;
        while k < notes.len() && notes[k].end() <= t0 + EPS {
            k += 1;
        }
        let mut i = k;
        while let Some(n) = notes.get(i).filter(|n| n.start < t1 - EPS) {
            if n.start > t + EPS {
                bar.extend(lengths(n.start - t).into_iter().map(|l| format!("r{l}")));
                t = n.start;
            }
            let oct = n.note as i32 / 12 - 1;
            if oct != octave || (t == t0 && n.start >= t0 - EPS) {
                bar.push(format!("o{oct}"));
                octave = oct;
            }
            let seg_end = n.end().min(t1);
            let name = NAMES[(n.note % 12) as usize];
            let mut tok = lengths(seg_end - t).iter().map(|l| format!("{name}{l}")).collect::<Vec<_>>().join("&");
            if seg_end < n.end() - EPS {
                tok.push('&');
            }
            bar.push(tok);
            t = seg_end;
            i += 1;
        }
        if t < t1 - EPS {
            bar.extend(lengths(t1 - t).into_iter().map(|l| format!("r{l}")));
        }
        bar.push("|".into());
    }
    out.chunks(4).map(|c| c.iter().map(|b| b.join(" ")).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
}

/// A count-in and click for `bars` bars of `bar_beats` (noise MML: a kick on ONE, hats).
pub fn click_mml(bars: usize, bar_beats: f64) -> String {
    let beats = bar_beats.round().max(1.0) as usize;
    let bar = std::iter::once("k4").chain(std::iter::repeat_n("h4", beats - 1)).collect::<Vec<_>>().join(" ");
    (0..bars).map(|_| format!("{bar} |")).collect::<Vec<_>>().join(" ")
}

/// A `.song` to hear a take by: the notes on pulse 1 (`mml`'s), and a click on the noise
/// channel if `click`, as long as the notes (at least a bar).
pub fn preview_song(notes: &[Snapped], bpm: f64, swing: f64, bar_beats: f64, click: bool) -> String {
    let lead = mml(notes, bar_beats, 1);
    let end = notes.iter().map(Snapped::end).fold(0.0, f64::max);
    let bars = ((end / bar_beats - EPS).ceil().max(0.0) as usize).max(1);
    let noise = if click { format!("v9 {}", click_mml(bars, bar_beats)) } else { String::new() };
    format!(
        "[song]\ntitle = Tapped\nbpm = {}\nswing = {}\nloop = no\nmeter = {}/4\n[pulse1]\nv13 @1 {lead}\n[noise]\n{noise}\n",
        bpm.clamp(20.0, 400.0),
        swing.clamp(0.0, 0.9),
        bar_beats.round().max(1.0)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(text: &str) -> Vec<u8> {
        parse_pitches(text, 60).unwrap().iter().map(|p| p.note).collect()
    }

    #[test]
    fn pitches_go_to_the_nearest() {
        assert_eq!(notes("c d e f g a b c"), [60, 62, 64, 65, 67, 69, 71, 72]);
        assert_eq!(notes("c b a"), [60, 59, 57]);
        assert_eq!(notes("c g"), [60, 55], "a fifth up is a fourth down");
        assert_eq!(notes("c f+"), [60, 66], "a tritone goes up");
        assert_eq!(notes("c >g"), [60, 67]);
        assert_eq!(notes("c g'"), [60, 67]);
        assert_eq!(notes("c c, c''"), [60, 48, 72]);
        assert_eq!(notes("o5 e- d c#"), [75, 74, 73]);
        assert_eq!(notes("cdefg"), [60, 62, 64, 65, 67], "no spaces needed");
        assert_eq!(notes("C E G ; a comment\n"), [60, 64, 67]);
    }

    #[test]
    fn lines_are_phrases() {
        let p = parse_pitches("c d e\n\n| f g |\n/ a", 60).unwrap();
        assert_eq!(p.iter().map(|p| p.phrase).collect::<Vec<_>>(), [0, 0, 0, 1, 1, 2]);
        assert_eq!(phrase_starts(&p), [0, 3, 5]);
        assert_eq!(p[3].at, 9);
    }

    #[test]
    fn typos_say_where() {
        let e = parse_pitches("c d x", 60).unwrap_err();
        assert_eq!(e.at, 4);
        assert!(parse_pitches("c , d", 60).is_err());
        assert!(parse_pitches("o9 c", 60).is_err());
    }

    fn taps(beats: &[(f64, f64)], bpm: f64) -> Vec<Tap> {
        beats.iter().map(|&(a, b)| Tap { on: a * 60.0 / bpm, off: b * 60.0 / bpm }).collect()
    }

    fn starts(n: &[Snapped]) -> Vec<f64> {
        n.iter().map(|n| (n.start * 1000.0).round() / 1000.0).collect()
    }

    #[test]
    fn sloppy_taps_snap() {
        let p = parse_pitches("c d e f", 60).unwrap();
        let t = taps(&[(0.04, 0.4), (0.97, 1.3), (1.55, 1.9), (2.02, 3.8)], 120.0);
        let n = snap(&t, &p, &Settings { grid: Grid::Eighth, ..Settings::default() });
        assert_eq!(starts(&n), [0.0, 1.0, 1.5, 2.0]);
        assert_eq!(n.iter().map(|n| n.dur).collect::<Vec<_>>(), [0.5, 0.5, 0.5, 2.0]);
        assert_eq!(n.iter().map(|n| n.note).collect::<Vec<_>>(), [60, 62, 64, 65]);
    }

    #[test]
    fn swung_eighths_are_written_straight() {
        let p = parse_pitches("c d e f", 60).unwrap();
        // Heard on the triplet's third (swing 1/3).
        let t = taps(&[(0.0, 0.5), (0.68, 0.95), (1.0, 1.5), (1.65, 1.95)], 160.0);
        let s = Settings { bpm: 160.0, swing: 1.0 / 3.0, grid: Grid::Auto, ..Settings::default() };
        let n = snap(&t, &p, &s);
        assert_eq!(starts(&n), [0.0, 0.5, 1.0, 1.5]);
        assert!(n.iter().all(|n| !n.triplet));
    }

    #[test]
    fn auto_hears_triplets_beat_by_beat() {
        let p = parse_pitches("c d e f g a b", 60).unwrap();
        // A triplet on beat 1, straight 8ths on beat 2, 16ths on beat 3.
        let t = taps(&[(0.0, 0.3), (0.35, 0.6), (0.65, 0.9), (1.02, 1.4), (1.5, 1.9), (2.0, 2.2), (2.27, 2.45)], 120.0);
        let n = snap(&t, &p, &Settings::default());
        assert_eq!(starts(&n), [0.0, 0.333, 0.667, 1.0, 1.5, 2.0, 2.25]);
        assert_eq!(n.iter().map(|n| n.triplet).collect::<Vec<_>>(), [true, true, true, false, false, false, false]);
        let m = mml(&n, 4.0, 1);
        assert_eq!(m, "o4 c12 d12 e12 f8 g8 a16 b16 r4. |");
        assert!(crate::mml::parse(&m, crate::mml::Channel::Melodic).is_ok());
    }

    #[test]
    fn legato_and_collisions() {
        let p = parse_pitches("c d e", 60).unwrap();
        let t = taps(&[(0.0, 0.1), (0.05, 0.2), (1.5, 1.7), (3.5, 3.6)], 120.0);
        let n = snap(&t, &p, &Settings { grid: Grid::Eighth, legato: true, ..Settings::default() });
        assert_eq!(starts(&n), [0.0, 0.5, 1.5, 3.5], "two taps on one slot: the second moves on");
        assert_eq!(n[0].dur, 0.5);
        assert_eq!(n[1].dur, 1.0, "held to the next");
        assert_eq!(n[2].dur, 0.5, "let go a beat or more before the next: not held");
    }

    #[test]
    fn mml_ties_over_bar_lines() {
        let n = [Snapped { start: 3.0, dur: 2.5, note: 72, triplet: false }, Snapped { start: 6.0, dur: 0.5, note: 59, triplet: false }];
        let m = mml(&n, 4.0, 3);
        assert_eq!(m, "r2. o5 c4& | c4. r8 o3 b8 r4. | r1 |");
        let t = crate::mml::parse(&m, crate::mml::Channel::Melodic).unwrap();
        assert_eq!(t.length, 12.0);
    }

    #[test]
    fn a_take_records_and_redoes() {
        let mut k = Take::default();
        k.press(0.0);
        k.release(0.2);
        k.press(1.0);
        k.press(2.0); // pressed again while held
        k.release(2.5);
        assert_eq!(k.taps.len(), 3);
        assert_eq!(k.taps[1], Tap { on: 1.0, off: 2.0 });
        // At 120 in 4/4 a bar is 2 s: redo from the third tap (bar 2) starts at bar 1.
        assert_eq!(k.resume_secs(2, 120.0, 4.0), 0.0);
        k.keep(1);
        assert_eq!(k.taps.len(), 1);
        k.taps.push(Tap { on: 9.0, off: 9.1 });
        assert_eq!(k.resume_secs(1, 120.0, 4.0), 6.0);
    }

    #[test]
    fn a_take_previews_as_a_song() {
        let n = [Snapped { start: 1.0, dur: 4.0, note: 67, triplet: false }];
        let s = crate::live::SongFile::parse(&preview_song(&n, 120.0, 0.33, 3.0, true)).unwrap();
        assert_eq!((s.bars(), s.bar_beats()), (2, 3.0));
        assert!(!s.tracks[3].events.is_empty());
    }

    #[test]
    fn the_click_is_whole_bars() {
        let c = click_mml(2, 3.0);
        assert_eq!(c, "k4 h4 h4 | k4 h4 h4 |");
        assert!(crate::mml::parse(&c, crate::mml::Channel::Drums).is_ok());
    }
}
