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
