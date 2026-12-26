//! A pianist who comps the way pianists do, for training stem separators (and for anyone who
//! plays the band through a real piano): a rewrite of a tapped take's piano part (channel 1;
//! see [`super::Engine::tap`]). The band's own comper ([`super::musician`]) writes for a chip:
//! two to four notes at once, short, one rhythm to a bar. [`comp`] plays the same chart as two
//! hands on a keyboard:
//!
//! - **Manners** ([`Manner`]): Charlestons starting anywhere in the bar, Red Garland's offbeats,
//!   two-bar conversations with the soloist, Bud Powell shells, pads with moving inner voices,
//!   stride, Erroll Garner's strummed quarters, McCoy Tyner's fourths over a low fifth, rolled
//!   tenths, broken chords, locked hands, church triads with crushed notes and tremolos, and the
//!   bossa, samba, montuno, rock and funk ones. One to an 8-bar section.
//! - **Voicings** ([`Kind`]): rootless and shell left hands, two-handed spreads, fourths, upper
//!   structures, clusters, Garland's octaves; tensions by the chord and where it resolves; each
//!   led from the last by the smallest moves, and struck again in another inversion.
//! - **Hands**: keys a few milliseconds apart, the top voice over the inner ones, rolls; the
//!   sustain pedal, changed just after each new chord, so chords ring into each other.
//! - **One pianist** ([`Take::one`]): the lead (channel 0) and the comp are the same player's
//!   hands. The left hand comps while the right plays the line; the right joins it in the line's
//!   rests and fills in under its long notes. The comp isn't always under the tune: by the
//!   section it stays below, sits where a left hand sits (the line dips into it), or crosses into
//!   the line's own register. No key is ever held by both.
//!
//! The patterns are common practice, written here from the idiom; none is taken from a
//! recording, a transcription or a dataset.

use std::collections::BTreeMap;

use super::band::{HitKind, Trade};
use super::chorus::Chorus;
use super::engine::{CommittedBar, Engine};
use super::feel::Feel;
use super::ornament::Harm;
use super::voice::{Fx, NoteEvent, Sound};
use crate::accomp::Rng;
use crate::chart::{Chord, Family, Quality};
use crate::music::Harmony;

/// The keys the comp uses.
pub const LO: i32 = 28;
pub const HI: i32 = 90;

/// The strikes' velocity against the band's own comp's: about as loud in all (its chords were
/// struck harder, and let go at once).
const LEVEL: f64 = 1.08;

/// A bar of the take: its samples, beats and chords, and what the band is doing in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    /// Absolute bar ([`NoteEvent::bar`]) and bar of the song.
    pub index: u64,
    pub song_bar: usize,
    pub start: u64,
    pub end: u64,
    pub beats: f64,
    pub feel: Feel,
    /// How late an offbeat 8th falls, in beats (0 in the straight feels).
    pub swing: f64,
    /// (beat, chord), in order, from beat 0: as the band plays it (its reharmonizations in).
    /// Empty: a song without a chart (the bar's comp is left alone).
    pub chords: Vec<(f64, Chord)>,
    /// The band's hits, in beats; `next`: they anticipate the next bar's chord.
    pub hits: Vec<f64>,
    pub next: bool,
    /// The comp is arranged here (stop-time, an ending): left alone.
    pub arranged: bool,
    /// The comp is part of a band chorus (a soli, a shout, riffs, strolling): left to the band, but a pianist
    /// alone ([`Take::one`]) comps through it.
    pub band: bool,
    /// The comp rests.
    pub rest: bool,
}

impl Bar {
    /// The committed bar `b` of `engine` ([`super::EngineState::upcoming`]).
    pub fn of(engine: &Engine, b: &CommittedBar) -> Bar {
        let shape = match b.harmony {
            Harmony::Waltz => engine.waltz_shape().unwrap_or(engine.shape()),
            _ => engine.shape(),
        };
        let arrangement = engine.arrangement(b.harmony);
        let beats = shape.bar_beats;
        let band = &b.band;
        let mut chords: Vec<(f64, Chord)> = Vec::new();
        for k in 0..(beats * 2.0).round() as usize {
            let at = k as f64 * 0.5;
            let chord = match band.sub_at(at) {
                Some(s) => Some(s.chord),
                None => arrangement.and_then(|a| a.harm_at(b.slot.song_bar as f64 * beats + at)).map(|h| h.chord),
            };
            let Some(mut chord) = chord else { break };
            if band.key_up {
                chord.root = (chord.root + 1) % 12;
                chord.bass = chord.bass.map(|x| (x + 1) % 12);
            }
            if chords.last().is_none_or(|c| c.1 != chord) {
                chords.push((at, chord));
            }
        }
        let swing = if band.feel == Feel::Swing { arrangement.map_or(0.0, |a| a.swing.clamp(0.0, 0.9) as f64 * 0.5) } else { 0.0 };
        Bar {
            index: b.slot.index,
            song_bar: b.slot.song_bar,
            start: b.slot.start,
            end: b.slot.end,
            beats,
            feel: band.feel,
            swing,
            arranged: chords.is_empty() || band.ending.is_some() || band.hit_kind == HitKind::Stop,
            band: band.soli.is_some() || matches!(band.chorus, Chorus::Shout | Chorus::Riffs | Chorus::Strolling),
            chords,
            hits: band.hit_beats().collect(),
            next: band.hit_kind == HitKind::Anticipation,
            rest: band.tacet || band.trade == Trade::Drums,
        }
    }

    fn spb(&self) -> f64 {
        (self.end - self.start) as f64 / self.beats
    }

    fn chord_at(&self, beat: f64) -> Option<Chord> {
        let i = self.chords.partition_point(|c| c.0 <= beat + 1e-9);
        self.chords.get(i.saturating_sub(1)).map(|c| c.1)
    }
}

/// How the pianist comps through a section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Manner {
    /// The Charleston, starting on any 8th of the bar.
    Charleston,
    /// Red Garland: the "and" of 2 and the "and" of 4, bar after bar.
    Garland,
    /// Two-bar figures, thinned under a busy line, answering in its rests.
    Conversation,
    /// Long pedalled chords, an inner voice moving.
    Pads,
    /// Bud Powell: low two- and three-note shells, sparse.
    Shells,
    /// Low root or tenth, chord, fifth, chord.
    Stride,
    /// Erroll Garner: the left hand strums four to the bar.
    Garner,
    /// McCoy Tyner: a low fifth, then fourths stepping through the mode.
    Quartal,
    /// Rolled tenths, the pedal down, the colours after.
    Tenths,
    /// Chords broken into 8ths, the pedal down.
    Broken,
    /// Every tune note a block chord ([`Take::one`] only; two players: a conversation).
    Locked,
    /// Triads rocking to the IV and back, crushed notes, tremolos.
    Church,
    Bossa,
    /// Partido alto.
    Samba,
    /// Octaves and inner notes in a two-bar syncopated line.
    Montuno,
    /// Pulsing 8th-note triads over left-hand octaves.
    Rock,
    /// Sixteenth-note stabs.
    Funk,
    /// Both hands drumming 16ths, ghosts between the accents.
    Clav,
}

impl Manner {
    pub const ALL: [Manner; 18] = [
        Manner::Charleston,
        Manner::Garland,
        Manner::Conversation,
        Manner::Pads,
        Manner::Shells,
        Manner::Stride,
        Manner::Garner,
        Manner::Quartal,
        Manner::Tenths,
        Manner::Broken,
        Manner::Locked,
        Manner::Church,
        Manner::Bossa,
        Manner::Samba,
        Manner::Montuno,
        Manner::Rock,
        Manner::Funk,
        Manner::Clav,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Manner::Charleston => "charleston",
            Manner::Garland => "garland",
            Manner::Conversation => "conversation",
            Manner::Pads => "pads",
            Manner::Shells => "shells",
            Manner::Stride => "stride",
            Manner::Garner => "garner",
            Manner::Quartal => "quartal",
            Manner::Tenths => "tenths",
            Manner::Broken => "broken",
            Manner::Locked => "locked",
            Manner::Church => "church",
            Manner::Bossa => "bossa",
            Manner::Samba => "samba",
            Manner::Montuno => "montuno",
            Manner::Rock => "rock",
            Manner::Funk => "funk",
            Manner::Clav => "clav",
        }
    }

    pub fn parse(s: &str) -> Option<Manner> {
        Manner::ALL.into_iter().find(|m| m.slug() == s)
    }

    /// The manners that suit a bar (a manner listed twice comes up twice as often).
    pub fn choices(feel: Feel, bpm: f64, beats: f64, one: bool) -> Vec<Manner> {
        use Manner::*;
        let mut v = match feel {
            Feel::Swing if (beats - 4.0).abs() > 1e-9 => vec![Conversation, Conversation, Pads, Quartal, Tenths, Shells],
            // A ballad: the pedal, both hands wide.
            Feel::Swing if bpm < 110.0 => vec![Pads, Pads, Tenths, Tenths, Broken, Stride, Conversation, Church],
            Feel::Swing if bpm < 210.0 => vec![Conversation, Conversation, Conversation, Charleston, Charleston, Garland, Garland, Shells, Pads, Stride, Garner, Quartal, Church],
            // Too fast to stride.
            Feel::Swing => vec![Conversation, Conversation, Charleston, Garland, Shells, Shells, Quartal, Pads],
            Feel::Bossa => vec![Bossa, Bossa, Bossa, Broken, Pads, Montuno],
            Feel::Samba => vec![Samba, Samba, Samba, Montuno, Bossa],
            Feel::Rock => vec![Rock, Rock, Church, Broken, Pads],
            Feel::Funk => vec![Funk, Funk, Funk, Clav, Clav, Quartal],
        };
        if one && feel == Feel::Swing {
            v.push(Locked);
            v.push(Locked);
        }
        v
    }

    /// How often the pedal is down for a chord, at `bpm`.
    fn pedal(self, bpm: f64) -> f64 {
        let slow = ((180.0 - bpm) / 100.0).clamp(0.0, 1.0);
        match self {
            Manner::Pads | Manner::Tenths | Manner::Broken => 0.95,
            Manner::Quartal => 0.7,
            Manner::Church | Manner::Rock => 0.35 + 0.3 * slow,
            Manner::Stride | Manner::Bossa | Manner::Locked | Manner::Conversation => 0.12 + 0.5 * slow,
            Manner::Funk | Manner::Clav | Manner::Samba | Manner::Garner => 0.03,
            _ => 0.08 + 0.3 * slow,
        }
    }
}

/// What to play.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Take {
    /// The lead is the same pianist's right hand.
    pub one: bool,
    /// One manner all through (else rolled for each section).
    pub manner: Option<Manner>,
}

/// A voicing's family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Third, fifth or thirteenth, seventh, ninth, from the third or the seventh (Bill Evans).
    Rootless,
    /// The guide tones and a colour.
    Three,
    Guide,
    /// Root and seventh, or root and third.
    Shell,
    /// Root, fifth or seventh, tenth.
    Open,
    /// Guide tones low, colours over them in the right hand.
    Spread,
    Quartal,
    /// Guide tones under a triad of tensions.
    Upper,
    /// A rootless left hand under a right-hand octave with its fifth (Red Garland).
    Octaves,
    /// Seconds in the middle.
    Cluster,
    Triad,
}

impl Kind {
    pub const ALL: [Kind; 11] =
        [Kind::Rootless, Kind::Three, Kind::Guide, Kind::Shell, Kind::Open, Kind::Spread, Kind::Quartal, Kind::Upper, Kind::Octaves, Kind::Cluster, Kind::Triad];
    /// One hand's worth.
    const LEFT: [Kind; 6] = [Kind::Rootless, Kind::Rootless, Kind::Rootless, Kind::Three, Kind::Cluster, Kind::Guide];
    const BOTH: [Kind; 8] = [Kind::Spread, Kind::Spread, Kind::Spread, Kind::Rootless, Kind::Upper, Kind::Octaves, Kind::Quartal, Kind::Cluster];
}

/// A chord's tones as a pianist sorts them, in semitones over the root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tones {
    /// The guide tones: the third (or the sus fourth), and the seventh (or the sixth).
    third: i32,
    seventh: i32,
    /// The ninth's and the fifth's (or thirteenth's) places.
    ninth: i32,
    fifth: i32,
    altered: bool,
}

impl Tones {
    /// `next`: where it goes (a dominant into a minor chord wants its flat ninth). `x` (0..1)
    /// picks among the colours.
    fn of(c: Chord, next: Option<Chord>, x: f64) -> Tones {
        let fall = next.is_some_and(|n| (n.root + 7) % 12 == c.root);
        let to_minor = fall && next.is_some_and(|n| matches!(n.family(), Family::Minor | Family::HalfDim));
        let t = |third, seventh, ninth, fifth| Tones { third, seventh, ninth, fifth, altered: false };
        let alt = |ninth, fifth| Tones { third: 4, seventh: 10, ninth, fifth, altered: true };
        match c.quality {
            Quality::Major | Quality::Six => t(4, 9, 2, 7),
            Quality::Maj7 => t(4, 11, 2, if x < 0.3 { 9 } else { 7 }),
            Quality::Dom7b9 => alt(1, if x < 0.5 { 8 } else { 9 }),
            Quality::Dom7s9 => alt(3, if x < 0.6 { 8 } else { 7 }),
            Quality::Dom7s5 => alt(2, 8),
            Quality::Dom7 if to_minor => alt(if x < 0.7 { 1 } else { 3 }, 8),
            Quality::Dom7 if fall && x < 0.25 => alt(if x < 0.15 { 1 } else { 3 }, if x < 0.08 { 9 } else { 8 }),
            Quality::Dom7 | Quality::Dom9 => t(4, 10, 2, if x < 0.7 { 9 } else { 7 }),
            Quality::Sus4 => t(5, 10, 2, 7),
            Quality::Minor | Quality::Minor6 => t(3, 9, 2, 7),
            Quality::Minor7 => t(3, 10, 2, 7),
            Quality::MinMaj7 => t(3, 11, 2, 7),
            // (The eleventh for the ninth, the root back in.)
            Quality::HalfDim => t(3, 10, 0, 6),
            Quality::Dim7 => t(3, 9, 0, 6),
            Quality::Aug => t(4, 10, 2, 8),
        }
    }
}

/// `pcs` (semitones over the root) stacked upwards, each just above the one before.
fn stack(pcs: &[i32]) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::with_capacity(pcs.len());
    for &p in pcs {
        let n = match out.last() {
            Some(&l) => l + 1 + (p - l - 1).rem_euclid(12),
            None => p.rem_euclid(12),
        };
        out.push(n);
    }
    out
}

/// The shapes of `kind` on a chord, as semitones over its root, low to high.
fn shapes(kind: Kind, c: Chord, t: Tones) -> Vec<Vec<i32>> {
    let Tones { third: a, seventh: b, ninth: n, fifth: f, .. } = t;
    let minor = matches!(c.family(), Family::Minor);
    let v: Vec<Vec<i32>> = match kind {
        Kind::Rootless => vec![vec![a, f, b, n], vec![b, n, a, f]],
        Kind::Three => vec![vec![a, b, n], vec![b, a, f], vec![b, n, a]],
        Kind::Guide => vec![vec![a, b], vec![b, a]],
        Kind::Shell => vec![vec![0, b], vec![0, a], vec![0, b, a]],
        Kind::Open => vec![vec![0, if t.altered { b } else { f }, a], vec![0, b, a]],
        Kind::Spread => vec![vec![a, b, n, f], vec![b, a, f, n], vec![a, b, n, f, 0], vec![b, a, f, n, f], vec![0, b, a, f, n], vec![a, b, n, a, f]],
        // Fourths, from the mode's own notes.
        Kind::Quartal => match c.quality {
            Quality::Minor7 => vec![vec![0, 5, 10, 3, 7], vec![7, 0, 5, 10], vec![2, 7, 0, 5], vec![0, 5, 10, 3]],
            Quality::Minor | Quality::Minor6 => vec![vec![9, 2, 7, 0], vec![2, 7, 0, 3], vec![3, 9, 2, 7]],
            Quality::Major | Quality::Six => vec![vec![4, 9, 2, 7], vec![9, 2, 7, 0], vec![4, 9, 2, 7, 0]],
            Quality::Maj7 => vec![vec![4, 9, 2, 7, 11], vec![11, 4, 9, 2], vec![4, 9, 2, 7]],
            Quality::Sus4 => vec![vec![0, 5, 10, 2], vec![7, 0, 5, 10], vec![10, 2, 5, 9]],
            _ => vec![vec![b, a, f, n], vec![a, b, n, f]],
        },
        Kind::Upper => {
            let triads: &[[i32; 3]] = match c.family() {
                Family::Dominant if c.quality == Quality::Sus4 => &[[10, 2, 5]],
                Family::Dominant if t.altered && f == 9 => &[[9, 1, 4]],
                Family::Dominant if t.altered && n == 1 => &[[6, 10, 1]],
                Family::Dominant if t.altered && n == 3 => &[[8, 0, 3]],
                Family::Dominant if t.altered => &[[0, 4, 8]],
                Family::Dominant => &[[2, 6, 9]],
                Family::Major if c.quality == Quality::Maj7 => &[[7, 11, 2], [4, 7, 11]],
                Family::Major => &[[9, 0, 4], [0, 4, 7]],
                Family::Minor if c.quality == Quality::Minor7 => &[[10, 2, 5], [3, 7, 10]],
                _ => return shapes(Kind::Spread, c, t),
            };
            let mut v = Vec::new();
            for tr in triads {
                for i in 0..3 {
                    for (x, y) in [(a, b), (b, a)] {
                        v.push(vec![x, y, tr[i], tr[(i + 1) % 3], tr[(i + 2) % 3]]);
                    }
                }
            }
            v
        }
        Kind::Octaves => {
            // The octave on a note whose fifth belongs too.
            let own = [0, a, b, n, f, 7];
            let mut v = Vec::new();
            for x in [n, 0, f, a] {
                let y = (x + 7) % 12;
                if own.contains(&y) && !(y == 7 && (t.altered || matches!(f, 6 | 8))) {
                    v.push(vec![a, f, b, x, y, x]);
                    v.push(vec![b, a, f, x, y, x]);
                }
            }
            if v.is_empty() {
                return shapes(Kind::Spread, c, t);
            }
            v
        }
        Kind::Cluster if minor => vec![vec![n, a, f, b], vec![b, n, a, f]],
        Kind::Cluster if c.family() == Family::Dominant && f == 9 => vec![vec![9, b, n, a], vec![b, n, a, 6]],
        Kind::Cluster => vec![vec![b, n, a, f], vec![f, b, n, a]],
        Kind::Triad => {
            let five = match c.family() {
                Family::HalfDim | Family::Dim => 6,
                Family::Aug => 8,
                _ => 7,
            };
            vec![vec![0, a, five], vec![a, five, 0], vec![five, 0, a]]
        }
    };
    v.iter().map(|p| stack(p)).collect()
}

/// A key struck: samples, MIDI note, loudness (velocity, 1 the band's own).
#[derive(Debug, Clone, Copy)]
struct Key {
    start: u64,
    end: u64,
    note: i32,
    vel: f64,
    bar: usize,
    /// The hand's layer: a new strike in it lets go of the last.
    layer: u8,
    /// Which strike it's part of.
    strike: u32,
}

/// How a chord is struck.
#[derive(Debug, Clone, Copy)]
struct Touch {
    len: f64,
    vel: f64,
    /// Rolled, ms from key to key (0: together, as nearly as fingers are).
    roll: f64,
    layer: u8,
}

fn touch(len: f64, vel: f64) -> Touch {
    Touch { len, vel, roll: 0.0, layer: 0 }
}

type Figure = &'static [(f64, f64)];

/// Two-bar swing figures in four: (beat, length).
const SWING: &[Figure] = &[
    &[(0.0, 0.4), (1.5, 1.5), (5.5, 0.4), (7.5, 1.5)],
    &[(1.5, 0.4), (3.5, 2.0), (6.5, 0.4)],
    &[(0.5, 0.4), (2.0, 0.4), (3.5, 1.8), (6.0, 0.4)],
    &[(1.0, 0.4), (2.5, 1.0), (5.0, 0.4), (7.5, 1.2)],
    &[(2.5, 0.4), (3.5, 0.4), (5.5, 2.0)],
    &[(1.5, 2.2), (5.5, 0.4), (6.5, 0.4)],
    &[(0.0, 3.0), (4.5, 0.4), (5.5, 0.4), (7.5, 1.5)],
    &[(0.0, 0.4), (1.0, 0.4), (2.5, 0.4), (4.0, 0.4), (5.5, 1.0)],
    &[(1.5, 0.3), (2.5, 0.3), (3.5, 0.4), (5.5, 0.4), (7.0, 0.4)],
    // Dotted quarters across the bar line.
    &[(0.0, 0.4), (1.5, 0.4), (3.0, 0.4), (4.5, 0.4), (6.0, 0.4), (7.5, 1.0)],
    &[(3.5, 3.0)],
    &[(1.5, 0.4), (5.5, 1.5)],
    &[(2.0, 0.4), (2.5, 1.2), (6.0, 0.4), (6.5, 1.2)],
    &[(0.5, 0.4), (1.5, 0.4), (4.5, 0.4), (5.5, 0.4), (7.5, 0.8)],
    &[(3.0, 0.4), (3.5, 1.2), (6.5, 1.3)],
    &[(0.0, 1.8), (2.5, 0.4), (4.5, 2.5)],
];

/// Two-bar figures in three.
const WALTZ: &[Figure] = &[
    &[(1.0, 1.8), (4.0, 1.8)],
    &[(0.0, 1.3), (1.5, 1.3), (3.0, 1.3), (4.5, 1.3)],
    &[(1.5, 1.4), (4.0, 0.4), (5.0, 0.4)],
    &[(0.0, 0.5), (2.5, 2.0), (5.5, 0.4)],
    &[(1.0, 0.4), (2.0, 0.4), (3.5, 2.2)],
    &[(2.5, 1.8), (5.0, 0.8)],
];

/// Two-bar bossa figures.
const BOSSA: &[Figure] = &[
    &[(0.0, 1.4), (1.5, 1.4), (3.0, 1.8), (5.0, 1.4), (6.5, 1.4)],
    &[(0.5, 0.8), (1.5, 1.4), (3.0, 0.4), (3.5, 1.4), (5.0, 0.8), (6.0, 1.3)],
    &[(0.0, 0.9), (1.0, 0.4), (2.5, 1.0), (4.5, 0.9), (5.5, 0.4), (6.5, 1.3)],
    &[(1.5, 1.8), (3.5, 1.8), (6.5, 1.0)],
    &[(0.0, 0.4), (0.5, 1.3), (2.0, 0.9), (3.5, 2.2), (6.0, 0.4), (7.0, 0.9)],
];

/// One-bar partido-alto figures.
const SAMBA: &[Figure] = &[
    &[(0.0, 0.3), (0.75, 0.5), (1.5, 0.3), (2.0, 0.3), (2.75, 0.5), (3.5, 0.4)],
    &[(0.25, 0.3), (0.75, 0.6), (1.75, 0.3), (2.25, 0.3), (2.75, 0.6), (3.5, 0.3)],
    &[(0.5, 0.3), (1.0, 0.3), (1.75, 0.6), (2.5, 0.3), (3.25, 0.6)],
];

/// One-bar funk figures.
const FUNK: &[Figure] = &[
    &[(0.0, 0.2), (0.75, 0.15), (1.5, 0.15), (2.75, 0.4)],
    &[(0.5, 0.15), (0.75, 0.15), (2.25, 0.15), (2.5, 0.8)],
    &[(0.0, 0.7), (1.75, 0.15), (2.5, 0.15), (3.75, 0.2)],
    &[(1.0, 0.15), (1.75, 0.15), (2.0, 0.15), (3.5, 0.3)],
    &[(0.75, 1.0), (2.75, 0.15), (3.0, 0.15), (3.5, 0.15)],
];

/// Where the comp sits against the line, for a section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seat {
    /// Below it.
    Under,
    /// Where a left hand sits; the line dips into it when it goes low.
    Natural,
    /// In the line's own register.
    Crossed,
}

struct Pianist<'a> {
    bars: &'a [Bar],
    /// (start, end, note), by start.
    lead: &'a [(u64, u64, i32)],
    take: Take,
    sr: f64,
    rng: Rng,
    keys: Vec<Key>,
    strikes: u32,
    /// The last voicing struck, for the voice leading.
    prev: Vec<i32>,
    seat: Seat,
    /// The section's middle key.
    center: f64,
    bpm: f64,
}

impl Pianist<'_> {
    /// The sample of `beat` of bar `i`, an offbeat 8th swung.
    fn at(&self, i: usize, beat: f64) -> u64 {
        let b = &self.bars[i];
        let late = if (beat.rem_euclid(1.0) - 0.5).abs() < 1e-9 { b.swing } else { 0.0 };
        (b.start as f64 + (beat + late) * b.spb()).max(0.0) as u64
    }

    fn ms(&self, x: f64) -> f64 {
        x / 1000.0 * self.sr
    }

    /// Somewhere from `a` to `b` ms, in samples.
    fn between(&mut self, a: f64, b: f64) -> f64 {
        let x = a + (b - a) * self.rng.f();
        self.ms(x)
    }

    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.rng.below(v.len())]
    }

    /// Bar `i`'s chord at `beat`; from the last 8th on, the next bar's (anticipated).
    fn chord(&self, i: usize, beat: f64) -> Option<Chord> {
        let b = &self.bars[i];
        if beat >= b.beats - 0.5 - 1e-9
            && let Some(n) = self.bars.get(i + 1).and_then(|n| n.chord_at(0.0))
        {
            return Some(n);
        }
        b.chord_at(beat)
    }

    /// The chord after the one at `beat`.
    fn next_chord(&self, i: usize, beat: f64) -> Option<Chord> {
        let now = self.chord(i, beat)?;
        let here = self.bars[i].chords.iter().filter(|c| c.0 > beat).map(|c| c.1);
        let after = self.bars.iter().skip(i + 1).take(2).flat_map(|b| b.chords.iter().map(|c| c.1));
        here.chain(after).find(|c| *c != now)
    }

    /// The lead's note sounding at `t`.
    fn lead_at(&self, t: u64) -> Option<i32> {
        let slack = self.ms(30.0) as u64;
        let i = self.lead.partition_point(|l| l.0 <= t + slack);
        self.lead[i.saturating_sub(2)..i].iter().rev().find(|l| l.1 > t + slack).map(|l| l.2)
    }

    /// Does the lead play (or hold) anything in `a..b`?
    fn lead_in(&self, a: u64, b: u64) -> bool {
        let i = self.lead.partition_point(|l| l.0 < b);
        self.lead[i.saturating_sub(3)..i].iter().any(|l| l.1 > a)
    }

    /// Has the comp both hands from `beat` for `len` beats? (Two players: always.)
    fn both(&self, i: usize, beat: f64, len: f64) -> bool {
        let spb = self.bars[i].spb();
        let t = self.at(i, beat);
        !self.take.one || !self.lead_in(t.saturating_sub((0.05 * spb) as u64), t + (len.min(1.0) * spb) as u64)
    }

    /// Voice `chord` as `kind` around `center`: the shape and octave that moves least from the
    /// last voicing and sits clear of the lead's note `mel`.
    fn voice(&mut self, kind: Kind, chord: Chord, next: Option<Chord>, center: f64, mel: Option<i32>) -> Vec<i32> {
        let x = self.rng.f();
        let tones = Tones::of(chord, next, x);
        let mut best = (f64::MAX, Vec::new());
        for shape in shapes(kind, chord, tones) {
            for octave in 1..8 {
                let v: Vec<i32> = shape.iter().map(|s| octave * 12 + chord.root as i32 + s).collect();
                let (lo, hi) = (v[0], v[v.len() - 1]);
                if lo < LO || hi > HI {
                    continue;
                }
                let mean = v.iter().sum::<i32>() as f64 / v.len() as f64;
                let mut cost = 0.8 * (mean - center).abs() + 2.0 * self.rng.f();
                if !self.prev.is_empty() {
                    let near = |n: &i32| self.prev.iter().map(|p| (p - n).abs()).min().unwrap_or(0) as f64;
                    cost += 0.7 * v.iter().map(near).sum::<f64>() / v.len() as f64;
                    cost += 0.35 * (hi - self.prev[self.prev.len() - 1]).abs() as f64;
                }
                // Mud: close intervals down low.
                cost += v.windows(2).filter(|w| w[0] < 48 && w[1] - w[0] < if w[0] < 41 { 7 } else { 4 }).count() as f64 * 6.0;
                if let Some(m) = mel {
                    cost += v.iter().filter(|&&n| matches!((n - m).abs(), 1 | 13)).count() as f64 * 4.0;
                    cost += v.iter().filter(|&&n| n == m).count() as f64 * 2.0;
                }
                if cost < best.0 {
                    best = (cost, v);
                }
            }
        }
        let mut v = best.1;
        // What still rubs a half step against the tune is left out (never below two keys).
        if let Some(m) = mel {
            let mut k = 0;
            while k < v.len() {
                if v.len() > 2 && matches!((v[k] - m).abs(), 1 | 13) { v.remove(k); } else { k += 1 }
            }
        }
        v
    }

    /// Strike `notes` (low to high) at `beat` of bar `i`.
    fn strike(&mut self, i: usize, beat: f64, notes: &[i32], t: Touch) {
        let spb = self.bars[i].spb();
        // Behind the drums a little, as pianists comp, and never twice the same.
        let late = self.between(1.0, 8.0) + self.between(0.0, 7.0);
        let at = (self.at(i, beat) as f64 + late).max(0.0);
        self.strike_at(i, at, t.len * spb, notes, t);
    }

    fn strike_at(&mut self, i: usize, at: f64, len: f64, notes: &[i32], t: Touch) {
        let n = notes.len();
        // More keys aren't that much louder: each is struck softer.
        let share = (3.0 / n.max(1) as f64).powf(0.25).min(1.1);
        // The hands a hair apart.
        let hands = self.between(-4.0, 4.0);
        self.strikes += 1;
        for (k, &note) in notes.iter().enumerate() {
            if !(LO..=HI).contains(&note) {
                continue;
            }
            let spread = if t.roll > 0.0 { k as f64 * self.between(0.8 * t.roll, 1.2 * t.roll) } else { self.between(0.0, 9.0) + if note >= 60 { hands.max(0.0) } else { (-hands).max(0.0) } };
            // The top sings, the bottom supports, the middle fills.
            let voice = if n == 1 { 1.0 } else if k + 1 == n { 1.1 } else if k == 0 { 0.98 } else { 0.86 };
            let vel = t.vel * share * voice * (0.93 + 0.14 * self.rng.f());
            let start = at + spread;
            self.keys.push(Key { start: start as u64, end: (at + len).max(start + self.ms(25.0)) as u64, note, vel, bar: i, layer: t.layer, strike: self.strikes });
        }
    }

    /// A chord of `kind` at `beat`, voice-led.
    fn chord_hit(&mut self, i: usize, beat: f64, kind: Kind, t: Touch) {
        let Some(chord) = self.chord(i, beat) else { return };
        let mel = self.lead_at(self.at(i, beat));
        let next = self.next_chord(i, beat);
        // The right hand joining brings the middle up.
        let center = self.center + match kind {
            Kind::Spread | Kind::Upper | Kind::Quartal => 3.0,
            Kind::Octaves => 7.0,
            Kind::Shell | Kind::Open => -9.0,
            _ => 0.0,
        };
        let v = self.voice(kind, chord, next, center, mel);
        self.strike(i, beat, &v, t);
        if !v.is_empty() {
            self.prev = v;
        }
    }

    /// The kind for a hit: both hands if they're free, the left if not.
    fn kind(&mut self, i: usize, beat: f64, len: f64) -> Kind {
        if self.both(i, beat, len) { self.pick(&Kind::BOTH) } else { self.pick(&Kind::LEFT) }
    }

    /// Play a two-bar (or one-bar) figure's hits that fall in bar `i`.
    fn figure(&mut self, i: usize, side: usize, fig: Figure, vel: f64, keep: f64, thin: bool, kind: Option<&[Kind]>) {
        let b = &self.bars[i];
        let (beats, from) = (b.beats, side as f64 * b.beats);
        // The bar before anticipated this one's chord: don't strike it again.
        let pushed = i > 0 && self.keys.iter().rev().take(12).any(|k| k.bar == i - 1 && k.start as f64 >= self.bars[i - 1].end as f64 - 0.55 * self.bars[i - 1].spb());
        for &(p, len) in fig {
            let beat = p - from;
            if beat < -1e-9 || beat >= beats - 1e-9 || !self.rng.chance(keep) || (beat < 0.26 && pushed && self.rng.chance(0.85)) {
                continue;
            }
            // Out of a busy line's way.
            let t = self.at(i, beat);
            if thin && self.lead_in(t, t + (0.5 * self.bars[i].spb()) as u64) && self.rng.chance(0.3) {
                continue;
            }
            let len = len * (0.8 + 0.4 * self.rng.f());
            let k = match kind {
                Some(k) => self.pick(k),
                None => self.kind(i, beat, len),
            };
            let off = (beat.rem_euclid(1.0) - 0.5).abs() < 0.3;
            let v = vel * if off { 1.06 } else { 0.96 } * (0.9 + 0.2 * self.rng.f());
            // Now and then a half step into it, an 8th before.
            if self.bars[i].feel == Feel::Swing && beat >= 0.5 && self.rng.chance(0.06) {
                self.chord_hit(i, beat, k, touch(len, v));
                let slip = if self.rng.chance(0.7) { -1 } else { 1 };
                let v0: Vec<i32> = self.prev.iter().map(|n| n + slip).collect();
                self.strike(i, beat - 0.5, &v0, touch(0.4, v * 0.8));
            } else {
                self.chord_hit(i, beat, k, touch(len, v));
            }
        }
    }

    /// The lead's first rest of `min` beats or more in bar `i`, in beats.
    fn rest(&self, i: usize, min: f64) -> Option<(f64, f64)> {
        let b = &self.bars[i];
        let mut from = None;
        let steps = (b.beats * 4.0) as usize;
        for k in 0..=steps {
            let t = b.start + (k as f64 * 0.25 * b.spb()) as u64;
            let busy = k == steps || self.lead_in(t, t + (0.25 * b.spb()) as u64);
            match (busy, from) {
                (false, None) => from = Some(k as f64 * 0.25),
                (true, Some(a)) if k as f64 * 0.25 - a >= min => return Some((a, k as f64 * 0.25)),
                (true, _) => from = None,
                _ => {}
            }
        }
        None
    }

    /// The key of pitch class `pc` nearest `near`.
    fn near(pc: i32, near: f64) -> i32 {
        let base = near.round() as i32;
        let up = base + (pc - base).rem_euclid(12);
        if up as f64 - near > 6.0 { up - 12 } else { up }
    }

    /// The bar in `manner`. `side`: which bar of the two-bar figures it is.
    fn bar(&mut self, i: usize, side: usize, manner: Manner, fig: &Plan) {
        let b = &self.bars[i];
        let (beats, spb, chords, feel) = (b.beats, b.spb(), b.chords.clone(), b.feel);
        let four = (beats - 4.0).abs() < 1e-9;
        let changes: Vec<(f64, f64, Chord)> =
            chords.iter().enumerate().map(|(k, c)| (c.0, chords.get(k + 1).map_or(beats, |n| n.0) - c.0, c.1)).collect();
        let fast = self.bpm > 220.0;
        match manner {
            Manner::Charleston => {
                let d = fig.shift;
                for (p, len) in [(d, 0.4), (d + 1.5, 0.9)] {
                    // (Every other bar rests or answers with one.)
                    if p < beats && (side == 0 || !fig.sparse || p > d) {
                        let k = self.kind(i, p, len);
                        let v = 0.95 + 0.15 * self.rng.f();
                        self.chord_hit(i, p, k, touch(len, v));
                    }
                }
            }
            Manner::Garland => {
                for p in [1.5, 3.5] {
                    if p < beats && !self.rng.chance(0.07) {
                        let k = if self.both(i, p, 0.5) && self.rng.chance(0.35) { Kind::Octaves } else { Kind::Rootless };
                        let len = if self.rng.chance(0.7) { 0.35 } else { 1.2 };
                        self.chord_hit(i, p, k, touch(len, 1.0));
                    }
                }
            }
            Manner::Locked if self.take.one => {
                // (The chords come with the tune, in `harmonize`; the left hand answers.)
                if let Some((a, z)) = self.rest(i, 1.5) {
                    self.answer(i, a, z);
                }
            }
            Manner::Conversation | Manner::Locked => {
                self.figure(i, side, fig.figure, 1.0, if fast { 0.7 } else { 0.92 }, true, None);
                if let Some((a, z)) = self.rest(i, 1.5)
                    && self.rng.chance(0.55)
                {
                    self.answer(i, a, z);
                }
            }
            Manner::Pads => {
                for (at, len, _) in changes {
                    // The odd one comes in an 8th late, off the beat.
                    let p = if len >= 3.0 && self.rng.chance(0.3) { at + if self.rng.chance(0.5) { 0.5 } else { 1.0 } } else { at };
                    let k = if self.both(i, p, 0.5) { self.pick(&[Kind::Spread, Kind::Spread, Kind::Cluster, Kind::Rootless, Kind::Upper]) } else { self.pick(&[Kind::Rootless, Kind::Cluster, Kind::Rootless, Kind::Open]) };
                    let roll = if self.rng.chance(0.3) { 18.0 } else { 0.0 };
                    self.chord_hit(i, p, k, Touch { roll, ..touch(at + len - p, 0.85) });
                    if len >= 2.0 {
                        self.inner(i, p, at + len);
                    }
                }
            }
            Manner::Shells => {
                for (at, len, _) in changes {
                    let p = if at == 0.0 && self.rng.chance(0.25) { 1.5 } else { at };
                    if p < at + len {
                        self.chord_hit(i, p, Kind::Shell, touch((at + len - p) * 0.8, 0.95));
                    }
                    if len >= 4.0 && self.rng.chance(0.4) {
                        let q = self.pick(&[2.5, 3.0, 3.5]);
                        let k = self.pick(&[Kind::Guide, Kind::Shell]);
                        self.chord_hit(i, q, k, touch(0.4, 0.8));
                    }
                }
            }
            Manner::Stride => {
                for q in 0..beats as usize {
                    let p = q as f64;
                    let Some(c) = b.chord_at(p) else { continue };
                    if q % 2 == 0 && (four || q == 0) {
                        let new = chords.iter().any(|c| (c.0 - p).abs() < 1e-9);
                        let pc = if new || q == 0 { c.bass_pc() as i32 } else { (c.root as i32 + if matches!(c.family(), Family::HalfDim | Family::Dim) { 6 } else { 7 }) % 12 };
                        let low = Self::near(pc, 38.0);
                        let third = if matches!(c.family(), Family::Minor | Family::HalfDim | Family::Dim) { 15 } else { 16 };
                        let x = self.rng.f();
                        let low = if x < 0.35 && pc == c.root as i32 { vec![low, low + third] } else if x < 0.65 && low >= LO + 12 { vec![low - 12, low] } else { vec![low] };
                        let roll = if low.len() == 2 && low[1] - low[0] > 12 && self.bpm < 170.0 { 35.0 } else { 0.0 };
                        self.strike(i, p, &low, Touch { roll, layer: 1, ..touch(0.95, 1.08) });
                    } else {
                        let k = self.pick(&[Kind::Rootless, Kind::Three, Kind::Three]);
                        self.chord_hit(i, p, k, touch(0.5, 0.88));
                    }
                }
            }
            Manner::Garner => {
                for q in 0..beats as usize {
                    let v = if q % 2 == 1 { 0.95 } else { 0.85 };
                    let k = if q == 0 { Kind::Rootless } else { self.pick(&[Kind::Rootless, Kind::Three]) };
                    self.chord_hit(i, q as f64, k, Touch { roll: 9.0, ..touch(0.75, v) });
                }
                if let Some((a, z)) = self.rest(i, 1.5) {
                    // The right hand's octaves, a shade behind the left's beat.
                    let p = (a + 0.5).ceil() - 0.5;
                    if p + 0.5 <= z
                        && let Some(c) = self.chord(i, p)
                    {
                        let top = Self::near(c.root as i32 + 7, 74.0);
                        self.strike(i, p, &[top, top + 12], Touch { layer: 2, ..touch(0.8, 1.1) });
                    }
                }
            }
            Manner::Quartal => {
                let c = chords[0].1;
                if feel == Feel::Swing && side == 0 {
                    let low = Self::near(c.bass_pc() as i32, 36.0);
                    let fifth = if matches!(c.family(), Family::HalfDim | Family::Dim) { 6 } else { 7 };
                    self.strike(i, 0.0, &[low, low + fifth], Touch { layer: 1, ..touch(beats * 0.9, 1.15) });
                }
                let hits: &[(f64, f64)] = match feel {
                    Feel::Funk => fig.figure,
                    _ if !four => &[(1.5, 0.9), (2.5, 0.4)],
                    _ if side == 0 => &[(1.5, 0.4), (2.5, 0.9), (3.5, 0.4)],
                    _ => &[(0.5, 0.4), (1.5, 1.4), (3.5, 0.9)],
                };
                let mut last: Option<Chord> = None;
                for &(p, len) in hits.iter().filter(|h| h.0 < beats) {
                    if self.rng.chance(0.12) {
                        continue;
                    }
                    let now = self.chord(i, p);
                    if let Some(c) = now.filter(|_| now == last && !self.prev.is_empty())
                        && self.rng.chance(0.65)
                    {
                        // The stack steps through the mode.
                        let scale = Harm::new(c).scale;
                        let step = if self.prev[0] < self.center as i32 - 4 || self.rng.chance(0.5) { 1 } else { -1 };
                        let v: Vec<i32> = self.prev.iter().map(|&n| scale.step(scale.snap(n as u8), step) as i32).collect();
                        self.strike(i, p, &v, touch(len, 1.05));
                        self.prev = v;
                    } else {
                        self.chord_hit(i, p, Kind::Quartal, touch(len, 1.05));
                    }
                    last = now;
                }
            }
            Manner::Tenths => {
                for (at, len, _) in changes {
                    self.chord_hit(i, at, Kind::Open, Touch { roll: 40.0, layer: 1, ..touch(len, 0.95) });
                    if len >= 2.0 {
                        let k = self.pick(&[Kind::Three, Kind::Rootless, Kind::Cluster]);
                        let p = at + if len >= 4.0 { self.pick(&[1.0, 1.5, 2.0]) } else { 1.0 };
                        self.chord_hit(i, p, k, touch(at + len - p, 0.78));
                        self.inner(i, p, at + len);
                    }
                }
            }
            Manner::Broken => {
                // 8ths, or quarters when they'd be a blur.
                let step = if self.bpm < 170.0 || feel != Feel::Swing { 0.5 } else { 1.0 };
                for (at, len, c) in changes {
                    let t = Tones::of(c, None, 0.9);
                    let low = Self::near(c.bass_pc() as i32, 43.0);
                    let root = low + (c.root as i32 - low).rem_euclid(12);
                    let up = [low, root + t.fifth, root + 12 + t.third - 12 * (root > 50) as i32, root + 12 + t.ninth, root + 12 + t.third, root + 12 + t.seventh];
                    let order: &[usize] = self.pick(&[&[0usize, 1, 2, 3, 4, 3, 2, 1][..], &[0, 1, 4, 5, 4, 3, 4, 1], &[0, 1, 2, 4, 5, 4, 2, 1]]);
                    for k in 0..(len / step) as usize {
                        let n = up[order[k % order.len()]];
                        let v = if k == 0 { 1.0 } else { 0.78 };
                        self.strike(i, at + k as f64 * step, &[n], Touch { layer: 1, ..touch(step * 1.1, v) });
                    }
                    if at == 0.0 && self.both(i, 0.0, 1.0) && self.rng.chance(0.5) {
                        self.chord_hit(i, 0.0, Kind::Three, touch(len, 0.8));
                    }
                }
            }
            Manner::Church => {
                for (at, len, c) in changes {
                    let t = Tones::of(c, None, 0.9);
                    let plain = matches!(c.family(), Family::Major | Family::Dominant);
                    let v = self.voice(Kind::Triad, c, None, self.center + 4.0, None);
                    let low = Self::near(c.bass_pc() as i32, 43.0);
                    let under = if c.family() == Family::Dominant { vec![low, low + t.seventh] } else { vec![low, low + 7] };
                    self.strike(i, at, &under, Touch { layer: 1, ..touch(len * 0.9, 0.95) });
                    if len >= 2.0 && self.rng.chance(0.18) && self.both(i, at, 2.0) {
                        self.tremolo(i, at, len.min(3.0), &v);
                    } else {
                        self.crush(i, at, &v, c, plain);
                        self.strike(i, at, &v, touch(if len >= 2.0 { 0.9 } else { len }, 1.0));
                        if len >= 2.0 && plain {
                            // To the IV over the same bass, and back.
                            let four: Vec<i32> = v.iter().map(|&n| match (n - c.root as i32).rem_euclid(12) { 4 => n + 1, 7 => n + 2, _ => n }).collect();
                            let p = at + if self.rng.chance(0.5) { 1.0 } else { 0.5 };
                            self.strike(i, p, &four, touch(0.5, 0.92));
                            let hold = if self.rng.chance(0.5) { 0.4 } else { at + len - p - 0.5 };
                            self.strike(i, p + 0.5, &v, touch(hold, 1.02));
                        }
                        if len >= 4.0 && self.rng.chance(0.6) {
                            let p = at + self.pick(&[2.5, 3.0]);
                            self.crush(i, p, &v, c, plain);
                            self.strike(i, p, &v, touch(0.8, 1.05));
                        }
                    }
                    self.prev = v;
                }
            }
            Manner::Bossa => {
                if fig.bass {
                    for (p, five) in [(0.0, false), (2.0, true)] {
                        if let Some(c) = b.chord_at(p).filter(|_| p < beats) {
                            let new = chords.iter().any(|x| (x.0 - p).abs() < 1e-9);
                            let low = Self::near(if five && !new { c.root as i32 + 7 } else { c.bass_pc() as i32 }, 42.0);
                            self.strike(i, p, &[low], Touch { layer: 1, ..touch(1.8, 0.9) });
                        }
                    }
                }
                self.figure(i, side, fig.figure, 0.88, 0.94, false, Some(if self.take.one { &[Kind::Rootless, Kind::Rootless, Kind::Cluster, Kind::Three] } else { &[Kind::Rootless, Kind::Spread, Kind::Spread, Kind::Cluster] }));
            }
            Manner::Samba => {
                self.figure(i, 0, fig.figure, 1.0, 0.95, false, Some(if self.take.one { &[Kind::Rootless, Kind::Three] } else { &[Kind::Rootless, Kind::Spread, Kind::Octaves] }));
            }
            Manner::Montuno => {
                let line: &[(f64, bool)] = if side == 0 { &[(0.0, true), (0.5, false), (1.0, true), (1.5, false), (2.0, false), (2.5, true), (3.0, false), (3.5, true)] } else { &[(0.5, true), (1.0, false), (1.5, true), (2.0, false), (2.5, true), (3.0, false), (3.5, true)] };
                let mut k = 0usize;
                for &(p, octave) in line.iter().filter(|x| x.0 < beats) {
                    let Some(c) = self.chord(i, p) else { continue };
                    let t = Tones::of(c, None, 0.9);
                    let r = c.root as i32;
                    if octave {
                        let pc = [0, t.seventh, 0, t.fifth][k % 4];
                        let n = Self::near(r + pc, self.center + 1.0);
                        self.strike(i, p, &[n, n + 12], touch(0.42, 1.0));
                        k += 1;
                    } else {
                        let x = Self::near(r + t.third, self.center + 7.0);
                        let y = x + (r + t.fifth - x).rem_euclid(12);
                        self.strike(i, p, &[x, y], touch(0.4, 0.82));
                    }
                }
            }
            Manner::Rock => {
                let step = if fig.sparse { 1.0 } else { 0.5 };
                let mut v = Vec::new();
                let mut last = None;
                for k in 0..(beats / step) as usize {
                    let p = k as f64 * step;
                    let Some(c) = b.chord_at(p) else { continue };
                    if last != Some(c) {
                        v = self.voice(Kind::Triad, c, None, self.center + 3.0, None);
                        self.prev = v.clone();
                        let low = Self::near(c.bass_pc() as i32, 41.0);
                        self.strike(i, p, &[low - 12, low], Touch { layer: 1, ..touch(1.4, 1.0) });
                        last = Some(c);
                    } else if (p - 1.5).abs() < 1e-9 || (p - 2.5).abs() < 1e-9 {
                        let low = Self::near(c.bass_pc() as i32, 41.0);
                        self.strike(i, p, &[low], Touch { layer: 1, ..touch(0.5, 0.85) });
                    }
                    let mut x = v.clone();
                    // The suspended ninth, resolving.
                    if fig.bass && side == 1 && p >= beats - 2.0 && p < beats - 1.0 && matches!(c.family(), Family::Major | Family::Dominant) {
                        x.iter_mut().filter(|n| (**n - c.root as i32).rem_euclid(12) == 4).for_each(|n| *n += 1);
                    }
                    let vel = if p.rem_euclid(1.0) < 1e-9 { 0.98 } else { 0.8 };
                    self.strike(i, p, &x, touch(step * 0.85, vel));
                }
            }
            Manner::Funk => {
                self.figure(i, 0, fig.figure, 1.05, 0.94, false, Some(if self.take.one { &[Kind::Three, Kind::Rootless, Kind::Quartal] } else { &[Kind::Rootless, Kind::Quartal, Kind::Upper, Kind::Spread] }));
                // A ghost before the odd one.
                if self.rng.chance(0.5)
                    && !self.prev.is_empty()
                {
                    let p = self.pick(&[1.25, 2.0, 3.25]);
                    let v = self.prev.clone();
                    self.strike(i, p, &v, touch(0.08, 0.5));
                }
            }
            Manner::Clav => {
                for k in 0..(beats * 4.0) as usize {
                    let p = k as f64 * 0.25;
                    let Some(c) = b.chord_at(p) else { continue };
                    let accent = fig.figure.iter().any(|h| (h.0 - p).abs() < 1e-9);
                    if accent {
                        self.chord_hit(i, p, Kind::Three, touch(0.18, 1.08));
                    } else if self.rng.chance(0.5) {
                        let low = Self::near(c.root as i32, 45.0);
                        self.strike(i, p, &[low], Touch { layer: 1, ..touch(0.09, 0.6) });
                    }
                }
            }
        }
        // The band's hits, whatever the manner.
        let b = &self.bars[i];
        if !b.hits.is_empty() {
            let (first, hits, next) = (b.hits[0], b.hits.clone(), b.next);
            let from = b.start + ((first - 0.3).max(0.0) * spb) as u64;
            let to = b.end + (0.2 * spb) as u64;
            self.keys.retain(|k| k.bar != i || k.start < from);
            for k in self.keys.iter_mut().filter(|k| k.bar == i) {
                k.end = k.end.min(from.max(k.start + 1));
            }
            for h in hits {
                let kind = self.kind(i, h, 0.5);
                let len = if next { to as f64 - (b.start as f64 + h * spb) } else { 0.5 * spb } / spb;
                self.chord_hit(i, h, kind, touch(len, 1.15));
            }
        }
    }

    /// Two or three chords in the line's rest `a..z` (beats of bar `i`).
    fn answer(&mut self, i: usize, a: f64, z: f64) {
        let p0 = (a + 0.25).floor() + 0.5;
        let fig: &[(f64, f64)] = self.pick(&[&[(0.0, 0.4), (0.5, 0.9)][..], &[(0.0, 0.4), (1.0, 0.4), (1.5, 0.6)], &[(0.0, 1.2)], &[(0.5, 0.4), (1.0, 0.8)]]);
        let from = self.at(i, p0);
        self.keys.retain(|k| k.bar != i || k.start < from);
        for &(p, len) in fig {
            if p0 + p < z - 0.25 && p0 + p < self.bars[i].beats {
                let k = self.pick(&Kind::BOTH);
                self.chord_hit(i, p0 + p, k, touch(len, 1.12));
            }
        }
    }

    /// An inner voice of the chord just struck moves by step while the rest holds, in
    /// `from..to` (beats).
    fn inner(&mut self, i: usize, from: f64, to: f64) {
        if self.prev.len() < 3 || !self.rng.chance(0.55) {
            return;
        }
        let Some(c) = self.chord(i, from) else { return };
        let scale = Harm::new(c).scale;
        let k = 1 + self.rng.below(self.prev.len() - 2);
        let mut n = self.prev[k];
        let dir = if self.rng.chance(0.65) { -1 } else { 1 };
        let mut p = from + 1.0;
        for _ in 0..2 {
            let m = scale.step(scale.snap(n as u8), dir) as i32;
            if p >= to - 0.4 || self.prev.contains(&m) {
                break;
            }
            // Its finger moves: the old key lets go.
            let t = self.at(i, p);
            if let Some(old) = self.keys.iter_mut().rev().take(8).find(|x| x.note == n && x.end > t) {
                old.end = t.max(old.start + 1);
            }
            self.strike(i, p, &[m], Touch { layer: 3, ..touch(to - p, 0.8) });
            n = m;
            p += 1.0;
        }
    }

    /// A crushed note: the half step under the chord's third, just before it.
    fn crush(&mut self, i: usize, beat: f64, v: &[i32], c: Chord, plain: bool) {
        if !plain || !self.rng.chance(0.4) {
            return;
        }
        if let Some(&n) = v.iter().find(|n| (**n - c.root as i32).rem_euclid(12) == 4) {
            let at = self.at(i, beat) as f64 - self.ms(35.0);
            let len = self.ms(60.0);
            self.strike_at(i, at.max(0.0), len, &[n - 1], Touch { layer: 4, ..touch(0.0, 0.8) });
        }
    }

    /// The chord shaken between its bottom keys and its top one.
    fn tremolo(&mut self, i: usize, beat: f64, len: f64, v: &[i32]) {
        let (t0, spb) = (self.at(i, beat) as f64, self.bars[i].spb());
        let step = self.ms(68.0);
        let n = (len * 0.9 * spb / step) as usize;
        for k in 0..n {
            // It swells.
            let vel = 0.7 + 0.35 * k as f64 / n as f64;
            let at = t0 + k as f64 * step;
            let part = if k % 2 == 0 { &v[..v.len() - 1] } else { &v[v.len() - 1..] };
            self.strike_at(i, at, step * 1.3, part, Touch { layer: 5 + (k % 2) as u8, ..touch(0.0, vel) });
        }
    }

    /// The right hand's chords under the tune (one pianist): every note in locked hands, the
    /// long ones otherwise.
    fn harmonize(&mut self, manners: &[Option<Manner>]) {
        let (mut double, mut section) = (0, usize::MAX);
        for l in 0..self.lead.len() {
            let (start, end, mel) = self.lead[l];
            let i = self.bars.partition_point(|b| b.start <= start + self.ms(40.0) as u64).saturating_sub(1);
            let Some(manner) = manners[i] else { continue };
            let b = &self.bars[i];
            let beat = start.saturating_sub(b.start) as f64 / b.spb();
            if beat >= b.beats || mel < 55 {
                continue;
            }
            let len = (end - start) as f64 / b.spb();
            let locked = manner == Manner::Locked;
            if section != i / 4 {
                section = i / 4;
                double = self.rng.below(3);
            }
            let p = match manner {
                Manner::Locked if len >= 0.2 => 1.0,
                Manner::Locked => 0.0,
                Manner::Pads | Manner::Tenths | Manner::Church => 0.6,
                Manner::Stride | Manner::Garner | Manner::Rock => 0.4,
                Manner::Broken => 0.3,
                _ => 0.15,
            };
            if (!locked && len < 0.9) || !self.rng.chance(p) {
                continue;
            }
            let Some(c) = self.chord(i, beat) else { continue };
            let t = Tones::of(c, None, 0.9);
            let iv = (mel - c.root as i32).rem_euclid(12);
            let own = [t.third, t.fifth, t.seventh, t.ninth, 0];
            let mut pcs: Vec<i32> = if own.contains(&iv) || (len >= 0.45 && Harm::new(c).scale.contains(mel as u8 % 12)) {
                // Third, fifth, sixth or seventh, and the ninth for the root.
                [t.third, t.fifth, t.seventh, if iv == t.ninth { 0 } else { t.ninth }].to_vec()
            } else {
                // A passing note (or one from outside) takes a diminished chord.
                vec![iv + 3, iv + 6, iv + 9]
            };
            pcs.retain(|p| (p - iv).rem_euclid(12) != 0);
            // Close position, down from the tune (nothing a half step under it).
            let mut v: Vec<i32> = pcs.iter().map(|p| mel - (iv - p).rem_euclid(12)).filter(|&n| mel - n >= 2).collect();
            v.sort_unstable_by(|a, b| b.cmp(a));
            v.dedup();
            v.truncate(if locked { 3 } else { 1 + self.rng.below(3) });
            if locked {
                match double {
                    // The tune doubled an octave down; drop 2; close as it is.
                    0 => v.push(mel - 12),
                    1 if !v.is_empty() => v[0] -= 12,
                    _ => {}
                }
            }
            v.sort_unstable();
            v.dedup();
            // The tune speaks first, by a few ms.
            let at = start as f64 + self.between(2.0, 10.0);
            self.strike_at(i, at, (end as f64 - at).max(1.0), &v, Touch { layer: 7, ..touch(0.0, if locked { 0.95 } else { 0.8 }) });
        }
    }

    /// A strike in a layer lets go of what that layer held.
    fn lift(&mut self) {
        for layer in 0..8 {
            // Each strike's first key.
            let mut starts: BTreeMap<u32, u64> = BTreeMap::new();
            for k in self.keys.iter().filter(|k| k.layer == layer) {
                starts.entry(k.strike).and_modify(|s| *s = k.start.min(*s)).or_insert(k.start);
            }
            let mut order: Vec<u64> = starts.values().copied().collect();
            order.sort_unstable();
            for k in self.keys.iter_mut().filter(|k| k.layer == layer) {
                let own = starts[&k.strike];
                if let Some(&next) = order.get(order.partition_point(|&s| s <= own)) {
                    k.end = k.end.min(next).max(k.start + 1);
                }
            }
        }
    }

    /// The pedal's spans (down, up), from each chord to just after the next.
    fn pedal(&mut self, manners: &[Option<Manner>]) -> Vec<(u64, u64)> {
        let mut spans = Vec::new();
        for (i, b) in self.bars.iter().enumerate() {
            let Some(m) = manners[i] else { continue };
            for (k, c) in b.chords.iter().enumerate() {
                let from = self.at(i, c.0);
                let to = b.chords.get(k + 1).map_or(b.end, |n| self.at(i, n.0));
                let line = self.lead.iter().filter(|l| l.0 >= from && l.0 < to).count();
                // Not under a run: the pianist's own line would smear.
                let p = m.pedal(self.bpm) * if self.take.one && line > 5 { 0.25 } else { 1.0 };
                if self.rng.chance(p) {
                    let late = 40.0 + 50.0 * self.rng.f();
                    spans.push((from + (0.1 * b.spb()) as u64, to + self.ms(late) as u64));
                }
            }
        }
        spans
    }
}

/// What a section's bars share.
#[derive(Debug, Clone, Copy)]
struct Plan {
    figure: Figure,
    /// The Charleston's first 8th.
    shift: f64,
    sparse: bool,
    /// The left hand plays the roots (bossa); the sus on the turn (rock).
    bass: bool,
}

/// Replace the take's piano (channel 1 of `events`) with a pianist comping on `bars`' chords.
/// Returns each bar's manner (`None`: arranged, resting or without chords; an arranged bar keeps
/// the band's own comp). With [`Take::one`] the lead's keys keep their starts and pitches, but
/// ring on while the pedal is down. Loudness follows the take's own comp (its dynamics, and the
/// mix ducking it under the lead).
pub fn comp(events: &mut Vec<NoteEvent>, bars: &[Bar], sample_rate: u32, seed: u64, take: Take) -> Vec<Option<Manner>> {
    let kept = |b: &Bar| b.arranged || b.chords.is_empty() || (b.band && !take.one);
    let mut old: Vec<NoteEvent> = events.iter().filter(|e| e.ch == 1 && !e.sound.notes().is_empty()).copied().collect();
    old.sort_by_key(|e| e.start);
    let mut line: Vec<(u64, u64, i32)> = events
        .iter()
        .filter(|e| e.ch == 0)
        .flat_map(|e| e.sound.notes().iter().map(|&n| (e.start, e.end, n as i32)))
        .collect();
    line.sort_unstable();
    if old.is_empty() || bars.is_empty() {
        return vec![None; bars.len()];
    }
    let mut p = Pianist {
        bars,
        lead: &line,
        take,
        sr: sample_rate as f64,
        rng: Rng::new(seed ^ 0x0070_6961_6E6F),
        keys: Vec::new(),
        strikes: 0,
        prev: Vec::new(),
        seat: Seat::Natural,
        center: 58.0,
        bpm: 120.0,
    };
    let mut manners: Vec<Option<Manner>> = vec![None; bars.len()];
    let mut now: Option<(Manner, Feel, f64)> = None;
    let mut plan = Plan { figure: SWING[0], shift: 0.0, sparse: false, bass: false };
    let mut since = 0;
    for (i, b) in bars.iter().enumerate() {
        p.bpm = 60.0 * p.sr / b.spb();
        let turn = b.song_bar.is_multiple_of(8) || now.is_none_or(|n| n.1 != b.feel || n.2 != b.beats);
        if turn {
            // A new section: another manner, another seat.
            let mut choices = Manner::choices(b.feel, p.bpm, b.beats, take.one);
            if let Some(n) = now.filter(|_| choices.len() > 3) {
                choices.retain(|m| *m != n.0);
            }
            let m = take.manner.unwrap_or_else(|| choices[p.rng.below(choices.len())]);
            now = Some((m, b.feel, b.beats));
            since = i;
            p.seat = match p.rng.f() {
                x if x < 0.25 => Seat::Under,
                x if x < 0.65 => Seat::Natural,
                _ => Seat::Crossed,
            };
        }
        let manner = now.unwrap().0;
        if (i - since).is_multiple_of(4) {
            // A new phrase: another figure, and the seat measured against the line.
            let table: &[Figure] = match (manner, b.feel) {
                (Manner::Bossa, _) => BOSSA,
                (Manner::Samba, _) => SAMBA,
                (Manner::Funk | Manner::Clav, _) | (_, Feel::Funk) => FUNK,
                _ if (b.beats - 3.0).abs() < 1e-9 => WALTZ,
                _ => SWING,
            };
            plan = Plan { figure: p.pick(table), shift: p.pick(&[0.0, 0.0, 0.5, 1.0, 1.5, 2.0]), sparse: p.rng.chance(0.4), bass: p.rng.chance(if take.one { 0.7 } else { 0.3 }) };
            let end = bars[(i + 3).min(bars.len() - 1)].end;
            let notes: Vec<i32> = line.iter().filter(|l| l.0 >= b.start && l.0 < end).map(|l| l.2).collect();
            let home = 57.0 + 4.0 * p.rng.f();
            p.center = match (notes.iter().min(), p.seat) {
                (Some(&low), Seat::Under) => (low as f64 - 7.0).clamp(50.0, home),
                (Some(_), Seat::Crossed) => (notes.iter().sum::<i32>() as f64 / notes.len() as f64 - 1.0).clamp(home, 72.0),
                _ => home,
            };
        }
        if kept(b) || b.rest {
            p.prev.clear();
            continue;
        }
        manners[i] = Some(manner);
        p.bar(i, (i - since) % 2, manner, &plan);
    }
    if take.one {
        p.harmonize(&manners);
    }
    p.lift();
    let pedal = p.pedal(&manners);
    let ring = |start: u64, end: u64| {
        // Held through every span its end falls in (a changed pedal catches what a finger holds).
        let i = pedal.partition_point(|s| s.0 <= end);
        pedal[i.saturating_sub(2)..i].iter().filter(|s| end < s.1 && start < s.1).map(|s| s.1).max().unwrap_or(end)
    };
    for k in &mut p.keys {
        k.end = ring(k.start, k.end);
    }
    let mut keys = p.keys;
    keys.sort_by_key(|k| (k.note, k.start));
    let settle = (sample_rate / 50) as u64; // 20 ms
    keys.dedup_by(|b, a| {
        // One key struck twice at once is one strike.
        let same = a.note == b.note && b.start < a.start + settle;
        if same {
            a.end = a.end.max(b.end);
            a.vel = a.vel.max(b.vel);
        }
        same
    });
    for k in 1..keys.len() {
        if keys[k].note == keys[k - 1].note {
            keys[k - 1].end = keys[k - 1].end.min(keys[k].start);
        }
    }
    let keep: Vec<u64> = bars.iter().filter(|b| kept(b)).map(|b| b.index).collect();
    let known = |bar: u64| bars.binary_search_by_key(&bar, |b| b.index).is_ok();
    events.retain(|e| e.ch != 1 || keep.binary_search(&e.bar).is_ok() || !known(e.bar));
    if take.one {
        // One keyboard: the lead's ends ring with the pedal, up to the key's next strike; the
        // comp gives up a key the lead is on, and lets go of one the lead wants.
        let mut own: Vec<usize> = (0..events.len()).filter(|&k| events[k].ch == 0 && matches!(events[k].sound, Sound::Note(_))).collect();
        own.sort_by_key(|&k| (events[k].sound.notes()[0], events[k].start));
        for j in 0..own.len() {
            let e = events[own[j]];
            let next = own.get(j + 1).map(|&n| events[n]).filter(|n| n.sound == e.sound).map_or(u64::MAX, |n| n.start);
            events[own[j]].end = ring(e.start, e.end).min(next.max(e.start + 1)).max(e.end.min(next.max(e.start + 1)));
        }
        let mut by_key: Vec<Vec<(u64, u64)>> = vec![Vec::new(); 128];
        for (s, e, n) in &line {
            by_key[*n as usize].push((*s, *e));
        }
        keys.retain_mut(|k| {
            for &(s, e) in &by_key[k.note as usize] {
                if s <= k.start + settle && e > k.start {
                    return false;
                }
                if s > k.start && s < k.end {
                    k.end = s;
                }
            }
            true
        });
        // (And where the pedal rings a lead key the comp strikes again, it's struck again.)
        for &j in &own {
            let e = events[j];
            let n = e.sound.notes()[0] as i32;
            let a = keys.partition_point(|k| (k.note, k.start) <= (n, e.start));
            if let Some(k) = keys.get(a).filter(|k| k.note == n && k.start < e.end) {
                events[j].end = k.start.max(e.start + 1);
            }
        }
    }
    let mut seq = events.iter().map(|e| e.seq).max().unwrap_or(0) + 1;
    keys.sort_by_key(|k| (k.start, k.note));
    for k in keys.iter().filter(|k| k.end > k.start) {
        // The loudness of the band's own comp thereabouts.
        let i = old.partition_point(|o| o.start <= k.start);
        let t = old[i.saturating_sub(1)];
        let (b, vel) = (&bars[k.bar], k.vel * LEVEL);
        events.push(NoteEvent {
            ch: 1,
            bar: b.index,
            start: k.start,
            end: k.end,
            sound: Sound::Note(k.note as u8),
            // (A SoundFont's velocity goes as the gain's square root.)
            gain: t.gain * (vel * vel) as f32,
            tie: false,
            slur_out: false,
            beat: b.song_bar as f64 * b.beats + k.start.saturating_sub(b.start) as f64 / b.spb(),
            salt: seed ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            fx: Fx::NONE,
            seq,
            ..t
        });
        seq += 1;
    }
    manners
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Frame;
    use crate::live::horns::{Horns, Melody};
    use crate::live::{EngineConfig, Input, library};

    const RATE: u32 = 32_000;

    fn tapped(song: &str, seed: u64, feel: Option<Feel>, bpm: f32) -> (Vec<NoteEvent>, Vec<Bar>) {
        let mut song = library::load(song).unwrap();
        song.bpm = bpm;
        let mut e = Engine::with_config(&song, RATE, EngineConfig { seed, horns: Horns::NONE, ..EngineConfig::default() }).unwrap();
        e.tap(true);
        e.post(Input::LevelStart);
        e.post(Input::SetFreedom { lead: 0.7, comp: 0.7, bass: 0.7, drums: 0.7, dynamics: 0.5 });
        e.post(Input::ForceMelody(Some(Melody::Lead)));
        if feel.is_some() {
            e.post(Input::ForceFeel(feel));
        }
        let n = e.shape().bars as u64;
        let mut buf = [Frame::ZERO; 1024];
        let (mut out, mut bars) = (Vec::new(), BTreeMap::new());
        while e.beat_clock().position.bar < n {
            e.fill(&mut buf);
            out.extend(e.take_tapped());
            for b in e.state().upcoming.iter().filter(|b| b.slot.index < n) {
                bars.entry(b.slot.index).or_insert_with(|| Bar::of(&e, b));
            }
        }
        (out, bars.into_values().collect())
    }

    /// (start, end, note, bar) of channel `ch`.
    fn keys(evs: &[NoteEvent], ch: u8) -> Vec<(u64, u64, u8, u64)> {
        let mut v: Vec<_> = evs.iter().filter(|e| e.ch == ch).flat_map(|e| e.sound.notes().iter().map(|&n| (e.start, e.end, n, e.bar))).collect();
        v.sort_unstable();
        v
    }

    /// The bars the pianist played (not the ones left to the band).
    fn played(bars: &[Bar], manners: &[Option<Manner>]) -> Vec<u64> {
        bars.iter().zip(manners).filter(|(_, m)| m.is_some()).map(|(b, _)| b.index).collect()
    }

    /// Every manner plays, on its own feel, one pianist or two: keys on the keyboard, each let
    /// go before it's struck again, and the same take twice is the same.
    #[test]
    fn every_manner_plays() {
        for m in Manner::ALL {
            let feel = match m {
                Manner::Bossa | Manner::Montuno => Some(Feel::Bossa),
                Manner::Samba => Some(Feel::Samba),
                Manner::Rock => Some(Feel::Rock),
                Manner::Funk | Manner::Clav => Some(Feel::Funk),
                _ => Some(Feel::Swing),
            };
            let (evs, bars) = tapped("i_got_rhythm", 5, feel, 140.0);
            for one in [false, true] {
                let take = Take { one, manner: Some(m) };
                let mut a = evs.clone();
                let manners = comp(&mut a, &bars, RATE, 9, take);
                let on = played(&bars, &manners);
                assert!(on.len() * 2 > bars.len(), "{m:?} one={one}: only {} of {} bars", on.len(), bars.len());
                let mut k: Vec<_> = keys(&a, 1).into_iter().filter(|k| on.contains(&k.3)).collect();
                assert!(k.len() >= on.len(), "{m:?} one={one}: {} keys in {} bars", k.len(), on.len());
                assert!(k.iter().all(|k| (LO..=HI).contains(&(k.2 as i32)) && k.1 > k.0), "{m:?} one={one}: off the keyboard");
                k.sort_by_key(|k| (k.2, k.0));
                for w in k.windows(2) {
                    assert!(w[0].2 != w[1].2 || w[0].1 <= w[1].0, "{m:?} one={one}: {:?} still held at {:?}", w[0], w[1]);
                }
                let mut b = evs.clone();
                comp(&mut b, &bars, RATE, 9, take);
                assert_eq!(a, b, "{m:?} one={one}: not the same twice");
            }
        }
    }

    /// One pianist: the tune's keys and starts are as they were, no key is under both hands at
    /// once, and the comp reaches into the line's register some of the time, not most.
    #[test]
    fn one_pianist_has_one_keyboard() {
        let (mut over, mut under) = (0, 0);
        for (song, seed, bpm) in [("body_and_soul", 1, 70.0), ("sunny_side", 2, 130.0), ("sweet_georgia_brown", 3, 184.0), ("i_got_rhythm", 4, 230.0), ("st_louis_blues", 5, 110.0), ("embraceable_you", 6, 160.0)] {
            let (mut evs, bars) = tapped(song, seed, None, bpm);
            let strikes = |evs: &[NoteEvent]| keys(evs, 0).iter().map(|k| (k.0, k.2)).collect::<Vec<_>>();
            let before = strikes(&evs);
            let manners = comp(&mut evs, &bars, RATE, seed, Take { one: true, manner: None });
            assert_eq!(strikes(&evs), before, "{song}: the tune changed");
            let on = played(&bars, &manners);
            let lead = keys(&evs, 0);
            for c in keys(&evs, 1).iter().filter(|k| on.contains(&k.3)) {
                for l in lead.iter().filter(|l| l.0 < c.1 && c.0 < l.1) {
                    assert_ne!(l.2, c.2, "{song}: both hands on {l:?}, {c:?}");
                    if c.2 > l.2 { over += 1 } else { under += 1 }
                }
            }
        }
        assert!(over * 50 > under && over * 3 < under, "{over} keys over the line, {under} under");
    }

    /// Dense: chords of three keys and more, held into one another by the pedal on a ballad.
    #[test]
    fn a_ballad_rings() {
        let (evs, bars) = tapped("body_and_soul", 7, Some(Feel::Swing), 66.0);
        let ringing = |evs: &[NoteEvent]| {
            let k = keys(evs, 1);
            k.iter().map(|k| (k.1 - k.0) as f64).sum::<f64>() / bars.last().unwrap().end as f64
        };
        let mut a = evs.clone();
        comp(&mut a, &bars, RATE, 7, Take { one: true, manner: Some(Manner::Pads) });
        assert!(ringing(&a) > 3.0 && ringing(&a) > 1.8 * ringing(&evs), "{:.1} keys down on average, {:.1} before", ringing(&a), ringing(&evs));
    }

    /// Every voicing of every chord holds its third (or fourth) and seventh (a triad: its
    /// third), and only tones that belong.
    #[test]
    fn voicings_spell_their_chords() {
        for (q, _) in Quality::ALL {
            for next in [None, Some(Chord::new(5, Quality::Minor7)), Some(Chord::new(5, Quality::Maj7))] {
                for x in [0.0, 0.1, 0.4, 0.9] {
                    let c = Chord::new(0, q);
                    let t = Tones::of(c, next, x);
                    for kind in Kind::ALL {
                        let all = shapes(kind, c, t);
                        assert!(!all.is_empty(), "{q:?} {kind:?}");
                        for v in all {
                            let has = |p: i32| v.iter().any(|n| n.rem_euclid(12) == p);
                            assert!(v.windows(2).all(|w| w[0] < w[1]), "{q:?} {kind:?}: {v:?}");
                            assert!(has(t.third) || (kind == Kind::Shell && has(t.seventh)) || kind == Kind::Quartal, "{q:?} {kind:?}: {v:?} has no third");
                            let dominant = c.family() == Family::Dominant;
                            if dominant && !matches!(kind, Kind::Triad | Kind::Shell | Kind::Open) {
                                assert!(has(10), "{q:?} {kind:?}: {v:?} has no seventh");
                            }
                            // (A natural fifth or ninth never against its altered self.)
                            assert!(!(has(1) && has(2)) && !(kind != Kind::Triad && has(7) && has(8)), "{q:?} {kind:?}: {v:?} clashes");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_feel_and_meter_has_manners() {
        for feel in Feel::ALL {
            for (bpm, beats) in [(70.0, 4.0), (140.0, 4.0), (240.0, 4.0), (160.0, 3.0), (170.0, 5.0)] {
                assert!(Manner::choices(feel, bpm, beats, false).len() >= 3, "{feel:?} {bpm} {beats}");
            }
        }
        for m in Manner::ALL {
            assert_eq!(Manner::parse(m.slug()), Some(m));
        }
    }
}
