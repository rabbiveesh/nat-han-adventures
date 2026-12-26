//! A pianist who comps the way pianists do, for training stem separators (and for anyone who
//! plays the band through a real piano): a rewrite of a tapped take's piano part (channel 1;
//! see [`super::Engine::tap`]). The band's own comper ([`super::musician`]) writes for a chip:
//! two to four notes at once, short, one rhythm to a bar. [`comp`] plays the same chart as two
//! hands on a keyboard:
//!
//! - **Manners** ([`Manner`]): Charlestons starting anywhere in the bar, Red Garland's offbeats,
//!   two-bar conversations with the soloist, Bud Powell shells, pads with moving inner voices,
//!   stride, Erroll Garner's strummed quarters, McCoy Tyner's fourths over a low fifth, rolled
//!   tenths, broken chords, Barry Harris's sixth and
//!   diminished pairs, locked hands, church triads with crushed notes and tremolos, and the
//!   bossa, samba, montuno, rock and funk ones, big-band riffs, a counter-line over the tune, a walking left hand, and a hymn, an offbeat
//!   and a vamp after Keith Jarrett, and changes struck an 8th early and held over, after Bill Evans.
//!   One to an 8-bar section, sometimes only half of it (accompanists change tack every few bars).
//! - **Voicings** ([`Kind`]): rootless and shell left hands, two-handed spreads, fourths, upper
//!   structures, clusters, Garland's octaves; tensions by the chord and where it resolves; each
//!   led from the last by the smallest moves, and struck again in another inversion.
//! - **Motion** inside a held chord: suspensions resolving (4-3, 9-8, 7-6), line clichés, and an
//!   inner voice walking toward a guide tone of the next chord, which the next voicing takes up.
//! - **Anticipation**: a chord on the upbeat before a change is the coming one, over the bar line
//!   or in the middle of the bar, and the pedal changes with it.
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
use super::pocket;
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
    /// Barry Harris: sixth and diminished chords by turns, every voice a step up or down the
    /// sixth-diminished scale.
    Harris,
    /// A short riff on the chords' tops, over and over, as a big band's section backs a soloist.
    Riffs,
    /// A slow line moving by step above the tune, left-hand chords below.
    Counter,
    /// The left hand walks the bass, the right comps on the upbeats (one pianist: walking
    /// tenths under the line).
    Walk,
    /// After Keith Jarrett. Slow: a hymn in four parts, a middle voice leaning on its neighbour on
    /// 2 or 4, a tenor line in the tune's rests. In time: short chords off the third or seventh,
    /// nearly all off the beat, and long stretches with no left hand at all. In a straight feel: a
    /// rocking open-fifth vamp under gospel triads.
    Jarrett,
    /// After Bill Evans: the change comes an 8th early, on the "and" before it, and rings over the
    /// beat (and the bar line) while a voice inside moves; in time, some are let go short and a
    /// phrase of dotted quarters crosses the bar.
    Evans,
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
    pub const ALL: [Manner; 24] = [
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
        Manner::Harris,
        Manner::Riffs,
        Manner::Counter,
        Manner::Walk,
        Manner::Jarrett,
        Manner::Evans,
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
            Manner::Harris => "harris",
            Manner::Riffs => "riffs",
            Manner::Counter => "counter",
            Manner::Walk => "walk",
            Manner::Jarrett => "jarrett",
            Manner::Evans => "evans",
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
            Feel::Swing if (beats - 4.0).abs() > 1e-9 => vec![Conversation, Conversation, Evans, Evans, Pads, Quartal, Tenths, Shells],
            // A ballad: the pedal, both hands wide.
            Feel::Swing if bpm < 110.0 => vec![Pads, Pads, Tenths, Tenths, Harris, Counter, Jarrett, Jarrett, Evans, Evans, Broken, Stride, Conversation, Church],
            Feel::Swing if bpm < 210.0 => vec![Conversation, Conversation, Conversation, Charleston, Charleston, Garland, Garland, Shells, Pads, Stride, Garner, Quartal, Church, Harris, Riffs, Counter, Walk, Jarrett, Evans, Evans],
            // Too fast to stride.
            Feel::Swing => vec![Conversation, Conversation, Charleston, Garland, Shells, Shells, Quartal, Pads, Riffs, Evans],
            Feel::Bossa => vec![Bossa, Bossa, Bossa, Broken, Pads, Counter, Montuno, Evans],
            Feel::Samba => vec![Samba, Samba, Samba, Montuno, Bossa],
            Feel::Rock => vec![Rock, Rock, Church, Jarrett, Jarrett, Broken, Pads],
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
            Manner::Jarrett => if bpm < 150.0 { 0.85 } else { 0.1 },
            Manner::Evans => 0.2 + 0.7 * slow,
            Manner::Quartal => 0.7,
            Manner::Church | Manner::Rock => 0.35 + 0.3 * slow,
            Manner::Stride | Manner::Bossa | Manner::Locked | Manner::Harris | Manner::Counter | Manner::Conversation => 0.12 + 0.5 * slow,
            Manner::Funk | Manner::Clav | Manner::Samba | Manner::Garner | Manner::Walk | Manner::Riffs => 0.03,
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

/// Barry Harris's sixth-diminished scale of a chord: its sixth chord's four notes and, between
/// them, the diminished seventh's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SixDim {
    /// Pitch classes, each sorted.
    sixth: [i32; 4],
    dim: [i32; 4],
}

impl SixDim {
    /// Major: its sixth. A minor seventh is the relative major's sixth, a half diminished the
    /// minor sixth on its third. A dominant keeps its seventh; altered, the minor sixth a half
    /// step up.
    fn of(c: Chord, altered: bool) -> SixDim {
        let r = c.root as i32;
        let (root, sixth) = match c.quality {
            Quality::Minor7 => (r + 3, [0, 4, 7, 9]),
            Quality::HalfDim => (r + 3, [0, 3, 7, 9]),
            Quality::Dim7 => (r, [0, 3, 6, 9]),
            Quality::Sus4 => (r + 10, [0, 4, 7, 9]),
            _ => match c.family() {
                Family::Dominant if altered => (r + 1, [0, 3, 7, 9]),
                Family::Dominant | Family::Aug => (r, [0, 4, 7, 10]),
                Family::Minor => (r, [0, 3, 7, 9]),
                _ => (r, [0, 4, 7, 9]),
            },
        };
        let on = |x: [i32; 4]| {
            let mut v = x.map(|i| (root + i).rem_euclid(12));
            v.sort_unstable();
            v
        };
        SixDim { sixth: on(sixth), dim: on([2, 5, 8, 11]) }
    }

    fn has(&self, note: i32) -> bool {
        let p = note.rem_euclid(12);
        self.sixth.contains(&p) || self.dim.contains(&p)
    }

    /// `note` (on the scale) moved `steps` along it.
    fn step(&self, note: i32, steps: i32) -> i32 {
        let mut n = note;
        for _ in 0..steps.abs() {
            n += steps.signum();
            while !self.has(n) {
                n += steps.signum();
            }
        }
        n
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

/// Two-bar riffs: (beat, length, steps of the mode from the riff's home).
type Riff = [&'static [(f64, f64, i32)]; 2];
const RIFFS: &[Riff] = &[
    [&[(0.0, 0.4, 0), (0.5, 0.4, 1), (1.5, 1.5, 0)], &[(0.0, 0.4, 0), (0.5, 0.4, 1), (1.5, 0.4, -1), (2.5, 1.0, 0)]],
    [&[(1.5, 0.4, 2), (2.5, 0.4, 1), (3.5, 0.4, 0)], &[(1.5, 0.4, 0), (2.5, 1.2, -1)]],
    [&[(0.5, 0.4, 0), (1.0, 0.4, 0), (2.5, 1.0, 2)], &[(0.5, 0.4, 0), (1.0, 0.9, 1)]],
    [&[(0.0, 1.8, 0), (2.0, 1.8, 1)], &[(0.0, 1.8, 2), (2.0, 0.4, 1), (3.0, 0.8, 0)]],
];

/// Up to `n` of `c`'s tones close under `top` (none a half step off it), low to high.
fn under(c: Chord, top: i32, n: usize) -> Vec<i32> {
    let t = Tones::of(c, None, 0.9);
    let mut v: Vec<i32> = [t.third, t.fifth, t.seventh, t.ninth].iter().map(|x| top - (top - c.root as i32 - x).rem_euclid(12)).filter(|x| top - x >= 2).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v.dedup();
    v.truncate(n);
    v.reverse();
    v
}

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
    /// Inner voices moved: when, from which key, to which (the pedal changes with them).
    moves: Vec<(u64, i32, i32)>,
    /// Chords struck ahead of their change (the pedal changes with them, not on the beat).
    pushes: Vec<u64>,
    /// The bar whose first chord the bar before struck, held over the bar line ([`Manner::Evans`]).
    over: Option<usize>,
    /// The take's seed (the comp's slow wander about its spot: [`pocket::wander`]).
    seed: u64,
    /// The counter-line's last note ([`Manner::Counter`]).
    counter: Option<i32>,
    /// The key an inner voice is walking to: the next voicing's, if it can.
    aim: Option<i32>,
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

    /// Bar `i`'s chord at `beat`; in the 8th before a change, the coming one (anticipated), in
    /// the middle of the bar as over the bar line.
    fn chord(&self, i: usize, beat: f64) -> Option<Chord> {
        let b = &self.bars[i];
        if beat >= b.beats - 0.5 - 1e-9
            && let Some(n) = self.bars.get(i + 1).and_then(|n| n.chord_at(0.0))
        {
            return Some(n);
        }
        b.chord_at(if beat.rem_euclid(1.0) >= 0.5 - 1e-9 { beat + 0.5 } else { beat })
    }

    /// Note a strike at `beat` that is ahead of its chord's change.
    fn pushed(&mut self, i: usize, beat: f64) {
        if self.chord(i, beat) != self.bars[i].chord_at(beat) {
            self.pushes.push(self.at(i, beat));
        }
    }

    /// When the pedal changes for the change at `t`: with the chord, if it was struck ahead.
    fn change(&self, t: u64, spb: f64) -> u64 {
        let from = t.saturating_sub((0.6 * spb) as u64);
        self.pushes.iter().copied().filter(|&p| p >= from && p < t).min().unwrap_or(t)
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
        let aim = self.aim.take();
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
                if aim.is_some_and(|a| v.contains(&a)) {
                    cost -= 6.0;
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
        // (Across 300 trio recordings pianists sit 6% of a beat behind the drums, 4.5% behind the
        // bass: Cheston et al., "Rhythmic qualities of jazz improvisation...", 2024.)
        let lag = (0.05 * spb).min(self.ms(26.0));
        let late = lag + self.between(-4.0, 4.0) + self.between(-3.5, 3.5);
        // And the spot itself wanders, over tens of seconds, as each of the band's does.
        let t0 = self.at(i, beat);
        let wander = pocket::wander(self.seed, 1, self.sr, t0) * if self.bars[i].feel == Feel::Swing { 1.0 } else { 0.5 };
        let at = (t0 as f64 + late + self.ms(wander)).max(0.0);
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
        self.pushed(i, beat);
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

    /// Strike the chord that is due at beat `due` an 8th ahead of it, and hold it over for its
    /// `len` beats (in time, sometimes let go short). False if there is none.
    fn push(&mut self, i: usize, due: f64, len: f64) -> bool {
        let p = due - 0.5;
        if self.chord(i, p).is_none() {
            return false;
        }
        let k = self.evans_kind(i, p);
        let hold = if self.bpm >= 130.0 && self.rng.chance(0.3) { 0.45 } else { 0.5 + len };
        self.chord_hit(i, p, k, touch(hold, 0.94));
        true
    }

    fn evans_kind(&mut self, i: usize, beat: f64) -> Kind {
        if self.both(i, beat, 0.5) { self.pick(&[Kind::Rootless, Kind::Cluster, Kind::Spread, Kind::Upper]) } else { self.pick(&[Kind::Rootless, Kind::Rootless, Kind::Cluster, Kind::Three]) }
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
                // A chord held long enough may come in suspended.
                if len >= 1.2 && self.rng.chance(0.3) {
                    let after = if len >= 1.8 { 1.0 } else { 0.5 };
                    self.suspend(i, beat, beat + after, beat + len);
                }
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
            Manner::Harris => {
                for (at, len, _) in changes {
                    if len >= 2.0 {
                        self.pairs(i, at, at + len);
                    } else {
                        let k = self.kind(i, at, len);
                        self.chord_hit(i, at, k, touch(len * 0.9, 0.9));
                    }
                }
            }
            Manner::Jarrett if feel != Feel::Swing => {
                for (at, len, c) in changes {
                    let low = Self::near(c.bass_pc() as i32, 41.0);
                    let five = low + if matches!(c.family(), Family::HalfDim | Family::Dim) { 6 } else { 7 };
                    // The vamp: root, fifth, octave, fifth, rocking in 8ths, the push on the "and" of 2.
                    for k in 0..(len * 2.0) as usize {
                        let p = at + k as f64 * 0.5;
                        let n = [low, five, low + 12, five][k % 4];
                        if k % 4 != 2 || self.rng.chance(0.8) {
                            self.strike(i, p, &[n], Touch { layer: 1, ..touch(0.55, if k % 8 == 0 || k % 8 == 3 { 1.0 } else { 0.76 }) });
                        }
                    }
                    let v = self.voice(Kind::Triad, c, None, self.center + 5.0, None);
                    // The IV over the same root, falling back.
                    let four: Vec<i32> = v.iter().map(|&n| match (n - c.root as i32).rem_euclid(12) { 3 | 4 => n - (n - c.root as i32).rem_euclid(12) + 5, 7 => n + 2, _ => n }).collect();
                    let hits: &[(f64, bool, f64)] = if side == 0 { &[(0.0, false, 1.4), (1.5, true, 0.9), (2.5, false, 1.4)] } else { &[(0.5, false, 0.9), (1.5, true, 0.4), (2.0, false, 1.0), (3.5, false, 0.5)] };
                    for &(p, up, l) in hits.iter().filter(|h| h.0 < len) {
                        self.strike(i, at + p, if up { &four } else { &v }, touch(l, 0.95));
                    }
                    self.prev = v;
                }
            }
            Manner::Jarrett if self.bpm < 115.0 => {
                for (at, len, c) in changes {
                    let low = Self::near(c.bass_pc() as i32, 40.0);
                    self.strike(i, at, &[low], Touch { layer: 1, ..touch(len, 0.92) });
                    let k = if self.both(i, at, 0.5) { self.pick(&[Kind::Spread, Kind::Rootless]) } else { self.pick(&[Kind::Rootless, Kind::Three]) };
                    self.chord_hit(i, at, k, Touch { roll: 12.0, ..touch(len, 0.8) });
                    // The middle leans on 2 or on 4, and comes home if there's time.
                    if len >= 2.0 {
                        let p = at + if len >= 4.0 && self.rng.chance(0.4) { 3.0 } else { 1.0 };
                        if !self.rng.chance(0.4) || !self.suspend(i, at, p, at + len) {
                            self.neighbour(i, p, at + len);
                        }
                    }
                    if let Some((a, z)) = self.rest(i, 1.5).filter(|x| x.0 >= at && x.0 < at + len) {
                        self.tenor(i, a, z.min(at + len), c);
                    }
                }
            }
            Manner::Jarrett => {
                // Whole bars with the left hand in his lap.
                let hits: &[(f64, f64)] = if self.rng.chance(if self.take.one { 0.35 } else { 0.15 }) {
                    &[]
                } else if self.rng.chance(0.12) {
                    // Dotted quarters, off the beat: the climax.
                    &[(0.5, 1.2), (2.0, 1.2), (3.5, 0.9)]
                } else {
                    self.pick(&[&[(1.5, 0.3)][..], &[(0.5, 0.3), (2.5, 0.3)], &[(2.5, 0.3), (3.5, 1.4)], &[(1.5, 0.3), (3.5, 0.3)], &[(0.5, 0.3)], &[(3.5, 2.2)]])
                };
                for &(p, len) in hits.iter().filter(|h| h.0 < beats) {
                    let k = self.pick(&[Kind::Rootless, Kind::Rootless, Kind::Three, Kind::Guide]);
                    self.chord_hit(i, p, k, touch(len, 1.0));
                }
            }
            Manner::Evans => {
                let slow = self.bpm < 130.0;
                // Is this chord down already, struck by the 8th before it?
                let mut down = self.over.take() == Some(i);
                if !slow && four && changes.len() == 1 && !down && self.rng.chance(0.2) {
                    // Dotted quarters, off the beat and over the bar line.
                    for p in [0.5, 2.0] {
                        let k = self.evans_kind(i, p);
                        self.chord_hit(i, p, k, touch(1.2, 0.98));
                    }
                    self.over = self.push(i, beats, beats).then_some(i + 1);
                    return;
                }
                for (k, &(at, len, c)) in changes.iter().enumerate() {
                    let end = at + len;
                    // The next change, and how long it lasts.
                    let next = match changes.get(k + 1) {
                        Some(n) => Some((n.2, n.1)),
                        None => self.bars.get(i + 1).filter(|n| !n.arranged && !n.rest && (self.take.one || !n.band)).and_then(|n| Some((n.chord_at(0.0)?, n.chords.get(1).map_or(n.beats, |c| c.0)))),
                    };
                    let ahead = next.filter(|n| len >= 1.0 && self.rng.chance(if n.0 != c { 0.88 } else { 0.35 }));
                    let to = if ahead.is_some() { end - 0.5 } else { end };
                    // Held, or (in time) let go and answered.
                    let mut from = at;
                    if !down {
                        // (The same chord again waits for an upbeat.)
                        let again = at == 0.0 && i > 0 && self.bars[i - 1].chords.last().is_some_and(|x| x.1 == c);
                        from = if again && len >= 3.0 { self.pick(&[0.5, 1.5]) } else { at };
                        let k = self.evans_kind(i, from);
                        self.chord_hit(i, from, k, touch(to - from, 0.86));
                    }
                    if to - from >= 1.9 && (slow || self.rng.chance(0.6)) {
                        self.motion(i, from, to);
                    } else if len >= 3.0 && self.rng.chance(0.5) {
                        let p = at + self.pick(&[1.5, 2.0]);
                        let k = self.evans_kind(i, p);
                        self.chord_hit(i, p, k, touch(0.4, 0.8));
                    }
                    if slow && self.take.one && len >= 2.0 && self.rng.chance(0.5) {
                        // The root comes on the beat, under the chord already ringing.
                        self.strike(i, at, &[Self::near(c.bass_pc() as i32, 40.0)], Touch { layer: 1, ..touch(to - at, 0.82) });
                    }
                    down = ahead.is_some_and(|n| self.push(i, end, n.1));
                }
                self.over = down.then_some(i + 1);
            }
            Manner::Riffs => {
                let riff = RIFFS[fig.riff];
                for &(p, len, step) in riff[side].iter().filter(|x| x.0 < beats) {
                    let Some(c) = self.chord(i, p) else { continue };
                    self.pushed(i, p);
                    // Its shape holds from chord to chord; its notes bend to each.
                    let scale = Harm::new(c).scale;
                    let top = scale.step(scale.snap((self.center + 13.0) as u8), step) as i32;
                    let mut v = under(c, top, 3);
                    v.push(top);
                    if self.both(i, p, len) {
                        v.insert(0, top - 12);
                        v.sort_unstable();
                        v.dedup();
                    } else {
                        v.iter_mut().for_each(|n| *n -= 12);
                    }
                    self.strike(i, p, &v, touch(len, 0.98));
                    self.prev = v;
                }
            }
            Manner::Counter => {
                for (at, len, c) in changes {
                    let k = self.pick(&[Kind::Rootless, Kind::Three, Kind::Open]);
                    self.chord_hit(i, at, k, touch(len, 0.8));
                    self.above(i, at, at + len, c);
                }
            }
            Manner::Walk => {
                let next = self.bars.get(i + 1).and_then(|n| n.chord_at(0.0));
                let mut last = 0;
                for q in 0..beats as usize {
                    let p = q as f64;
                    let Some(c) = b.chord_at(p) else { continue };
                    let ahead = if p + 1.0 < beats { b.chord_at(p + 1.0) } else { next };
                    let (r, scale) = (c.root as i32, Harm::new(c).scale);
                    let new = q == 0 || chords.iter().any(|x| (x.0 - p).abs() < 1e-9);
                    let n = match ahead.filter(|a| *a != c) {
                        _ if new => Self::near(c.bass_pc() as i32, 43.0),
                        // A half step into the next root.
                        Some(a) => Self::near(a.bass_pc() as i32, 43.0) + self.pick(&[-1, 1]),
                        None if q % 2 == 0 => Self::near(r + Tones::of(c, None, 0.9).fifth, last as f64),
                        None => scale.step(scale.snap(last as u8), self.pick(&[-1, 1])) as i32,
                    };
                    last = n;
                    let mut low = vec![n];
                    if self.take.one && (new || q == 2) {
                        // The tenth over it, from the chord.
                        let third = if scale.contains(((n + 16) % 12) as u8) { 16 } else { 15 };
                        low.push(n + third);
                    }
                    let roll = if low.len() > 1 { 20.0 } else { 0.0 };
                    self.strike(i, p, &low, Touch { roll, layer: 1, ..touch(0.95, if q % 2 == 1 { 0.95 } else { 0.9 }) });
                }
                let ups: &[f64] = self.pick(&[&[0.5, 2.5][..], &[1.5, 3.5], &[1.5], &[0.5, 1.5, 3.5]]);
                for &p in ups.iter().filter(|p| **p < beats) {
                    if self.both(i, p, 0.5) {
                        let k = self.pick(&[Kind::Rootless, Kind::Three, Kind::Cluster]);
                        self.chord_hit(i, p, k, touch(0.4, 0.95));
                    }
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
                        self.motion(i, p, at + len);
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
                        // Broken stride: the chord an 8th late, held.
                        let (p, len) = if fig.sparse && four && self.rng.chance(0.7) { (p + 0.5, 0.45) } else { (p, 0.5) };
                        self.chord_hit(i, p, k, touch(len, 0.88));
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
                        let step = if self.prev[0] < self.center as i32 - 8 { 1 } else if self.prev[0] > self.center as i32 - 2 || self.rng.chance(0.5) { -1 } else { 1 };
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
                        self.motion(i, p, at + len);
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
                    self.pushed(i, p);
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
        // Sometimes what the line just said: its last notes' rhythm, in chords.
        let said = if self.rng.chance(0.4) { self.said(i, a) } else { Vec::new() };
        let fig: &[(f64, f64)] = self.pick(&[&[(0.0, 0.4), (0.5, 0.9)][..], &[(0.0, 0.4), (1.0, 0.4), (1.5, 0.6)], &[(0.0, 1.2)], &[(0.5, 0.4), (1.0, 0.8)]]);
        let fig = if said.len() >= 2 { &said[..] } else { fig };
        let from = self.at(i, p0);
        self.keys.retain(|k| k.bar != i || k.start < from);
        for &(p, len) in fig {
            if p0 + p < z - 0.25 && p0 + p < self.bars[i].beats {
                let k = self.pick(&Kind::BOTH);
                self.chord_hit(i, p0 + p, k, touch(len, 1.12));
            }
        }
    }

    /// The rhythm of the line's last notes before beat `a` of bar `i`: (beat from the first,
    /// length), on the 8ths.
    fn said(&self, i: usize, a: f64) -> Vec<(f64, f64)> {
        let b = &self.bars[i];
        let end = b.start as f64 + (a + 0.1) * b.spb();
        let k = self.lead.partition_point(|l| (l.0 as f64) < end);
        let mut on: Vec<f64> = Vec::new();
        for l in self.lead[..k].iter().rev().take(6) {
            let p = ((l.0 as f64 - b.start as f64) / b.spb() * 2.0).round() / 2.0;
            if a - p > 3.0 || on.len() == 3 {
                break;
            }
            if on.last() != Some(&p) {
                on.push(p);
            }
        }
        on.reverse();
        let Some(&first) = on.first() else { return Vec::new() };
        (0..on.len()).map(|k| (on[k] - first, on.get(k + 1).map_or(0.8, |n| (n - on[k]) * 0.8))).collect()
    }

    /// A middle voice leans on the scale note beside it at `p` and comes back a beat later (or
    /// stays, out of time), before `to`.
    fn neighbour(&mut self, i: usize, p: f64, to: f64) {
        if p > to - 0.4 || self.prev.len() < 3 {
            return;
        }
        let Some(c) = self.chord(i, p) else { return };
        let scale = Harm::new(c).scale;
        let k = 1 + self.rng.below(self.prev.len() - 2);
        let n = self.prev[k];
        let m = scale.step(scale.snap(n as u8), if self.rng.chance(0.5) { -1 } else { 1 }) as i32;
        if !(1..=2).contains(&(m - n).abs()) || self.prev.contains(&m) {
            return;
        }
        self.slide(i, p, n, m, to);
        if p + 1.0 <= to - 0.4 {
            self.slide(i, p + 1.0, m, n, to);
        }
    }

    /// A few notes stepping through the mode in the tenor, in the tune's rest `a..z`.
    fn tenor(&mut self, i: usize, a: f64, z: f64, c: Chord) {
        let scale = Harm::new(c).scale;
        let mut n = scale.snap(self.pick(&[50, 52, 55])) as i32;
        let dir = self.pick(&[-1, 1]);
        let mut p = (a + 0.25).ceil();
        while p < z - 0.25 {
            let len = if self.rng.chance(0.6) { 0.5 } else { 1.0 };
            self.strike(i, p, &[n], Touch { layer: 6, ..touch(len, 0.95) });
            n = scale.step(n as u8, if self.rng.chance(0.75) { dir } else { -dir }) as i32;
            p += len;
        }
    }

    /// One note of a slow line above the tune, `from..to` over `c`: a chord colour a step or so
    /// from the line's last, and maybe a passing note on.
    fn above(&mut self, i: usize, from: f64, to: f64, c: Chord) {
        let (a, z) = (self.at(i, from), self.at(i, to));
        let under: Vec<i32> = self.lead.iter().filter(|l| l.0 < z && l.1 > a).map(|l| l.2).collect();
        let top = under.iter().copied().max().unwrap_or(67);
        // (One pianist: the same hand plays both, so within its reach, and not over a run.)
        let low = under.iter().copied().min().unwrap_or(67);
        let reach = if self.take.one { low + 14 } else { HI - 4 };
        if self.take.one && under.len() > 4 {
            return;
        }
        let last = self.counter.unwrap_or(top + 5);
        let t = Tones::of(c, None, 0.9);
        let r = c.root as i32;
        let own = [t.third, t.seventh, t.ninth, t.fifth].map(|x| (r + x) % 12);
        let Some(n) = (top + 3..=reach).filter(|n| own.contains(&(n % 12))).min_by_key(|n| (n - last).abs() * 2 + (*n == last) as i32) else { return };
        let step = Harm::new(c).scale.step(n as u8, if self.rng.chance(0.6) { -1 } else { 1 }) as i32;
        let turn = to - from >= 2.0 && step > top + 1 && step <= reach && self.rng.chance(0.5);
        let mid = if turn { from + (to - from) * 0.5 } else { to };
        self.strike(i, from, &[n], Touch { layer: 6, ..touch(mid - from, 0.95) });
        if turn {
            self.strike(i, mid, &[step], Touch { layer: 6, ..touch(to - mid, 0.85) });
            let t = self.at(i, mid);
            self.moves.push((t, n, step));
        }
        self.counter = Some(if turn { step } else { n });
    }

    /// The left hand lands with the right (one pianist): on a phrase's last note, off the beat,
    /// a chord under it.
    fn accents(&mut self, manners: &[Option<Manner>]) {
        for l in 0..self.lead.len() {
            let (start, end, mel) = self.lead[l];
            let i = self.bars.partition_point(|b| b.start <= start).saturating_sub(1);
            if !matches!(manners[i], Some(Manner::Conversation | Manner::Shells | Manner::Charleston)) {
                continue;
            }
            let b = &self.bars[i];
            let spb = b.spb();
            let beat = start.saturating_sub(b.start) as f64 / spb;
            let rests = self.lead.get(l + 1).is_none_or(|n| n.0 as f64 > end as f64 + 0.6 * spb);
            if !rests || beat >= b.beats || !(0.3..0.85).contains(&beat.fract()) || !self.rng.chance(0.4) {
                continue;
            }
            // (Not on top of a chord of its own.)
            let near = (0.45 * spb) as u64;
            if self.keys.iter().any(|k| k.start + near > start && k.start < start + near) {
                continue;
            }
            let Some(c) = self.chord(i, beat) else { continue };
            let next = self.next_chord(i, beat);
            self.prev.clear();
            let v = self.voice(Kind::Rootless, c, next, 57.0, Some(mel));
            let at = start as f64 + self.between(0.0, 10.0);
            self.strike_at(i, at, 0.4 * spb, &v, touch(0.0, 1.05));
        }
    }

    /// Something moves inside the chord just struck at `from` while the rest holds to `to`
    /// (beats of bar `i`): a suspension, a line cliché, or a voice on its way to the next chord.
    fn motion(&mut self, i: usize, from: f64, to: f64) {
        let x = self.rng.f();
        if x < 0.4 && self.suspend(i, from, from + 1.0, to) {
            return;
        }
        if x < 0.8 && !self.cliche(i, from, to) {
            self.lead_on(i, from, to);
        }
    }

    /// The finger on `old` moves to `new` at beat `p`, held to `to`.
    fn slide(&mut self, i: usize, p: f64, old: i32, new: i32, to: f64) {
        let t = self.at(i, p);
        for k in self.keys.iter_mut().rev().take(16).filter(|k| k.note == old && k.end > t) {
            k.end = t.max(k.start + 1);
        }
        self.strike(i, p, &[new], Touch { layer: 3, ..touch(to - p, 0.8) });
        self.moves.push((t, old, new));
        for n in self.prev.iter_mut().filter(|n| **n == old) {
            *n = new;
        }
        self.prev.sort_unstable();
    }

    /// The chord just struck at `from` comes in suspended and resolves at `p`: the fourth for
    /// the third, the ninth for the root, or the seventh for the sixth. False if it can't.
    fn suspend(&mut self, i: usize, from: f64, p: f64, to: f64) -> bool {
        let Some(c) = self.chord(i, from) else { return false };
        if p > to - 0.4 || c.quality == Quality::Sus4 {
            return false;
        }
        let minor = matches!(c.family(), Family::Minor | Family::HalfDim | Family::Dim);
        let (r, strike) = (c.root as i32, self.strikes);
        let (a, z) = (self.at(i, from), self.at(i, p));
        // (interval, how far above it hangs)
        let mut options = vec![if minor { (3, 2) } else { (4, 1) }];
        if !matches!(c.family(), Family::Dominant | Family::Dim) {
            options.push((0, 2));
            options.push((9, if minor { 1 } else { 2 }));
        }
        for (iv, up) in options {
            let Some(k) = self.keys.iter().rposition(|k| k.strike == strike && (k.note - r).rem_euclid(12) == iv) else { continue };
            let n = self.keys[k].note;
            // Room for it: no key in the way, no rub with another, and the tune not already on
            // the note it resolves to.
            let clear = self.prev.iter().all(|&x| x == n || (x - n - up).abs() > 1);
            let tune = self.lead.iter().any(|l| l.0 < z && l.1 > a && (l.2 - n) % 12 == 0);
            if clear && !tune && self.prev.contains(&n) {
                self.keys[k].note = n + up;
                for x in self.prev.iter_mut().filter(|x| **x == n) {
                    *x = n + up;
                }
                self.slide(i, p, n + up, n, to);
                return true;
            }
        }
        false
    }

    /// A line cliché through a chord of a bar or more, a note a beat: down from a minor chord's
    /// root (or its seventh) to the sixth, or a major chord's fifth up to the sixth and back.
    fn cliche(&mut self, i: usize, from: f64, to: f64) -> bool {
        let Some(c) = self.chord(i, from) else { return false };
        let (from_iv, steps): (&[i32], &[i32]) = match c.family() {
            Family::Minor => (&[0, 11, 10], &[-1, -1, -1]),
            Family::Major => (&[7], &[1, 1, -1]),
            _ => return false,
        };
        if to - from < 3.5 {
            return false;
        }
        let Some((mut n, iv)) = self.prev.iter().rev().map(|&n| (n, (n - c.root as i32).rem_euclid(12))).find(|x| from_iv.contains(&x.1)) else { return false };
        let steps = if c.family() == Family::Minor { &steps[..(iv + 12 - 9) as usize % 12] } else { steps };
        let mut moved = false;
        for (k, d) in steps.iter().enumerate() {
            let p = from + 1.0 + k as f64;
            if p > to - 0.4 || self.prev.contains(&(n + d)) {
                break;
            }
            self.slide(i, p, n, n + d, to);
            n += d;
            moved = true;
        }
        moved
    }

    /// An inner voice passes toward the next chord's third or seventh, a whole step or a minor
    /// third off, on the chord's last beat; the next voicing lands on it if it can.
    fn lead_on(&mut self, i: usize, from: f64, to: f64) {
        let (Some(c), Some(next)) = (self.chord(i, from), self.next_chord(i, from)) else { return };
        // (Only into the very next change.)
        if self.chord(i, to) != Some(next) || self.prev.len() < 3 {
            return;
        }
        let t = Tones::of(next, None, 0.9);
        let goals = [t.third, t.seventh].map(|x| (next.root as i32 + x).rem_euclid(12));
        let scale = Harm::new(c).scale;
        for k in 0..self.prev.len() - 1 {
            let n = self.prev[k];
            for d in [-2, 2, -3, 3] {
                if !goals.contains(&(n + d).rem_euclid(12)) {
                    continue;
                }
                let dir: i32 = if d < 0 { -1 } else { 1 };
                // By the scale's note between, or the half step next to the goal.
                let mid = (1..d.abs()).map(|x| n + dir * x).find(|m| scale.contains((m % 12) as u8)).unwrap_or(n + d - dir);
                let p = to - 1.0;
                if p < from + 0.5 || self.prev.contains(&mid) {
                    continue;
                }
                self.slide(i, p, n, mid, to);
                self.aim = Some(n + d);
                return;
            }
        }
    }

    /// Barry Harris's movement over one chord, `from..to`: its sixth chord, then the diminished
    /// and the sixth by turns, all four voices a step along the sixth-diminished scale, ending
    /// on a sixth.
    fn pairs(&mut self, i: usize, from: f64, to: f64) {
        let Some(c) = self.chord(i, from) else { return };
        let altered = Tones::of(c, self.next_chord(i, from), 0.9).altered;
        let six = SixDim::of(c, altered);
        // Close around the middle, or drop 2 with both hands.
        let drop = self.both(i, from, 1.0) && self.rng.chance(0.6);
        let center = self.center + if drop { 3.0 } else { 0.0 };
        let mut best = (f64::MAX, Vec::new());
        for low in (LO + 12)..70 {
            if !six.sixth.contains(&(low % 12)) {
                continue;
            }
            let mut v = vec![low];
            while v.len() < 4 {
                v.push(six.step(v[v.len() - 1], 2));
            }
            if drop {
                v[2] -= 12;
                v.sort_unstable();
            }
            let mean = v.iter().sum::<i32>() as f64 / 4.0;
            let led = self.prev.last().map_or(0.0, |p| 0.4 * (p - v[3]).abs() as f64);
            let cost = (mean - center).abs() + led + self.rng.f();
            if cost < best.0 {
                best = (cost, v);
            }
        }
        let mut v = best.1;
        // Over a dominant, the shape floats up in minor thirds: its diminished's four dominants.
        let float = c.family() == Family::Dominant && altered && self.rng.chance(0.6);
        // The outer voices part, sixth and diminished by turns still.
        let part = !float && drop && self.rng.chance(0.3);
        let every = if self.bpm < 150.0 && self.rng.chance(0.5) { 0.5 } else { 1.0 };
        let most = ((to - from) / every) as usize;
        // An odd number of chords: sixth, dim, sixth...
        let n = if most.is_multiple_of(2) { most - 1 } else { most }.min(if float || part { 3 } else { self.pick(&[3, 5, 5]) });
        let mean = v.iter().sum::<i32>() as f64 / 4.0;
        let mut dir = if mean > center + 2.0 { -1 } else if mean < center - 2.0 { 1 } else { self.pick(&[-1, 1]) };
        for k in 0..n {
            if k > 0 {
                if k == 2 && n == 5 && self.rng.chance(0.3) {
                    dir = -dir;
                }
                v = v.iter().enumerate().map(|(j, &x)| if float { x + 3 } else { six.step(x, if part { if j < 2 { -1 } else { 1 } } else { dir }) }).collect();
                // (Every voice moves, so the pedal does.)
                let t = self.at(i, from + k as f64 * every);
                self.moves.push((t, 0, 0));
            }
            let p = from + k as f64 * every;
            let mel = self.lead_at(self.at(i, p));
            let hit: Vec<i32> = v.iter().copied().filter(|x| mel.is_none_or(|m| !matches!((x - m).abs(), 1 | 13))).collect();
            let len = if k + 1 == n { to - p } else { every };
            // A note borrowed from the other chord, resolving into this one.
            let late = v[1 + self.rng.below(2)];
            let lent = six.step(late, 1);
            let clear = hit.contains(&late) && hit.iter().all(|&x| x == late || (x - lent).abs() > 1) && (lent - late) <= 2;
            self.prev = hit.clone();
            if !float && len >= 1.0 && k % 2 == 0 && clear && self.rng.chance(0.35) {
                let hit: Vec<i32> = hit.iter().map(|&x| if x == late { lent } else { x }).collect();
                self.prev = hit.clone();
                self.strike(i, p, &hit, touch(len, 0.92));
                self.slide(i, p + 0.5, lent, late, p + len);
            } else {
                self.strike(i, p, &hit, touch(len, if k % 2 == 0 { 0.92 } else { 0.84 }));
            }
        }
        self.prev = v;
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
            let six = SixDim::of(c, false);
            if locked && len < 0.9 && six.has(mel) {
                // The line's own sixth or diminished (a long note keeps the chord's colours).
                let own = if six.sixth.contains(&(mel % 12)) { six.sixth } else { six.dim };
                pcs = own.map(|p| (p - c.root as i32).rem_euclid(12)).to_vec();
            }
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
                let from = self.change(self.at(i, c.0), b.spb());
                let to = self.change(b.chords.get(k + 1).map_or(b.end, |n| self.at(i, n.0)), b.spb());
                let line = self.lead.iter().filter(|l| l.0 >= from && l.0 < to).count();
                // Not under a run: the pianist's own line would smear.
                let p = m.pedal(self.bpm) * if self.take.one && line > 5 { 0.25 } else { 1.0 };
                if self.rng.chance(p) {
                    let late = 40.0 + 50.0 * self.rng.f();
                    // Changed at every inner move, or the note it left would smear.
                    let (mut down, step) = (from, (0.1 * b.spb()) as u64);
                    let mut cuts: Vec<u64> = self.moves.iter().map(|m| m.0).filter(|&t| t > from + step && t < to).collect();
                    cuts.sort_unstable();
                    for up in cuts {
                        spans.push((down + step, up + self.ms(40.0) as u64));
                        down = up;
                    }
                    spans.push((down + step, to + self.ms(late) as u64));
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
    /// Which of [`RIFFS`].
    riff: usize,
}

/// Replace the take's piano (channel 1 of `events`) with a pianist comping on `bars`' chords.
/// Returns each bar's manner (`None`: arranged, resting or without chords; an arranged bar keeps
/// the band's own comp). With [`Take::one`] the lead's keys keep their starts and pitches, but
/// ring on while the pedal is down. Loudness follows the take's own comp (its dynamics, and the
/// mix ducking it under the lead).
pub fn comp(events: &mut Vec<NoteEvent>, bars: &[Bar], sample_rate: u32, seed: u64, take: Take) -> Vec<Option<Manner>> {
    play(events, bars, sample_rate, seed, take).0
}

/// [`comp`], and the inner voices' moves (when, from which key, to which; 0, 0: all of them).
fn play(events: &mut Vec<NoteEvent>, bars: &[Bar], sample_rate: u32, seed: u64, take: Take) -> (Vec<Option<Manner>>, Vec<(u64, i32, i32)>) {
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
        return (vec![None; bars.len()], Vec::new());
    }
    let mut p = Pianist {
        bars,
        lead: &line,
        take,
        sr: sample_rate as f64,
        rng: Rng::new(seed ^ 0x0070_6961_6E6F),
        keys: Vec::new(),
        strikes: 0,
        moves: Vec::new(),
        pushes: Vec::new(),
        over: None,
        seed,
        aim: None,
        counter: None,
        prev: Vec::new(),
        seat: Seat::Natural,
        center: 58.0,
        bpm: 120.0,
    };
    let mut manners: Vec<Option<Manner>> = vec![None; bars.len()];
    let mut now: Option<(Manner, Feel, f64)> = None;
    let mut plan = Plan { figure: SWING[0], shift: 0.0, sparse: false, bass: false, riff: 0 };
    let mut since = 0;
    for (i, b) in bars.iter().enumerate() {
        p.bpm = 60.0 * p.sr / b.spb();
        let turn = b.song_bar.is_multiple_of(8) || (b.song_bar.is_multiple_of(4) && p.rng.chance(0.35)) || now.is_none_or(|n| n.1 != b.feel || n.2 != b.beats);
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
            plan = Plan { figure: p.pick(table), shift: p.pick(&[0.0, 0.0, 0.5, 1.0, 1.5, 2.0]), sparse: p.rng.chance(0.4), bass: p.rng.chance(if take.one { 0.7 } else { 0.3 }), riff: p.rng.below(RIFFS.len()) };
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
        p.accents(&manners);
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
    let moves = p.moves;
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
    (manners, moves)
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
            // (Jarrett's: the three guises are below.)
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

    /// Suspensions and inner lines: they happen, each moves by a step or two, and the key left
    /// behind doesn't ring on under the one it moved to (the pedal changes).
    #[test]
    fn inner_voices_move_and_do_not_smear() {
        // (The pedal comes up as much as 90 ms after a change.)
        let mut down = 0;
        for (seed, m) in [(3, Manner::Pads), (4, Manner::Tenths), (5, Manner::Conversation), (6, Manner::Bossa)] {
            let feel = if m == Manner::Bossa { Feel::Bossa } else { Feel::Swing };
            let (mut evs, bars) = tapped("body_and_soul", seed, Some(feel), 80.0);
            let (_, moves) = play(&mut evs, &bars, RATE, seed, Take { one: false, manner: Some(m) });
            assert!(moves.len() >= 3 || !matches!(m, Manner::Pads | Manner::Tenths), "{m:?}: {} moves", moves.len());
            let k = keys(&evs, 1);
            let ms = RATE as u64 / 1000;
            for (t, old, new) in moves.into_iter().filter(|m| m.1 > 0) {
                assert!((1..=2).contains(&(old - new).abs()), "{m:?}: {old} to {new}");
                down += (new < old) as usize;
                let smear = k.iter().find(|k| k.2 as i32 == old && k.0 + 20 * ms < t && k.1 > t + 100 * ms);
                assert!(smear.is_none(), "{m:?}: {old} rings on past its move to {new} at {t}: {smear:?}");
            }
        }
        assert!(down > 0);
    }

    /// After Jarrett: slow, swinging and straight are three textures: the swing one off the beat
    /// and full of holes, the hymn's middle voices moving, the vamp busy.
    #[test]
    fn jarrett_has_three_guises() {
        let of = |bpm: f32, feel, seed| {
            let (mut evs, bars) = tapped("body_and_soul", seed, Some(feel), bpm);
            let (manners, moves) = play(&mut evs, &bars, RATE, seed, Take { one: true, manner: Some(Manner::Jarrett) });
            let on = played(&bars, &manners);
            (keys(&evs, 1).into_iter().filter(|k| on.contains(&k.3)).collect::<Vec<_>>(), moves.len(), bars, on.len())
        };
        let (_, moves, _, n) = of(66.0, Feel::Swing, 2);
        assert!(moves * 2 > n, "{moves} inner moves in {n} bars");
        // (Over a few takes: one take's holes are a handful.)
        let (mut holes, mut all) = (0, 0);
        for seed in 2..8 {
            let (swing, _, bars, n) = of(180.0, Feel::Swing, seed);
            let h = bars.iter().filter(|b| !swing.iter().any(|k| k.3 == b.index)).count();
            holes += h;
            all += n;
        }
        assert!(holes * 6 > all, "{holes} bars of {all} without a left hand");
        let (vamp, _, _, n) = of(110.0, Feel::Rock, 2);
        assert!(vamp.len() > 8 * n, "{} keys in {n} bars", vamp.len());
    }

    /// After Evans: most changes, in the middle of the bar and over the bar line, are struck in
    /// the 8th before, spell the coming chord, and ring past the beat, slow and in time.
    #[test]
    fn evans_anticipates() {
        for (bpm, seed) in [(66.0, 2), (150.0, 3)] {
            let (mut evs, bars) = tapped("body_and_soul", seed, Some(Feel::Swing), bpm);
            let manners = comp(&mut evs, &bars, RATE, seed, Take { one: false, manner: Some(Manner::Evans) });
            let on = played(&bars, &manners);
            let k = keys(&evs, 1);
            let (mut all, mut early, mut over, mut mid) = (0, 0, 0, 0);
            for (i, b) in bars.iter().enumerate().skip(1).filter(|(_, b)| on.contains(&b.index)) {
                for (j, &(at, c)) in b.chords.iter().enumerate() {
                    if (j == 0 && (!on.contains(&bars[i - 1].index) || bars[i - 1].chords.last().unwrap().1 == c)) || at.fract() != 0.0 {
                        continue;
                    }
                    all += 1;
                    let t = b.start as f64 + at * b.spb();
                    let hit: Vec<_> = k.iter().filter(|k| (k.0 as f64) > t - 0.52 * b.spb() && (k.0 as f64) < t - 0.1 * b.spb()).collect();
                    let third = (c.root as i32 + Tones::of(c, None, 0.9).third).rem_euclid(12);
                    if hit.len() >= 3 && hit.iter().any(|k| (k.2 as i32 - third).rem_euclid(12) <= 2) {
                        early += 1;
                        mid += (j > 0) as usize;
                        over += hit.iter().any(|k| k.1 as f64 > t + 0.5 * b.spb()) as usize;
                    }
                }
            }
            assert!(early * 10 > all * 6 && over * 10 > early * 6 && mid > 2, "{bpm}: {early} of {all} changes early ({mid} mid-bar), {over} held over");
        }
    }

    /// The comp wanders about its spot, slowly, by a few ms.
    #[test]
    fn the_comp_wanders_slowly() {
        let sr = RATE as f64;
        let at = |s: usize| pocket::wander(9, 1, sr, s as u64 * RATE as u64);
        let w: Vec<f64> = (0..120).map(at).collect();
        let (lo, hi) = w.iter().fold((f64::MAX, f64::MIN), |a, &x| (a.0.min(x), a.1.max(x)));
        assert!(hi - lo > 6.0 && hi - lo < 30.0, "{lo} to {hi} ms");
        assert!(w.windows(2).all(|p| (p[0] - p[1]).abs() < 5.0));
    }

    /// The counter-line sings over the tune, and the line's own rhythm comes back in chords.
    #[test]
    fn the_counter_line_sits_above() {
        let (mut evs, bars) = tapped("body_and_soul", 11, Some(Feel::Swing), 80.0);
        comp(&mut evs, &bars, RATE, 11, Take { one: true, manner: Some(Manner::Counter) });
        let (lead, k) = (keys(&evs, 0), keys(&evs, 1));
        let over = k.iter().filter(|k| lead.iter().any(|l| l.0 < k.0 + 100 && l.1 > k.0 && k.2 > l.2)).count();
        assert!(over >= 8, "{over} keys over the tune");
    }

    /// The sixth and the diminished between them are eight notes, and a step along them turns
    /// every voice of the one chord into the other.
    #[test]
    fn sixth_and_diminished_take_turns() {
        for (q, _) in Quality::ALL {
            for altered in [false, true] {
                let c = Chord::new(7, q);
                let s = SixDim::of(c, altered);
                if q == Quality::Dim7 {
                    continue;
                }
                assert!(s.sixth.iter().all(|p| !s.dim.contains(p)), "{q:?}: {s:?}");
                for dir in [-1, 1] {
                    for p in s.sixth {
                        assert!(s.dim.contains(&(s.step(60 + p, dir) % 12)), "{q:?}: {s:?}");
                        assert!(s.sixth.contains(&(s.step(60 + p, 2 * dir) % 12)), "{q:?}: {s:?}");
                    }
                }
            }
        }
        // C6: C E G A, B D F Ab.
        assert_eq!(SixDim::of(Chord::new(0, Quality::Maj7), false), SixDim { sixth: [0, 4, 7, 9], dim: [2, 5, 8, 11] });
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
