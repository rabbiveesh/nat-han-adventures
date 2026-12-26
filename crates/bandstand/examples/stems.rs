//! A take as stems, for training a stem separator: every part's dry mono audio and its notes,
//! plus the mix and what was chosen.
//!
//! ```text
//! cargo run --release -p bandstand --features soundfont --example stems -- \
//!     /usr/share/sounds/sf2/FluidR3_GM.sf2 out/ [--seed N] [--song stem] [--horns bone4,bari,tuba]
//!     [--low unison|octave|pedal|pads|hits|tacet|alone]
//!     [--upper soli|tutti|pads|punches|riff|answers|tacet] [--melody lead|trumpet|alto|tenor]
//!     [--chorus shout|soli|...] [--passes N]
//!     [--freedom 0..1] [--lead-program N] [--one-pianist] [--piano-comp] [--manner m] [--bpm N]
//!     [--guitar-comp] [--rhythm-program N] [--feel swing|bossa|samba|rock|funk]
//! ```
//!
//! `--lead-program` sets the lead channel's GM program (0 acoustic grand, 4 electric piano, ...)
//! instead of rolling it from the seed: with `--melody lead`, the lead part is then a piano playing
//! the tune and the solos over the piano part's comping. `--one-pianist` then makes the two one
//! pianist's hands ([`bandstand::live::roles::one_pianist`]: block chords under the tune, left-hand
//! shells under the lines). `--piano-comp` hands the piano part to a pianist who comps with both hands and
//! the pedal, a manner to each 8-bar section ([`bandstand::live::pianist`]; `--manner stride` for
//! one all through); with `--one-pianist` too, the lead is that pianist's right hand (in place of
//! the simpler rewrite above). `--bpm` plays the tune at another tempo (a ballad comps nothing like
//! a burner). `--guitar-comp` puts a rhythm guitarist on the guitar channel, comping in
//! each bar's feel ([`bandstand::live::roles::guitar_comp`]), on GM `--rhythm-program` (26 jazz by
//! default); `--feel` forces the band's feel.
//!
//! GeneralUser GS (S. Christian Collins; free for any music, commercial included) sounds
//! far less like a keyboard than FluidR3 here: https://github.com/mrbumpy409/GeneralUser-GS.
//!
//! Anything not given is rolled from the seed (the song, who's on the stand, the freedom), so
//! `--seed 1..1000` makes a thousand different takes. Writes, at 44.1 kHz:
//! `<song>-<seed>-<part>.wav` (mono f32, dry; parts: lead, piano, bass, drums, tenor, bone4,
//! bari, tuba, guitar, trumpets, altos, tenors), `<song>-<seed>-<part>.txt` (its notes: `start end note volume gain tie slur`,
//! [`bandstand::live::stems::events_txt`]), `<song>-<seed>-mix.wav` (the sum) and
//! `<song>-<seed>.json` (the choices, and each bar's chorus and low-horn role).

use std::collections::BTreeMap;
use std::path::Path;

use bandstand::Frame;
use bandstand::live::chorus::{Call, Chorus};
use bandstand::live::font::FontVoicing;
use bandstand::live::horns::{Horn, Horns, LowRole, Melody, UpperRole};
use bandstand::live::{Engine, EngineConfig, Input, library, pianist, roles, stems};

const RATE: u32 = 44_100;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |args: &mut Vec<String>, name: &str| -> Option<String> {
        let i = args.iter().position(|a| a == name)?;
        let v = args.get(i + 1).cloned();
        args.drain(i..(i + 2).min(args.len()));
        v
    };
    let seed: u64 = flag(&mut args, "--seed").map_or(1, |s| s.parse().expect("seed"));
    let song_arg = flag(&mut args, "--song");
    let horns_arg = flag(&mut args, "--horns");
    let low = flag(&mut args, "--low").map(|s| LowRole::parse(&s).unwrap_or_else(|| panic!("no role `{s}`")));
    let upper = flag(&mut args, "--upper").map(|s| UpperRole::parse(&s).unwrap_or_else(|| panic!("no role `{s}`")));
    let melody = flag(&mut args, "--melody").map(|s| Melody::parse(&s).unwrap_or_else(|| panic!("no melody `{s}`")));
    let chorus = flag(&mut args, "--chorus").map(|s| Chorus::parse(&s).unwrap_or_else(|| panic!("no chorus `{s}`")));
    let passes: u64 = flag(&mut args, "--passes").map_or(2, |s| s.parse().expect("passes"));
    let freedom_arg: Option<f32> = flag(&mut args, "--freedom").map(|s| s.parse().expect("freedom"));
    let rhythm_program: Option<u8> = flag(&mut args, "--rhythm-program").map(|s| s.parse().expect("rhythm program (0..127)"));
    let guitar = args.iter().position(|a| a == "--guitar-comp").map(|i| args.remove(i)).is_some();
    let feel_arg = flag(&mut args, "--feel").map(|s| bandstand::live::feel::Feel::parse(&s).unwrap_or_else(|| panic!("no feel `{s}`")));
    let one_pianist = args.iter().position(|a| a == "--one-pianist").map(|i| args.remove(i)).is_some();
    let manner = flag(&mut args, "--manner").map(|s| pianist::Manner::parse(&s).unwrap_or_else(|| panic!("no manner `{s}`")));
    let piano_comp = args.iter().position(|a| a == "--piano-comp").map(|i| args.remove(i)).is_some() || manner.is_some();
    let bpm: Option<f32> = flag(&mut args, "--bpm").map(|s| s.parse().expect("bpm"));
    let lead_program: Option<u8> = flag(&mut args, "--lead-program").map(|s| s.parse().expect("lead program (0..127)"));
    if args.len() < 2 {
        eprintln!("usage: stems <font.sf2> <out dir> [--seed N] [--song stem] [--horns bone4,bari,tuba] [--low role] [--upper role] [--melody m] [--chorus c] [--passes N] [--freedom f] [--lead-program N] [--one-pianist] [--piano-comp] [--manner m] [--bpm N] [--guitar-comp] [--feel f]");
        std::process::exit(2);
    }
    let font = FontVoicing::load(&std::fs::read(&args[0]).expect("read the soundfont")).expect("parse the soundfont");
    let out = Path::new(&args[1]);
    std::fs::create_dir_all(out).expect("out dir");

    // The dice.
    let mut rng = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut roll = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng >> 11) as f64 / (1u64 << 53) as f64
    };
    let song_stem = song_arg.unwrap_or_else(|| library::FILES[(roll() * library::FILES.len() as f64) as usize].0.to_string());
    let horns = match horns_arg {
        Some(s) => Horns::parse(&s).unwrap_or_else(|| panic!("bad --horns `{s}`")),
        None => {
            let mut h = Horns::NONE;
            for (horn, p) in [(Horn::BassTrombone, 0.85), (Horn::Bari, 0.85), (Horn::Tuba, 0.3), (Horn::Guitar, 0.7), (Horn::Trumpets, 0.7), (Horn::Altos, 0.7), (Horn::Tenors, 0.7)] {
                if roll() < p {
                    h = h.with(horn);
                }
            }
            if h.is_empty() { Horns::LOW } else { h }
        }
    };
    let freedom = freedom_arg.unwrap_or_else(|| 0.4 + 0.5 * roll() as f32);
    // (Rolled even when given, so the same seed rolls the same everything else.)
    let rolled_lead = [56, 56, 65, 66, 71][(roll() * 5.0) as usize];
    let lead = lead_program.unwrap_or(rolled_lead);

    let mut song = library::load(&song_stem).unwrap_or_else(|e| panic!("{e}"));
    if let Some(bpm) = bpm {
        song.bpm = bpm;
    }
    let config = EngineConfig { seed, horns, ..EngineConfig::default() };
    let mut e = Engine::with_config(&song, RATE, config).expect("engine");
    let mut voicing = FontVoicing::big_band(font).with(0, Some(lead));
    if let Some(p) = rhythm_program {
        voicing = voicing.with(bandstand::live::horns::Horn::Guitar.ch(), Some(p));
    }
    e.use_font(voicing.clone()).expect("font");
    e.tap(true);
    e.post(Input::LevelStart);
    e.post(Input::SetFreedom { lead: freedom, comp: freedom, bass: freedom, drums: freedom, dynamics: 0.5 });
    e.post(Input::ForceLowEnd(low));
    e.post(Input::ForceUpper(upper));
    e.post(Input::ForceMelody(melody));
    if feel_arg.is_some() {
        e.post(Input::ForceFeel(feel_arg));
    }
    if let Some(chorus) = chorus {
        e.post(Input::ForceChorus(Some(Call { chorus, key_up: false })));
    }
    let bars = e.shape().bars as u64 * passes;
    let mut buf = [Frame::ZERO; 1024];
    let mut t = 0u64;
    let mut seen: BTreeMap<u64, String> = BTreeMap::new();
    let mut gbars: BTreeMap<u64, roles::GuitarBar> = BTreeMap::new();
    let mut pbars: BTreeMap<u64, pianist::Bar> = BTreeMap::new();
    let mut events = Vec::new();
    // (A one-shot, the jingle, plays once and ends: stop when it has.)
    while e.beat_clock().position.bar < bars && !e.finished() {
        e.fill(&mut buf);
        t += buf.len() as u64;
        events.extend(e.take_tapped());
        for b in e.state().upcoming.iter().filter(|b| b.slot.index < bars) {
            gbars.entry(b.slot.index).or_insert(roles::GuitarBar {
                start: b.slot.start,
                end: b.slot.end,
                beats: e.shape().bar_beats,
                feel: b.band.feel,
            });
            if piano_comp && !pbars.contains_key(&b.slot.index) {
                pbars.insert(b.slot.index, pianist::Bar::of(&e, b));
            }
            seen.entry(b.slot.index).or_insert_with(|| {
                format!(
                    "{{\"bar\":{},\"pass\":{},\"song_bar\":{},\"chorus\":\"{}\",\"feel\":\"{}\",\"low\":\"{}\",\"upper\":\"{}\",\"melody\":\"{}\",\"soloist\":\"{:?}\"}}",
                    b.slot.index,
                    b.slot.pass,
                    b.slot.song_bar,
                    b.band.chorus.slug(),
                    b.band.feel.slug(),
                    b.low.map_or("", LowRole::slug),
                    b.upper.map_or("", UpperRole::slug),
                    b.melody.map_or("", Melody::slug),
                    b.soloist
                )
            });
        }
    }
    // Only the bars played; let the last notes ring a second.
    events.retain(|ev| ev.start < t);
    if guitar {
        let gb: Vec<roles::GuitarBar> = gbars.values().copied().collect();
        roles::guitar_comp(&mut events, &gb, bandstand::live::horns::Horn::Guitar.ch(), RATE, seed);
    }
    let mut manners = Vec::new();
    if piano_comp {
        let pb: Vec<pianist::Bar> = pbars.into_values().collect();
        manners = pianist::comp(&mut events, &pb, RATE, seed, pianist::Take { one: one_pianist, manner });
    } else if one_pianist {
        roles::one_pianist(&mut events, 60.0 / e.shape().bpm as f64 * RATE as f64, seed);
    }
    let len = events.iter().map(|ev| ev.end).max().unwrap_or(t).min(t) + RATE as u64;
    let parts = stems::render(&voicing, RATE, &events, len).expect("render");
    let name = format!("{song_stem}-{seed}");
    for s in &parts {
        std::fs::write(out.join(format!("{name}-{}.wav", s.name)), stems::wav_f32(&s.samples, RATE)).expect("write wav");
        std::fs::write(out.join(format!("{name}-{}.txt", s.name)), stems::events_txt(&s.events)).expect("write events");
    }
    let mix = stems::mix(&parts, |_| true);
    let peak = mix.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    std::fs::write(out.join(format!("{name}-mix.wav")), stems::wav_f32(&mix, RATE)).expect("write mix");
    let json = format!(
        "{{\"song\":\"{song_stem}\",\"seed\":{seed},\"bpm\":{},\"sample_rate\":{RATE},\"samples\":{len},\"freedom\":{freedom},\"lead_program\":{lead},\"one_pianist\":{one_pianist},\"piano_comp\":{piano_comp},\"manners\":[{}],\"guitar_comp\":{guitar},\"forced_feel\":\"{}\",\"horns\":\"{}\",\"forced_low\":\"{}\",\"forced_chorus\":\"{}\",\"peak\":{peak},\"parts\":[{}],\"bars\":[\n{}\n]}}\n",
        e.shape().bpm,
        manners.iter().map(|m| format!("\"{}\"", m.map_or("", |m| m.slug()))).collect::<Vec<_>>().join(","),
        feel_arg.map_or("", |f| f.slug()),
        horns.slugs(),
        low.map_or("", LowRole::slug),
        chorus.map_or("", Chorus::slug),
        parts.iter().map(|s| format!("\"{}\"", s.name)).collect::<Vec<_>>().join(","),
        seen.values().cloned().collect::<Vec<_>>().join(",\n")
    );
    std::fs::write(out.join(format!("{name}.json")), json).expect("write json");
    println!("{name}: {:.1} s, parts {}, peak {peak:.2}", len as f64 / RATE as f64, parts.iter().map(|s| s.name).collect::<Vec<_>>().join(" "));
}
