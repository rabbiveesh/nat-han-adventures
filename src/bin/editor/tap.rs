//! The Tap view's state and logic: type a tune's pitches roughly, tap its rhythm (Space, or
//! the pad: press starts a note, release ends it) against a click or a recording, and write
//! the snapped notes into a channel at a bar. The parsing and snapping are bandstand's
//! [`tap`] (the web tapper runs the same code).
//!
//! A take's time is seconds from beat 1 of its bar 1, which lands on song bar [`TapUi::bar`];
//! the click plays from bar 1 (a bar to count in, and pickups land in it). A recording plays
//! with beat 1 at [`TapUi::beat1`] seconds into it. Taping again from a phrase keeps the taps
//! before it and starts the sound a bar before where that phrase was.

use std::path::Path;

use nat_han_adventures::audio::Frame;
use nat_han_adventures::audio::live::SongFile;
use nat_han_adventures::audio::synth::{self, Rendered};
use nat_han_adventures::audio::tap::{self, Grid, Pitch, PitchError, Settings, Snapped, Take};

use crate::app::Editor;
use crate::model::{EPS, Note, Sound};

/// What the take is tapped against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Against {
    Click,
    Recording,
}

/// A loaded recording, stereo.
#[derive(Debug, Clone)]
pub struct Recording {
    pub name: String,
    pub rate: u32,
    pub frames: Vec<Frame>,
}

/// A take in progress.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Running {
    /// The editor's clock when the take's time was `from`.
    pub t0: f64,
    pub from: f64,
    /// Stop then (take time): two bars after every note is tapped.
    pub end_at: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct TapUi {
    pub pitches: String,
    pub settings: Settings,
    /// The channel written to, and the song bar the take's bar 1 lands on (from 0).
    pub ch: usize,
    pub bar: usize,
    pub against: Against,
    pub rec_path: String,
    pub rec: Option<Recording>,
    /// Seconds into the recording of beat 1 of the take's bar 1.
    pub beat1: f64,
    /// The click over the recording too.
    pub click_over: bool,
    /// Hear the take with the click.
    pub hear_click: bool,
    pub take: Take,
    pub running: Option<Running>,
    /// The song the tempo and swing were taken from.
    pub synced: Option<String>,
    /// The example take is showing (at its own tempo, till a take of your own).
    pub example: bool,
}

impl Default for TapUi {
    fn default() -> Self {
        TapUi {
            pitches: "c e f g\n<c e f g\n<c e f g e c e d".into(),
            settings: Settings { bpm: 120.0, swing: 1.0 / 3.0, legato: true, ..Settings::default() },
            ch: 0,
            bar: 0,
            against: Against::Click,
            rec_path: String::new(),
            rec: None,
            beat1: 0.0,
            click_over: true,
            hear_click: true,
            // When the Saints, tapped a little loosely at 120 (bar 1 counts in).
            take: Take { taps: EXAMPLE.iter().map(|&(a, b)| tap::Tap { on: a * 0.5, off: b * 0.5 }).collect(), down: None },
            running: None,
            synced: None,
            example: true,
        }
    }
}

/// The example take's taps, in beats at 120.
const EXAMPLE: [(f64, f64); 16] = [
    (1.03, 1.8),
    (2.06, 2.85),
    (2.98, 3.7),
    (4.02, 7.6),
    (9.05, 9.8),
    (10.02, 10.9),
    (11.07, 11.8),
    (12.0, 15.5),
    (17.04, 17.85),
    (18.0, 18.8),
    (19.06, 19.9),
    (20.0, 21.6),
    (22.05, 23.7),
    (24.03, 25.7),
    (26.0, 27.6),
    (28.02, 31.4),
];

/// The click and recordings play at this rate.
const RATE: u32 = 24_000;

impl TapUi {
    /// The note the first pitch is nearest: middle C, the bass an octave down.
    pub fn start_note(&self) -> u8 {
        if self.ch == 2 { 48 } else { 60 }
    }

    pub fn pitches(&self) -> Result<Vec<Pitch>, PitchError> {
        tap::parse_pitches(&self.pitches, self.start_note())
    }

    pub fn notes(&self, pitches: &[Pitch]) -> Vec<Snapped> {
        tap::snap(&self.take.taps, pitches, &self.settings)
    }

    fn spb(&self) -> f64 {
        60.0 / self.settings.bpm.max(1.0)
    }

    /// The take's time at the editor's clock `now`.
    pub fn time(&self, now: f64) -> Option<f64> {
        self.running.map(|r| now - r.t0 + r.from)
    }
}

/// A click from take time `from` for `secs`, accented on ONE.
fn click(from: f64, secs: f64, spb: f64, bar_beats: f64) -> Vec<Frame> {
    let n = (secs * RATE as f64) as usize;
    let mut out = vec![Frame::ZERO; n];
    add_click(&mut out, from, spb, bar_beats, 0.5);
    out
}

fn add_click(out: &mut [Frame], from: f64, spb: f64, bar_beats: f64, gain: f32) {
    let secs = out.len() as f64 / RATE as f64;
    let mut beat = (from / spb - 1e-9).ceil().max(0.0) as i64;
    let per_bar = bar_beats.round().max(1.0) as i64;
    let blip = (0.05 * RATE as f64) as usize;
    loop {
        let t = beat as f64 * spb - from;
        if t >= secs {
            break;
        }
        let (hz, amp) = if beat % per_bar == 0 { (1760.0, 1.0) } else { (1175.0, 0.6) };
        let start = (t * RATE as f64) as usize;
        for k in 0..blip.min(out.len().saturating_sub(start)) {
            let s = k as f32 / RATE as f32;
            let v = (s * hz * std::f32::consts::TAU).sin() * (-s * 80.0).exp() * amp * gain;
            out[start + k].left += v;
            out[start + k].right += v;
        }
        beat += 1;
    }
}

/// A WAV file (PCM 8/16/24/32-bit or 32-bit float), as stereo at [`RATE`].
pub fn read_wav(path: &Path) -> Result<Recording, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bad = || format!("{}: not a WAV file this can read (PCM or float)", path.display());
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad());
    }
    let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let (mut fmt, mut data) = (None, None);
    let mut i = 12;
    while i + 8 <= bytes.len() {
        let len = u32_at(i + 4) as usize;
        let body = i + 8;
        match &bytes[i..i + 4] {
            b"fmt " if body + 16 <= bytes.len() => {
                // (0xFFFE, extensible: the format is the sub-format's first two bytes.)
                let f = u16_at(body);
                let f = if f == 0xFFFE && len >= 26 && body + 26 <= bytes.len() { u16_at(body + 24) } else { f };
                fmt = Some((f, u16_at(body + 2) as usize, u32_at(body + 4), u16_at(body + 14) as usize));
            }
            b"data" => data = Some(&bytes[body..(body + len).min(bytes.len())]),
            _ => {}
        }
        i = body + len + (len & 1);
    }
    let ((format, channels, rate, bits), data) = (fmt.ok_or_else(bad)?, data.ok_or_else(bad)?);
    let float = format == 3;
    if channels == 0 || !(format == 1 || format == 3) || ![8, 16, 24, 32].contains(&bits) || (float && bits != 32) {
        return Err(bad());
    }
    let width = bits / 8;
    let sample = |b: &[u8]| -> f32 {
        match (float, width) {
            (true, 4) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            (_, 1) => (b[0] as f32 - 128.0) / 128.0,
            (_, 2) => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
            (_, 3) => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
            _ => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
        }
    };
    let frame = width * channels;
    let src: Vec<Frame> = data
        .chunks_exact(frame)
        .map(|f| {
            let l = sample(&f[..width]);
            let r = if channels > 1 { sample(&f[width..2 * width]) } else { l };
            Frame { left: l, right: r }
        })
        .collect();
    // Linear resampling to RATE.
    let n = (src.len() as f64 * RATE as f64 / rate.max(1) as f64) as usize;
    let step = rate as f64 / RATE as f64;
    let frames = (0..n)
        .map(|k| {
            let x = k as f64 * step;
            let i = x as usize;
            let f = (x - i as f64) as f32;
            let a = src[i.min(src.len() - 1)];
            let b = src[(i + 1).min(src.len() - 1)];
            Frame { left: a.left + (b.left - a.left) * f, right: a.right + (b.right - a.right) * f }
        })
        .collect();
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    Ok(Recording { name, rate: RATE, frames })
}

impl Editor {
    /// Take the tempo and swing from the song, once per song opened.
    pub fn tap_sync(&mut self) {
        if self.tap.example || self.tap.synced.as_deref() == Some(&self.doc.stem) {
            return;
        }
        if let Some((bpm, swing)) = self.song().map(|s| (s.bpm as f64, s.swing as f64)) {
            self.tap.settings.bpm = bpm;
            self.tap.settings.swing = swing;
            self.tap.synced = Some(self.doc.stem.clone());
        }
    }

    /// Start a take from take time `from` (s): the music stops, the click or recording plays.
    pub fn tap_start(&mut self, from: f64) {
        if let Err(e) = self.tap.pitches() {
            self.complain(format!("fix the notes first: {e}"));
            return;
        }
        if self.tap.against == Against::Recording && self.tap.rec.is_none() {
            self.complain("load a recording first (or tap against the click)");
            return;
        }
        if self.tap.example {
            self.tap.example = false;
            self.tap_sync();
        }
        self.player.stop();
        let spb = self.tap.spb();
        let bb = self.bar_beats();
        let left = self.tap.pitches().map_or(0, |p| p.len()).saturating_sub(self.tap.take.taps.len());
        let secs = (left as f64 * 2.0 * spb + 4.0 * bb * spb).clamp(8.0, 300.0);
        let frames = match (&self.tap.against, &self.tap.rec) {
            (Against::Recording, Some(rec)) => {
                let at = from + self.tap.beat1;
                let lead = (-at * RATE as f64).max(0.0) as usize;
                let skip = (at * RATE as f64).max(0.0) as usize;
                let mut out = vec![Frame::ZERO; lead];
                out.extend_from_slice(rec.frames.get(skip..).unwrap_or(&[]));
                if self.tap.click_over {
                    add_click(&mut out, from, spb, bb, 0.35);
                }
                out
            }
            _ => click(from, secs, spb, bb),
        };
        self.player.play_reference(Rendered { frames, sample_rate: RATE, looping: false });
        self.tap.running = Some(Running { t0: self.now, from, end_at: None });
        self.say("tapping: hold Space (or the pad) for each note · Esc stops");
    }

    /// A new take from the top (the old taps go).
    pub fn tap_new(&mut self) {
        self.tap_stop();
        self.tap.take.keep(0);
        self.tap_start(0.0);
    }

    pub fn tap_stop(&mut self) {
        if let Some(t) = self.tap.time(self.now) {
            self.tap.take.release(t);
        }
        self.tap.running = None;
        self.player.stop_reference();
    }

    pub fn tap_press(&mut self) {
        if let Some(t) = self.tap.time(self.now) {
            self.tap.take.press(t);
        }
    }

    pub fn tap_release(&mut self) {
        let Some(t) = self.tap.time(self.now) else { return };
        self.tap.take.release(t);
        let n = self.tap.pitches().map_or(usize::MAX, |p| p.len());
        let two_bars = 2.0 * self.bar_beats() * 60.0 / self.tap.settings.bpm.max(1.0);
        if self.tap.take.taps.len() >= n
            && let Some(r) = self.tap.running.as_mut()
        {
            r.end_at = Some(t + two_bars);
        }
    }

    /// Tap again from pitch `i` (a phrase's first): the taps before it kept.
    pub fn tap_redo(&mut self, i: usize) {
        self.tap_stop();
        let from = self.tap.take.resume_secs(i, self.tap.settings.bpm, self.bar_beats());
        self.tap.take.keep(i);
        self.tap_start(from);
    }

    /// Once a frame: a take ends two bars after its last note.
    pub fn tap_tick(&mut self) {
        if let (Some(r), Some(t)) = (self.tap.running, self.tap.time(self.now))
            && r.end_at.is_some_and(|e| t > e)
        {
            self.tap_stop();
            self.say("take done: Write puts it into the song");
        }
    }

    /// Hear the take alone (with the click, if on).
    pub fn tap_hear(&mut self) {
        let Ok(p) = self.tap.pitches() else { return };
        let notes = self.tap.notes(&p);
        if notes.is_empty() {
            self.complain("tap a take first");
            return;
        }
        let s = &self.tap.settings;
        let text = tap::preview_song(&notes, s.bpm, s.swing, self.bar_beats(), self.tap.hear_click);
        match SongFile::parse(&text).map_err(|e| e.to_string()).and_then(|s| synth::render_song_on_grid(&s)) {
            Ok(r) => {
                self.tap_stop();
                self.player.stop();
                self.player.play_reference(r);
            }
            Err(e) => self.complain(format!("hear: {e}")),
        }
    }

    /// Write the take into its channel at its bar: what it covers is replaced.
    pub fn tap_write(&mut self) {
        let pitches = match self.tap.pitches() {
            Ok(p) => p,
            Err(e) => return self.complain(format!("fix the notes first: {e}")),
        };
        let notes = self.tap.notes(&pitches);
        let (Some(first), Some(last)) = (notes.first().copied(), notes.last().copied()) else {
            return self.complain("tap a take first");
        };
        let ch = self.tap.ch.min(2);
        let off = self.tap.bar as f64 * self.bar_beats();
        let (a, z) = (off + first.start, off + last.end());
        let mut dropped = 0;
        let r = self.doc.edit(ch, |p| {
            // The note sounding into the take stops where it starts; the ones under it go.
            for m in &mut p.notes {
                if m.start < a - EPS && m.end() > a + EPS {
                    m.dur = a - m.start;
                }
            }
            p.notes.retain(|m| m.start < a - EPS || m.start >= z - EPS);
            let before = p.notes.iter().rev().find(|m| m.start < a).copied();
            let (volume, duty) = before.map_or((12, 2), |m| (m.volume, m.duty));
            for n in &notes {
                let start = off + n.start;
                if start >= p.length - EPS {
                    dropped += 1;
                    continue;
                }
                let inst = p.inst_at(start);
                p.insert(Note { start, dur: n.dur, sound: Sound::Note(n.note), volume, duty, tie: false, inst });
            }
        });
        match r {
            Ok(()) => {
                self.edit(Ok(()));
                let bars = (last.end() / self.bar_beats()).ceil() as usize;
                let msg = format!("wrote {} notes into {} from bar {}{}", notes.len() - dropped, crate::theme::CHANNEL_NAME[ch].to_lowercase(), self.tap.bar + 1, if dropped > 0 { format!(" ({dropped} past the song's end left out)") } else { String::new() });
                self.say(msg);
                self.piano.ch = ch;
                self.piano.first_bar = self.tap.bar;
                self.piano.bars = self.piano.bars.max(bars.min(8));
                self.piano.recenter = true;
            }
            Err(e) => self.complain(e),
        }
    }

    /// The take's MML (whole bars from its bar 1).
    pub fn tap_mml(&self) -> String {
        let Ok(p) = self.tap.pitches() else { return String::new() };
        let notes = self.tap.notes(&p);
        if notes.is_empty() { String::new() } else { tap::mml(&notes, self.bar_beats(), 1) }
    }
}

/// The grid choices, for the view.
pub const GRIDS: [Grid; 4] = Grid::ALL;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{View, repo_root};
    use nat_han_adventures::audio::AudioOutput;
    use nat_han_adventures::audio::tap::Tap;

    fn editor() -> Editor {
        let mut e = Editor::new(repo_root(), Some("sweet_georgia_brown"), AudioOutput::Headless);
        e.view = View::Tap;
        e.tap.example = false;
        e.tap_sync();
        e
    }

    /// Tap at the editor's clock: press at `on`, release at `off` (take seconds).
    fn tap_at(e: &mut Editor, on: f64, off: f64) {
        let t0 = e.tap.running.unwrap().t0 - e.tap.running.unwrap().from;
        e.now = t0 + on;
        e.tap_press();
        e.now = t0 + off;
        e.tap_release();
    }

    #[test]
    fn a_take_is_tapped_and_written() {
        let mut e = editor();
        e.tap.settings.bpm = 120.0;
        e.tap.settings.swing = 0.0;
        e.tap.pitches = "o5 c d e\nf".into();
        e.tap.bar = 4;
        e.tap_new();
        assert!(e.tap.running.is_some());
        // Bar 1 counts in; the tune starts on bar 2's ONE (2 s at 120).
        for (k, on) in [2.0, 2.25, 2.5, 3.0].into_iter().enumerate() {
            tap_at(&mut e, on + 0.03, on + if k == 3 { 0.97 } else { 0.2 });
        }
        assert!(e.tap.running.unwrap().end_at.is_some(), "every note tapped: it stops by itself");
        e.now += 10.0;
        e.tap_tick();
        assert!(e.tap.running.is_none());
        assert_eq!(e.tap_mml(), "r1 | o5 c8 d8 e4 f2 |");
        e.tap_write();
        assert!(e.status.as_ref().is_some_and(|s| !s.1), "{:?}", e.status);
        let p = e.doc.part(0).unwrap();
        let at = |b: f64| p.notes.iter().find(|n| (n.start - b).abs() < 1e-6).map(|n| (n.sound, n.dur));
        // Song bar 5 is bar 1 of the take: the tune is in song bar 6 (beat 20).
        assert_eq!(at(20.0), Some((Sound::Note(72), 0.5)));
        assert_eq!(at(20.5), Some((Sound::Note(74), 0.5)));
        assert_eq!(at(21.0), Some((Sound::Note(76), 1.0)));
        assert_eq!(at(22.0), Some((Sound::Note(77), 2.0)));
        assert!(p.notes.iter().all(|n| !(n.start > 20.0 && n.start < 24.0 && ![20.5, 21.0, 22.0].iter().any(|b| (n.start - b).abs() < 1e-6))), "nothing else left in the take");
    }

    #[test]
    fn a_phrase_is_tapped_again() {
        let mut e = editor();
        e.tap.settings.bpm = 120.0;
        e.tap.pitches = "c d\ne f".into();
        e.tap.take.taps = vec![Tap { on: 2.0, off: 2.4 }, Tap { on: 2.5, off: 2.9 }, Tap { on: 6.0, off: 6.4 }, Tap { on: 6.5, off: 6.9 }];
        e.tap_redo(2);
        assert_eq!(e.tap.take.taps.len(), 2);
        // The phrase was in bar 4 (6 s at 120 in 4/4): the click starts at bar 3.
        assert_eq!(e.tap.running.unwrap().from, 4.0);
        tap_at(&mut e, 8.0, 8.4);
        assert_eq!(e.tap.take.taps.len(), 3);
        assert!((e.tap.take.taps[2].on - 8.0).abs() < 1e-9);
    }

    #[test]
    fn the_click_ticks_on_the_beats() {
        let c = click(0.25, 2.0, 0.5, 4.0);
        let loud: Vec<usize> = (0..c.len()).filter(|&i| c[i].left.abs() > 0.05).collect();
        // Beats at 0.5, 1.0, 1.5 s from 0.25: 0.25 s, 0.75 s, 1.25 s, 1.75 s into it.
        assert!((loud[0] as f64 / RATE as f64 - 0.25).abs() < 0.002);
        assert!(loud.iter().any(|&i| (i as f64 / RATE as f64 - 1.75).abs() < 0.002));
    }

    #[test]
    fn wavs_are_read() {
        let dir = std::env::temp_dir().join(format!("tap-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.wav");
        // 0.5 s of 16-bit mono at 48 kHz, a half-scale DC.
        let n = 24_000u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&48_000u32.to_le_bytes());
        b.extend_from_slice(&96_000u32.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 2).to_le_bytes());
        for _ in 0..n {
            b.extend_from_slice(&16384i16.to_le_bytes());
        }
        std::fs::write(&path, b).unwrap();
        let r = read_wav(&path).unwrap();
        assert_eq!(r.frames.len(), 12_000);
        assert!((r.frames[100].right - 0.5).abs() < 1e-3);
        assert!(read_wav(&dir.join("nope.wav")).is_err());
        std::fs::remove_dir_all(dir).ok();
    }
}
