//! Stems: a take rendered one part at a time, each through its own SoundFont synth, dry and
//! mono, so the parts sum to the mix exactly (the `soundfont` feature). For training a stem
//! separator: every part's audio, and every part's notes as text ([`events_txt`]), so a part can
//! be voiced again later with other samples, or left out of the mix ("the band minus the
//! bass").
//!
//! Turn on [`Engine::tap`](super::Engine::tap), play the take with [`Engine::fill`](super::Engine::fill)
//! (its own sound is thrown away or kept as a reference), collect
//! [`Engine::take_tapped`](super::Engine::take_tapped), then [`render`].

use super::font::{CHANNELS, FontVoices, FontVoicing, drum_key};
use super::horns::Horn;
use super::voice::{NoteEvent, Sound};
use crate::Frame;

/// One part of a take.
#[derive(Debug, Clone)]
pub struct Stem {
    /// `lead`, `piano`, `bass`, `drums`, `tenor`, or a horn's slug (`bone4`, `bari`, `tuba`).
    pub name: &'static str,
    pub ch: u8,
    /// Mono samples, dry.
    pub samples: Vec<f32>,
    /// Its notes, in start order.
    pub events: Vec<NoteEvent>,
}

/// The name of the part on channel `ch`.
pub fn part_name(ch: u8) -> &'static str {
    match ch {
        0 => "lead",
        1 => "piano",
        2 => "bass",
        3 => "drums",
        4 => "tenor",
        _ => Horn::from_ch(ch).map_or("other", Horn::slug),
    }
}

/// Render each channel of `events` that `voicing` routes, `len` samples long, as its own stem
/// (in channel order; channels with no notes left out).
pub fn render(voicing: &FontVoicing, sample_rate: u32, events: &[NoteEvent], len: u64) -> Result<Vec<Stem>, String> {
    let mut stems = Vec::new();
    for ch in 0..CHANNELS as u8 {
        let Some(program) = voicing.programs[ch as usize] else { continue };
        let mut evs: Vec<NoteEvent> = events.iter().filter(|e| e.ch == ch).copied().collect();
        if evs.is_empty() {
            continue;
        }
        evs.sort_by_key(|e| (e.start, e.seq));
        let mut programs = [None; CHANNELS];
        programs[ch as usize] = Some(program);
        let mut voices = FontVoices::dry(FontVoicing { programs, ..voicing.clone() }, sample_rate)?;
        for e in &evs {
            voices.push(*e);
        }
        let mut samples = Vec::with_capacity(len as usize);
        let mut buf = vec![Frame::ZERO; 1024];
        let mut t = 0u64;
        while t < len {
            let n = (len - t).min(buf.len() as u64) as usize;
            let out = &mut buf[..n];
            out.fill(Frame::ZERO);
            voices.render(out, t);
            samples.extend(out.iter().map(|f| 0.5 * (f.left + f.right)));
            t += n as u64;
        }
        stems.push(Stem { name: part_name(ch), ch, samples, events: evs });
    }
    Ok(stems)
}

/// The sum of `stems` (all of them, or those `keep` says).
pub fn mix(stems: &[Stem], keep: impl Fn(&Stem) -> bool) -> Vec<f32> {
    let len = stems.iter().map(|s| s.samples.len()).max().unwrap_or(0);
    let mut out = vec![0.0f32; len];
    for s in stems.iter().filter(|s| keep(s)) {
        for (o, x) in out.iter_mut().zip(&s.samples) {
            *o += x;
        }
    }
    out
}

/// A part's notes as text, one line per note, space-separated, sorted by (start, note) with
/// that pair deduplicated: `start end note volume gain tie slur` (start and end in samples, end
/// one past the last; note MIDI; volume 0-15; gain the event's dynamics and mix gain; tie and
/// slur 0/1). Chords (the piano's) and drums (the GM kit's key) leave out tie and slur.
pub fn events_txt(events: &[NoteEvent]) -> String {
    let mut rows: Vec<(u64, u8, String)> = Vec::new();
    for e in events {
        let end = e.end.max(e.start + 1);
        match &e.sound {
            Sound::Note(n) => rows.push((e.start, *n, format!("{} {end} {n} {} {} {} {}", e.start, e.volume, e.gain, e.tie as u8, e.slur_out as u8))),
            Sound::Arp(a) => {
                for &n in a.notes() {
                    rows.push((e.start, n, format!("{} {end} {n} {} {}", e.start, e.volume, e.gain)));
                }
            }
            Sound::Drum(d) => {
                let k = drum_key(*d).0;
                rows.push((e.start, k, format!("{} {end} {k} {} {}", e.start, e.volume, e.gain)));
            }
        }
    }
    rows.sort_by_key(|r| (r.0, r.1));
    rows.dedup_by_key(|r| (r.0, r.1));
    let mut s = String::new();
    for (_, _, line) in rows {
        s.push_str(&line);
        s.push('\n');
    }
    s
}

/// A mono 32-bit float WAV (sums stay exact; nothing clips).
pub fn wav_f32(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data = samples.len() as u32 * 4;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&3u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&sample_rate.to_le_bytes());
    b.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for x in samples {
        b.extend_from_slice(&x.to_le_bytes());
    }
    b
}

/// Turn a take's lead (channel 0) and piano (channel 1) into one pianist's two hands, for piano
/// lead-vs-comp training data: bandstand's lead and comper are two players, so its comp never
/// carries the tune and never gets out of the soloist's way, and a real trio pianist does both.
///
/// The lead's line is cut into phrases (at rests of over 3/4 of a beat); each phrase, by the dice
/// (`seed`), takes one texture:
/// - **block chords** (45%): every lead note of a quarter beat or more gets the chord under it,
///   three chord tones in close position within the octave below the tune (and, half the time,
///   the tune doubled an octave down: locked hands). The tune stays the lead; everything under it
///   is the comp. The comper's own chords in the phrase are dropped (both hands are busy).
/// - **shells** (40%): the comper's rhythm, but each chord revoiced as a left-hand shell (root and
///   seventh, or root and third) between G2 and G3, under the phrase's lowest note.
/// - **two hands as they were** (15%).
///
/// Chords come from the comper's latest chord (within two bars); between phrases the comper
/// plays as it did (the fills). `beat` is a beat in samples.
pub fn one_pianist(events: &mut Vec<NoteEvent>, beat: f64, seed: u64) {
    let mut rng = seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1;
    let mut roll = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut lead: Vec<NoteEvent> = events.iter().filter(|e| e.ch == 0 && matches!(e.sound, Sound::Note(_))).copied().collect();
    lead.sort_by_key(|e| e.start);
    let mut comp: Vec<NoteEvent> = events.iter().filter(|e| e.ch == 1 && matches!(e.sound, Sound::Arp(_))).copied().collect();
    comp.sort_by_key(|e| e.start);
    if lead.is_empty() || comp.is_empty() {
        return;
    }
    let mut seq = events.iter().map(|e| e.seq).max().unwrap_or(0) + 1;
    // The comper's chord sounding (or last struck, within two bars) at `t`.
    let chord_at = |t: u64| -> Option<&NoteEvent> {
        let i = comp.partition_point(|c| c.start <= t);
        let c = comp.get(i.checked_sub(1)?)?;
        (t - c.start <= (8.0 * beat) as u64).then_some(c)
    };
    // Phrases: [first, last] lead indices.
    let mut phrases = Vec::new();
    let mut first = 0;
    for i in 1..=lead.len() {
        if i == lead.len() || lead[i].start as f64 > lead[i - 1].end as f64 + 0.75 * beat {
            phrases.push((first, i - 1));
            first = i;
        }
    }
    let mut drop = vec![false; comp.len()];
    let mut add = Vec::new();
    let mut shell = vec![None::<Vec<u8>>; comp.len()];
    for (a, b) in phrases {
        let (t0, t1) = (lead[a].start, lead[b].end);
        let low = lead[a..=b].iter().filter_map(|e| e.sound.notes().first().copied()).min().unwrap_or(60);
        let x = roll();
        if x < 0.45 {
            for (i, c) in comp.iter().enumerate() {
                if c.start >= t0 && c.start < t1 {
                    drop[i] = true;
                }
            }
            let double = roll() < 0.5;
            for e in &lead[a..=b] {
                let Sound::Note(mel) = e.sound else { continue };
                if ((e.end - e.start) as f64) < 0.25 * beat || mel < 52 {
                    continue;
                }
                let Some(c) = chord_at(e.start) else { continue };
                let mut pcs: Vec<u8> = c.sound.notes().iter().map(|n| n % 12).filter(|&p| p != mel % 12).collect();
                pcs.sort_unstable();
                pcs.dedup();
                // Close position under the tune: each chord tone in the octave below it, top down.
                let mut notes: Vec<u8> = pcs.iter().map(|&p| mel - 1 - (mel - 1 + 12 - p) % 12).collect();
                notes.sort_unstable_by(|x, y| y.cmp(x));
                notes.truncate(3);
                if double && mel >= 12 {
                    notes.push(mel - 12);
                }
                if notes.is_empty() {
                    continue;
                }
                notes.sort_unstable();
                add.push(NoteEvent { ch: 1, start: e.start, end: e.end, sound: Sound::Arp(crate::mml::Arp::new(&notes)),
                    volume: e.volume.saturating_sub(1), gain: e.gain * 0.85, seq, ..*c });
                seq += 1;
            }
        } else if x < 0.85 {
            for (i, c) in comp.iter().enumerate() {
                if c.start < t0 || c.start >= t1 {
                    continue;
                }
                let ns = c.sound.notes();
                let Some(&root) = ns.iter().min() else { continue };
                let r = root % 12;
                let pcs: Vec<u8> = ns.iter().map(|n| (n + 12 - r) % 12).collect();
                let second = [10u8, 11, 3, 4].into_iter().find(|iv| pcs.contains(iv)).unwrap_or(7);
                let mut lo = 43 + (r + 12 - 43 % 12) % 12; // the root between G2 and F#3
                while lo + second + 2 > low && lo >= 36 {
                    lo -= 12;
                }
                shell[i] = Some(vec![lo, lo + second]);
            }
        }
    }
    events.retain(|e| {
        if e.ch == 1 && matches!(e.sound, Sound::Arp(_)) {
            // Match the comper's events by (start, seq).
            let i = comp.iter().position(|c| c.start == e.start && c.seq == e.seq).unwrap();
            !drop[i]
        } else {
            true
        }
    });
    for e in events.iter_mut().filter(|e| e.ch == 1 && matches!(e.sound, Sound::Arp(_))) {
        let i = comp.iter().position(|c| c.start == e.start && c.seq == e.seq).unwrap();
        if let Some(s) = &shell[i] {
            e.sound = Sound::Arp(crate::mml::Arp::new(s));
        }
    }
    events.extend(add);
}

/// A bar of the timeline, for [`guitar_comp`]: its samples, beats, and feel.
#[derive(Debug, Clone, Copy)]
pub struct GuitarBar {
    pub start: u64,
    pub end: u64,
    pub beats: f64,
    pub feel: super::feel::Feel,
}

/// A rhythm guitarist's idiom, for [`guitar_comp`]: the feel's own strum, or one of the
/// well-worn patterns (each played on the chords as they come).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RhythmStyle {
    Strum,
    Arpeggio,
    Pedal,
    DoubleStops,
    Disco,
    Skank,
    Boogie,
    Punk,
    Metal,
    Travis,
    Country,
    Montuno,
    Highlife,
    Pedal80s,
}

impl RhythmStyle {
    /// The styles that sit on a band playing `feel` (its drums and bass keep the feel's groove).
    pub fn for_feel(feel: super::feel::Feel) -> &'static [RhythmStyle] {
        use super::feel::Feel;
        use RhythmStyle::*;
        match feel {
            Feel::Swing => &[Strum, Strum, Boogie, Travis, Country, Arpeggio, DoubleStops],
            Feel::Bossa => &[Strum, Strum, Arpeggio, Travis, Montuno, DoubleStops],
            Feel::Samba => &[Strum, Montuno, Highlife, Arpeggio, Skank],
            Feel::Rock => &[Strum, Punk, Metal, Pedal80s, Pedal, Arpeggio, Skank, Travis, Country, Boogie],
            Feel::Funk => &[Strum, Disco, DoubleStops, Highlife, Skank, Pedal],
        }
    }
}

/// Replace the rhythm guitar (channel `ch`) with a guitarist comping in each bar's feel, for
/// guitar lead-vs-rhythm training data (the band's own guitar plays only Freddie Green, and only
/// in swing):
/// - swing: four to the bar, short low shells (root and seventh or third);
/// - bossa: the thumb on the root on 1 and 3, chords on the syncopations of a two-bar figure;
/// - samba: partido-alto sixteenths, short chords;
/// - rock: eighth-note power chords (root, fifth, octave), palm-muted, opened up on 1 and 3;
/// - funk: sixteenth-note chanks of three-note chords on the top strings, with muted ghosts.
///
/// That is [`RhythmStyle::Strum`]. A take also picks, by the dice, from the idioms the bar's feel
/// allows ([`RhythmStyle::for_feel`]): pop arpeggios with sus chords, neoclassical pedal riffs,
/// Motown double-stops, disco scratches, reggae/ska skanks, the Jimmy Reed boogie, punk
/// downstrokes, metal chugs and gallops, Travis picking, country boom-chick, salsa montuno,
/// highlife lines, 80s power-chord pedals. Each take plays two styles, four bars at a time.
///
/// Chords are the piano's latest (two bars back at most), rooted on the bass's note; every chord
/// is strummed string by string (a few milliseconds apart; down strums low to high, up strums high
/// to low), each string its own note. `seed` rolls the strum speed and the ghosts.
pub fn guitar_comp(events: &mut Vec<NoteEvent>, bars: &[GuitarBar], ch: u8, sample_rate: u32, seed: u64) {
    use super::feel::Feel;
    let mut rng = seed.wrapping_mul(0x2545_F491_4F6C_DD1D) | 1;
    let mut roll = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut comp: Vec<NoteEvent> = events.iter().filter(|e| e.ch == 1 && matches!(e.sound, Sound::Arp(_))).copied().collect();
    comp.sort_by_key(|e| e.start);
    let mut bass: Vec<NoteEvent> = events.iter().filter(|e| e.ch == 2 && matches!(e.sound, Sound::Note(_))).copied().collect();
    bass.sort_by_key(|e| e.start);
    let Some(template) = comp.first().copied() else { return };
    events.retain(|e| e.ch != ch);
    let mut seq = events.iter().map(|e| e.seq).max().unwrap_or(0) + 1;
    let strum_ms = 4.0 + 8.0 * roll();
    let rate_hint = |b: &GuitarBar| (b.end - b.start) as f64 / b.beats; // samples per beat
    let latest = |v: &[NoteEvent], t: u64, back: u64| -> Option<NoteEvent> {
        let i = v.partition_point(|c| c.start <= t);
        let c = *v.get(i.checked_sub(1)?)?;
        (t - c.start <= back).then_some(c)
    };
    // Voicings, low to high.
    let place = |pc: u8, lo: u8| lo + (pc + 12 - lo % 12) % 12;
    let voicing = |pcs: &[u8], root: u8, kind: u8| -> Vec<u8> {
        let iv = |x: u8| pcs.iter().any(|&p| (p + 12 - root) % 12 == x);
        match kind {
            // shell
            0 => {
                let r = place(root, 40);
                let second = [10u8, 11, 3, 4].into_iter().find(|&x| iv(x)).unwrap_or(7);
                let mut v = vec![r, r + second];
                if iv(4) || iv(3) {
                    let third = if iv(4) { 4 } else { 3 };
                    if second >= 10 {
                        v.push(r + 12 + third);
                    }
                }
                v
            }
            // power
            1 => {
                let r = place(root, 40);
                vec![r, r + 7, r + 12]
            }
            // top-string chank: third, seventh, ninth (what there is) above C4
            2 => {
                let mut want: Vec<u8> = [4u8, 3, 10, 11, 2, 9, 7].into_iter().filter(|&x| iv(x) || x == 2 || x == 7).map(|x| (root + x) % 12).collect();
                want.dedup();
                let mut v: Vec<u8> = want.into_iter().take(3).map(|p| place(p, 60)).collect();
                v.sort_unstable();
                v
            }
            // full strum: root low, then the chord tones upward, at least a minor third apart
            _ => {
                let mut v = vec![place(root, 40)];
                let mut order: Vec<u8> = pcs.iter().map(|&p| (p + 12 - root) % 12).filter(|&x| x != 0).collect();
                order.sort_unstable_by_key(|&x| [7u8, 4, 3, 10, 11, 2, 9, 5, 6, 1, 8].iter().position(|&y| y == x).unwrap_or(99));
                order.insert(0, 0);
                let mut last = v[0];
                for x in order.iter().cycle().take(10) {
                    let n = place((root + x) % 12, last + 3);
                    if n > 71 || v.len() >= 5 {
                        break;
                    }
                    if !v.contains(&n) {
                        v.push(n);
                        last = n;
                    }
                }
                v
            }
        }
    };
    let mut add = Vec::new();
    // The guitarist's styles: the feel's own strum (below), or one of the well-worn rhythm-guitar
    // idioms the band's feel allows ([`RhythmStyle`]). A take picks two; each four-bar block plays
    // the first (70%) or the second. A rhythm part made only of strummed chords taught a
    // lead-vs-rhythm separator that anything single-note or high up the neck is the lead.
    let pick_style = |feel: Feel, x: f64| -> RhythmStyle {
        let opts = RhythmStyle::for_feel(feel);
        opts[((x * opts.len() as f64) as usize).min(opts.len() - 1)]
    };
    let (xa, xb) = (roll(), roll());
    let blocks: Vec<f64> = (0..bars.len() / 4 + 1).map(|_| roll()).collect();
    let sixteenths = roll() < 0.5;
    for (bi, b) in bars.iter().enumerate() {
        let spb = rate_hint(b);
        let style = if blocks[bi / 4] < 0.7 { pick_style(b.feel, xa) } else { pick_style(b.feel, xb) };
        if style != RhythmStyle::Strum {
            let swing = b.feel == Feel::Swing;
            // An eighth's offbeat: swung two-to-one in swing.
            let off = |beat: f64| beat + if swing { 2.0 / 3.0 } else { 0.5 };
            let mut k = 0usize;
            let mut parts: Vec<(f64, f64, Vec<u8>, f32, bool)> = Vec::new(); // (beat, beats, notes, vol, muted)
            for q in 0..b.beats as usize {
                let beat = q as f64;
                let t = b.start + (beat * spb) as u64;
                let Some(c) = latest(&comp, t + (0.1 * spb) as u64, (8.0 * spb) as u64) else { continue };
                let pcs: Vec<u8> = c.sound.notes().iter().map(|n| n % 12).collect();
                let root = latest(&bass, t + (0.1 * spb) as u64, (2.0 * spb) as u64)
                    .and_then(|e| e.sound.notes().first().copied())
                    .or_else(|| c.sound.notes().iter().min().copied())
                    .unwrap_or(48)
                    % 12;
                let iv = |x: u8| pcs.iter().any(|&p| (p + 12 - root) % 12 == x);
                let third = if iv(4) { 4 } else { 3 };
                let seventh = if iv(11) { 11 } else { 10 };
                let r = place(root, 40);
                let power = vec![r, r + 7, r + 12];
                let top3 = |lo: u8| {
                    let mut v: Vec<u8> = [0u8, third, 7].iter().map(|&x| place((root + x) % 12, lo)).collect();
                    v.sort_unstable();
                    v
                };
                let full = voicing(&pcs, root, 3);
                let bar_q = (bi % 2) * b.beats as usize + q; // beat within a two-bar figure
                match style {
                    RhythmStyle::Strum => {}
                    // Pop/indie: an arpeggio up and back down the chord, ringing; a sus2/sus4 on
                    // the bar's last beat now and then.
                    RhythmStyle::Arpeggio => {
                        let mut v = full.clone();
                        if q + 1 == b.beats as usize && bi % 2 == 1 {
                            v = vec![r + 7, r + 12, r + 12 + if bi % 4 == 1 { 2 } else { 5 }];
                        }
                        let cyc = (2 * v.len()).saturating_sub(2).max(1);
                        let per = if sixteenths { 4 } else { 2 };
                        for s in 0..per {
                            let i = (k + s) % cyc;
                            let n = if i < v.len() { v[i] } else { v[cyc - i] };
                            parts.push((beat + s as f64 / per as f64, 1.5, vec![n], 0.8, false));
                        }
                        k += per;
                    }
                    // Neoclassical/metal pedal: the low root on every other note, chord tones
                    // climbing above it in between.
                    RhythmStyle::Pedal => {
                        let up = [7u8, 12, third + 12, seventh, 7, third, 12, 5];
                        for s in 0..4 {
                            let p = beat + s as f64 * 0.25;
                            if s % 2 == 0 {
                                parts.push((p, 0.22, vec![r], 0.85, true));
                            } else {
                                parts.push((p, 0.22, vec![r + up[(k / 2) % up.len()]], 0.9, false));
                            }
                            k += 1;
                        }
                    }
                    // Motown/R&B (Curtis Mayfield, Hendrix): double-stops in sixths and thirds on
                    // the top strings, a grace slide into the beat, answering the vocal.
                    RhythmStyle::DoubleStops => {
                        if q % 2 == 1 || q + 1 == b.beats as usize {
                            let hi = place((root + third) % 12, 64);
                            let pair = if bar_q % 4 == 3 { vec![hi - 3, hi + 2] } else { vec![hi, hi + 5] };
                            parts.push((beat - 0.12, 0.1, pair.iter().map(|n| n - 1).collect(), 0.6, false)); // the slide in
                            parts.push((beat, 0.8, pair, 0.9, false));
                        }
                    }
                    // Disco (Nile Rodgers): muted sixteenth scratches all through, the chord on the
                    // top strings on the offbeat eighths.
                    RhythmStyle::Disco => {
                        for s in 0..4 {
                            let p = beat + s as f64 * 0.25;
                            if s == 2 || (s == 3 && bar_q % 2 == 1) {
                                parts.push((p, 0.2, top3(60), 1.0, false));
                            } else {
                                parts.push((p, 0.05, top3(60), 0.35, true));
                            }
                        }
                    }
                    // Reggae/ska skank: a short high chord on every offbeat (ska), or on 2 and 4
                    // doubled (reggae).
                    RhythmStyle::Skank => {
                        if sixteenths {
                            if q % 2 == 1 {
                                parts.push((beat, 0.15, top3(62), 1.0, false));
                                parts.push((beat + 0.25, 0.1, top3(62), 0.6, false));
                            }
                        } else {
                            parts.push((off(beat), 0.2, top3(62), 1.0, false));
                        }
                    }
                    // The blues shuffle boogie (Jimmy Reed): root+5 on the beat, root+6 on the
                    // swung offbeat, a flat seven on the second bar's back half.
                    RhythmStyle::Boogie => {
                        let up = if bar_q >= b.beats as usize + 2 && q % 2 == 1 { 10 } else { 9 };
                        parts.push((beat, 0.6, vec![r, r + 7], 0.95, true));
                        parts.push((off(beat), 0.3, vec![r, r + up], 0.8, true));
                    }
                    // Punk: every eighth a downstroke power chord.
                    RhythmStyle::Punk => {
                        parts.push((beat, 0.45, power.clone(), 1.0, false));
                        parts.push((beat + 0.5, 0.45, power.clone(), 0.9, false));
                    }
                    // Metal: palm-muted chugs on the low root, gallops (an eighth and two
                    // sixteenths), an open power chord on the one.
                    RhythmStyle::Metal => {
                        if q == 0 {
                            parts.push((beat, 0.9, power.clone(), 1.0, false));
                        } else if sixteenths {
                            for s in [0.0, 0.5, 0.75] {
                                parts.push((beat + s, 0.2, vec![r, r + 7], 0.85, true));
                            }
                        } else {
                            for s in [0.0, 0.25, 0.5, 0.75] {
                                parts.push((beat + s, 0.2, vec![r], 0.85, true));
                            }
                        }
                    }
                    // Folk Travis picking: the thumb alternates root and fifth on the beats, the
                    // fingers pinch chord tones on top on the offbeats.
                    RhythmStyle::Travis => {
                        let thumb = if q % 2 == 0 { r } else { r + 7 };
                        parts.push((beat, 0.9, vec![thumb], 0.85, false));
                        let tops: Vec<u8> = full.iter().copied().filter(|&n| n >= 55).collect();
                        if !tops.is_empty() {
                            parts.push((off(beat), 0.9, vec![tops[(bar_q) % tops.len()]], 0.75, false));
                        }
                    }
                    // Country boom-chick: the bass note (root, then fifth) on 1 and 3, a short
                    // chord on 2 and 4; a hybrid-picked double-stop on the last offbeat.
                    RhythmStyle::Country => {
                        if q % 2 == 0 {
                            parts.push((beat, 0.8, vec![if bar_q % 4 == 0 { r } else { r + 7 }], 0.95, false));
                        } else {
                            parts.push((beat, 0.35, top3(55), 0.85, true));
                        }
                        if q + 1 == b.beats as usize {
                            let hi = place((root + third) % 12, 60);
                            parts.push((off(beat), 0.3, vec![hi, hi + 5], 0.8, false));
                        }
                    }
                    // Salsa montuno: a two-bar syncopated line of octaves through the chord tones.
                    RhythmStyle::Montuno => {
                        let fig: [(f64, u8); 4] = if bi % 2 == 0 { [(0.0, 0), (1.5, third), (2.5, 7), (3.5, third)] } else { [(0.5, 7), (1.5, 12), (2.0, 7), (3.0, third)] };
                        for &(p, x) in &fig {
                            if (p - beat).abs() < 1.0 && p >= beat {
                                let n = place((root + x % 12) % 12, 55);
                                parts.push((p, 0.4, vec![n, n + 12], 0.85, false));
                            }
                        }
                    }
                    // Highlife/afrobeat: a cyclic single-note line high up (third, fifth, sixth,
                    // fifth), offset against the beat so it interlocks with the band.
                    RhythmStyle::Highlife => {
                        let cyc = [third, 7, 9, 7, 12, 7, third, 2];
                        for s in [0.25, 0.75] {
                            let x = cyc[k % cyc.len()];
                            parts.push((beat + s, 0.22, vec![place((root + x % 12) % 12, 62)], 0.8, false));
                            k += 1;
                        }
                    }
                    // 80s rock: eighth-note pedal on the low root, the power chord struck on the one
                    // and the and of two.
                    RhythmStyle::Pedal80s => {
                        for s in [0.0, 0.5] {
                            let p = beat + s;
                            if (q == 0 && s == 0.0) || (q == 1 && s == 0.5) {
                                parts.push((p, 0.45, power.clone(), 1.0, false));
                            } else {
                                parts.push((p, 0.4, vec![r], 0.8, true));
                            }
                        }
                    }
                }
            }
            for (p, len, notes, vol, mute) in parts {
                if p < 0.0 || p >= b.beats {
                    continue;
                }
                let t = b.start + (p * spb) as u64;
                let end = t + ((len * spb) as u64).max(1);
                let step = strum_ms / 1000.0 * sample_rate as f64;
                for (j, &nn) in notes.iter().enumerate() {
                    let s = t + (j as f64 * step) as u64;
                    let vel = (template.volume as f32 * vol * if mute { 0.8 } else { 1.0 }).round().clamp(1.0, 15.0) as u8;
                    add.push(NoteEvent { ch, start: s, end: end.max(s + 1), sound: Sound::Note(nn.clamp(40, 88)), volume: vel, gain: template.gain,
                        tie: false, slur_out: false, inst: 0, fx: Default::default(), seq, ..template });
                    seq += 1;
                }
            }
            continue;
        }
        // (beat, length in beats, kind 0 shell/1 power/2 top/3 full, up-strum, volume scale, palm mute)
        let mut hits: Vec<(f64, f64, u8, bool, f32, bool)> = Vec::new();
        match b.feel {
            Feel::Swing => {
                for k in 0..b.beats as usize {
                    hits.push((k as f64, 0.55, 0, false, if k % 2 == 1 { 1.0 } else { 0.85 }, false));
                }
            }
            Feel::Bossa => {
                let fig: &[f64] = if bi % 2 == 0 { &[0.0, 1.5, 3.0] } else { &[1.0, 2.5] };
                for &p in fig {
                    hits.push((p, 0.9, 3, false, 0.8, false));
                }
                for p in [0.0, 2.0] {
                    hits.push((p, 1.4, 4, false, 0.9, false)); // the thumb: root alone (kind 4)
                }
            }
            Feel::Samba => {
                for &p in &[0.0, 0.75, 1.5, 2.0, 2.75, 3.5] {
                    hits.push((p, 0.3, 3, roll() < 0.4, 0.85, false));
                }
            }
            Feel::Rock => {
                let mut k = 0.0;
                while k < b.beats {
                    let open = k == 0.0 || k == 2.0;
                    hits.push((k, if open { 0.9 } else { 0.4 }, if open && roll() < 0.5 { 3 } else { 1 }, (k * 2.0) as u32 % 2 == 1, if open { 1.0 } else { 0.75 }, !open));
                    k += 0.5;
                }
            }
            Feel::Funk => {
                for s in 0..(b.beats * 4.0) as usize {
                    let p = s as f64 * 0.25;
                    let main = [0.0, 0.75, 1.5, 1.75, 2.5, 3.0, 3.25, 3.75].contains(&p);
                    if main {
                        hits.push((p, 0.15, 2, s % 2 == 1, 1.0, false));
                    } else if roll() < 0.35 {
                        hits.push((p, 0.06, 2, s % 2 == 1, 0.35, true)); // a muted ghost
                    }
                }
            }
        }
        for (p, len, kind, up, vol, mute) in hits {
            let t = b.start + (p * spb) as u64;
            if t >= b.end {
                continue;
            }
            let Some(c) = latest(&comp, t + (0.1 * spb) as u64, (8.0 * spb) as u64) else { continue };
            let pcs: Vec<u8> = c.sound.notes().iter().map(|n| n % 12).collect();
            let root = latest(&bass, t + (0.1 * spb) as u64, (2.0 * spb) as u64)
                .and_then(|e| e.sound.notes().first().copied())
                .or_else(|| c.sound.notes().iter().min().copied())
                .unwrap_or(48)
                % 12;
            let mut notes = if kind == 4 { vec![place(root, 40)] } else { voicing(&pcs, root, kind) };
            if up {
                notes.reverse();
                notes.truncate(notes.len().min(3).max(1)); // up strums catch the top strings
            }
            let end = t + ((len * spb) as u64).max(1);
            let step = strum_ms / 1000.0 * sample_rate as f64;
            for (j, &n) in notes.iter().enumerate() {
                let s = t + (j as f64 * step * if up { 0.7 } else { 1.0 }) as u64;
                let vel = (template.volume as f32 * vol * if mute { 0.8 } else { 1.0 }).round().clamp(1.0, 15.0) as u8;
                add.push(NoteEvent { ch, start: s, end: end.max(s + 1), sound: Sound::Note(n), volume: vel, gain: template.gain,
                    tie: false, slur_out: false, inst: 0, fx: Default::default(), seq, ..template });
                seq += 1;
            }
        }
    }
    events.extend(add);
}
