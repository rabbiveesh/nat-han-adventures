# Changelog

All notable changes to bandstand are documented here. Format loosely follows
[Keep a Changelog](https://keepachangelog.com/); versions are the published crate
versions. A release needs a `## v<version> — <date>` section: its body becomes the
GitHub Release's notes.

## Unreleased

- **Training roles** (`live::roles`), for lead-vs-accompaniment stem separation: rewrites of
  a tapped take's notes. `one_pianist` makes the lead and the piano one pianist's two hands
  (phrase by phrase: block chords in close position under the tune, half of them locked hands;
  left-hand shells under the line; or the two hands as they were). `guitar_comp` replaces the
  big band's guitar with a rhythm guitarist comping in each bar's feel (swing shells, bossa,
  samba partido-alto, rock power chords, funk chanks), strummed string by string, or in one of
  the idioms the feel allows (`RhythmStyle::for_feel`): pop arpeggios with sus chords,
  neoclassical pedal riffs, Motown double-stops, disco scratches, reggae/ska skanks, the
  Jimmy Reed boogie, punk downstrokes, metal chugs and gallops, Travis picking, country
  boom-chick, salsa montuno, highlife lines, 80s power-chord pedals.
- **A pianist who comps** (`live::pianist`), another training role: replaces a tapped take's
  piano with two hands on a keyboard playing the same chart. Twenty-four manners by feel and
  tempo, one to an 8-bar section or half of one (`Manner`: Charlestons from any 8th, Garland's
  offbeats, two-bar conversations that echo the soloist's rhythm, shells, pads, stride and broken
  stride, Garner's quarters, fourths, rolled tenths, broken chords, Barry Harris's
  sixth-diminished movement, big-band riffs, a counter-line above the tune, a walking left hand,
  a hymn, an offbeat and a vamp after Keith Jarrett, changes struck an 8th early and held over
  after Bill Evans, locked hands, church triads, bossa, samba,
  montuno, rock, funk, clav). Voice-led rootless, spread, quartal, upper-structure, cluster and
  octave voicings with altered dominants. Inside a held chord: suspensions that resolve, line
  clichés, inner voices leading to the next chord. The sustain pedal, changed as voices move;
  keys struck a few ms apart, behind the beat as measured on trio records, the spot wandering
  slowly as the band's own players' do. An upbeat before a change plays the coming chord, in the
  middle of the bar too. With `Take::one` the
  lead is the same pianist's right hand and the comp isn't always under it: it crosses the line,
  and no key is ever under both hands.
- `examples/stems.rs`: `--piano-comp`, `--manner <manner>`, `--bpm N`.
- `examples/stems.rs`: `--lead-program N` (the lead's GM program; still rolled when given, so
  a seed rolls the same everything else), `--one-pianist`, `--guitar-comp`,
  `--rhythm-program N`, `--feel <feel>`; the take's JSON records them.
- A ninth minor turnaround, "i II7b9 V7" (`TURNS[30]`), from the last two bars of a
  Sevivon tag: each held note the third of the next dominant.
- **Voicings.** The big band's sections voice their chords by a shape rolled each chorus
  (`live::voicing`): drop 2 as before, drop 2 and 4, spread, fourths, stacked fifths with
  a crunch, clusters, upper-structure triads and the theme's own intervals. Passing notes
  can take a diminished chord, planing, plain chord tones, any chord that doesn't clash,
  Barry Harris's sixth-diminished (borrowing toward the next chord), or the next chord's
  tones early. Voices balance as top, lead, even or pyramid (per-note velocity,
  `Fx::balance`), and sections thin to two or three voices, never with a half step or a
  minor 9th under the lead or a second down low. `Input::ForceVoicing`, `ForcePassing`,
  `ForceBalance`, `ForceVoices`; `CommittedBar::voicing`.
- **Turnarounds** (Dave Berkman's, *The Jazz Harmony Book* ch. 7): `chorus::TURNS`, 22 of
  them (diminished passing chords, modal interchange, tritone subs, Lady Bird). An intro is a
  turnaround twice round, a ii–V or sus vamp over a pedal, or the tune's last four
  (`IntroKind::Turn`, `IntroKind::all`; Vamp, Rhythm, Dameron and Chromatic are turnarounds
  now). The tag ending goes round on a different one each time (`EndBar::turn`).
- **A signature turnaround**: a performance plays one turnaround (the intro's, else one the
  band picks; `Engine::turnaround`) wherever the tune has a turnaround of its own (the two
  bars before a section that starts home, `chorus::TurnSpot`): behind a solo as it is, under
  the tune only where it or a relative (`chorus::relatives`) fits the melody's strong beats
  and long notes (`chorus::turn_fits`), more often as the comp loosens (`SubKind::Turnaround`,
  `Input::ForceSpots`). The tags and the tag ending play it too. Minor turnarounds join
  `TURNS` (`MAJOR_TURNS`, `in_mode`) for minor tunes and sections.
- **Round again**: after a solo chorus on a tune that ends home, the band can go round its
  last two bars on a turnaround while the soloist blows on (4 to 8 bars, then the next
  chorus), more often as the band loosens (`chorus::tag_for`, `BandPlan::tag`, label
  "ROUND AGAIN"). `Input::ForceTag`, `Input::ForceTurn`.
- **Power chords** (Berkman's): `voicing::Style::Power`, the colour chords Δ7#5, -Δ7, -7b6,
  oΔ7, 7sus4b9 and 7sus4(3) on the chord's own root, and among the free passing chords.
- **Soli everywhere.** A head's sax soli eight gets the quartet's counterpoint too
  (`soli::plan_eight`: block chords most often, a counterpoint texture otherwise), and the
  locked texture (a soli chorus's climax) block-voices the tune with the chorus's voicing.
  `Input::ForceSoli` picks the texture.
- **Call and response.** While the upper sections answer the head (`UpperRole::Answers`),
  the lead plays the tune as a call (`arranger::call_phrasing`): a note held two beats or
  more stops after one, a quarter or longer is played short, 8ths stay as written (a note
  and its turns or grace notes count as one), so the answers find more rests, and behind a
  call they answer in a one-beat breath too (a 1.5-beat rest otherwise): about half again as
  many answers in a chorus of Body and Soul, twice as many over Sevivon.
  On by default with the horns on the stand; `EngineConfig::call_and_response` turns it off
  (a new field: a struct literal without `..Default::default()` needs it).
- **Fix:** `Input::SetChannelGain { ch: 4, .. }` set the chip drums' level instead of the
  third pulse's.
- **Five.** A song can be in 5/4 with a chord chart (`meter = 5/4`; two chords to a bar
  split 3+2, `chart::parse_in`). Every bar has pulses (`live::arrange::pulses`: in five,
  0, 1½, 3 and 4, the 3 as two dotted quarters): the walking bass steps on them, the
  two-feel bass plays the 3 and the 2, the Charleston, Freddie Green and stop-time hats
  follow them, and a pulse is never swung (`synth::apply_swing_in`). No feels in five, as
  in the waltz. The band's hits are a `u32` of 16ths (a bar up to 8 beats).
- **The sections hear the soloist's plan**: the lead's line forecast
  (`soloist::Line::plan_ahead`) reaches the arranger (`Musician::ahead`): an answer
  leaves a phrase that's only breathing at the bar line alone, and in a rest rings on
  into the next bar up to where the soloist comes back in. A section's landing notes
  (an answer's last, a riff's long notes on one and three) are aimed as the featured
  soloist aims a phrase's end (`soloist::target_weights`: 3 5 7 and 9ths, a dominant's
  tensions as often as they take them).
- **Low horns.** `EngineConfig::horns` puts a bass trombone, a bari and a tuba on the
  stand (`live::horns`), each on a channel of its own (5 on). Per 8-bar section they
  double the bass line (unison or octaves), hold a pedal, pad root-position long notes,
  hit ONE, lay out, or take the line while the bass lays out; rolled from the seed by
  the chorus, or `Input::ForceLowEnd`. No horns (the default) changes nothing.
- **Big band.** A Freddie Green rhythm guitar (four to the bar, root-7-3 shells) and the
  upper sections (four trumpets, two altos, two tenors, a channel each), voiced from the
  arranging books: four-way close under the tune, drop 2, diminished passing chords,
  guide-tone pads, brass punches on the band's hits. Per section a role (soli, tutti,
  pads, punches, tacet), or `Input::ForceUpper`. `Horns::BIG_BAND`, `Horns::ALL`.
- **The arranger** (`live::arranger`) plans the upper sections a chorus at a time. In a
  head the tune is passed round (the lead, a sax soli, a trumpet, tenor or alto standing
  up, tutti on the last eight); in a solo chorus the soloist stands up from a section
  that suits them (Miles and Pops on trumpet, Trane, Sonny and Wayne on tenor, Bird on
  alto) and the backgrounds build behind them: alone, pads, then a two-bar riff (one
  per chorus, sometimes the tune's own opening rhythm, its theme) or answers in the
  soloist's rests. The theme plays the intro; in a shout the brass call and the saxes
  answer. New roles `Riff` and `Answers`; `Input::ForceMelody`; `CommittedBar::melody`.
- **Phrasing** (SoundFont voices): `Fx::swell` (a crescendo, or fp-crescendo), and the
  SoundFont now plays `Fx` slides and falls with the pitch bend (a 12-semitone range) and
  expression, so the lead's falls sound too. The sections phrase like a band: an 8th on
  the and accented, a phrase's last note clipped, quarters detached, long notes swelling,
  falls and doits off phrase ends, a build through each 8 bars; the low horns' held hits
  are struck and swell back.
- `FontVoicing::big_band` balances the band as big band records do (drums up, bass and
  guitar down); `FontVoicing::trims` sets any channel's level (MIDI expression).
- **Sections sound like players** (SoundFont): each voice of a section chord a few ms
  off and its own velocity, the lead voice on top; the guitar strums; held horn notes
  grow a vibrato (CC 1). `big_band` picks the jazz kit (the drum channel's program now
  picks the kit) and the guitar plays the GM jazz guitar. Tried with GeneralUser GS.
- **Inner voices**: each section's pads take a device: a bloom (from a unison out to the
  voicing in contrary motion), a pyramid (voices entering bottom up), a line cliché in
  an inner voice, or a 4-3 suspension.
- A new note takes its channel's bend, expression and vibrato over (a fall no longer
  drags the next note flat).
- **Call and response**: an answer echoes what the band just heard, the line's last two
  to four notes in their rhythm and contour (or upside down), else one of the tune's own
  motifs, else a stock answer; a riff is the tune's motif half the time (three quarters
  in a shout), taken from any of its first four phrases; punches with no planned hits
  kick the tune's anticipations. The sections are busier (they lay out far less, a free
  band's riff plays on without breathing, an answer can come every bar) and the riffs
  louder.
- **Mixed like a big band record** (SoundFont): `big_band` puts the horns on top (the
  trumpets the apex, the saxes a few dB under, the low horns and drums under them, the
  bass, piano and guitar the floor), the stage panned (saxes left, brass right, piano
  left, guitar right, soloist, bass and drums centred) with a room round the horns and
  the rhythm section drier, and the piano plays in the holes: with upper sections on the
  stand its chords drop out where a section chord is struck or held.
- **Dynamics you can hear** (SoundFont): the velocity curve follows the musicians'
  volume about as a player's level goes (12 against 15 about 3 dB, 6 about 13 dB; it was
  under 3 dB across the whole range), every single note struck a little differently, and
  the default gain up to match (3.0). With sections the tune is shaped like a horn
  player shapes it (louder up high, the 8th before an and ghosted, long notes swelling,
  the section rising to its seventh bar); the sections play two under what's asked, so
  accents and the build (now to +3) have room, and the punches build and lean on
  anticipations. `big_band`'s trims rebalanced to keep each part's level.
- **The devices in more places**: each pass picks its colour (a device, unison or not, an
  ending). A riff's long notes open up with the device and its quick ones go unison; an
  answer can start in unison and bloom on its last note; the shout plays its fast notes in
  octaves (trumpets over saxes) and ends a phrase in a wedge (top up, bottom down a half
  step at a time) or a bloom.
- **Less is more**: the sections and low horns lay out far more, a riff behind a soloist
  breathes two bars on and two off, one answer a bar at most.
- **Soli with sections**: in a soli chorus the saxes play the quartet's counterpoint
  itself (the tune and the alto line on the altos, the tenor line on the tenors), up
  front; the block-chord soli is louder.
- With upper sections on the stand the band reharms a third as often, and only behind
  a solo (`BandInput::sections`).
- `Yes! We Have No Bananas` (1923) joins the library.
- **When the Saints** as it's sung: bar 1 is "saints" with the pickup at the end of the last
  bar (each phrase on its eight's ONE), the "Oh Lord I want to be in that number" line in its
  real rhythm, the chords under it. An intro's last bar plays a tune's own written pickup
  (three notes or more after beat 1) instead of a scale run.
- **Breaking:** `tiger_rag` is now `hold_that_plunger` ("Hold That Plunger"): it was never
  Tiger Rag, just our own rag.
- **Tiger Rag** (1917) joins the library as `tiger_rag`, transcribed from the sheet: the
  first strain (Bb, the stop-time break strain in F over a chromatic bass, Bb again) and the
  "hold that tiger" chorus, 56 bars.
- **Muskrat Ramble** as written (from a lead sheet): in Ab, 48 bars, the first strain's eight
  four times (to C minor and back home) and the second strain; it was a loose guess before.
- **Stems** (`soundfont`): `Engine::tap` / `take_tapped` collect every committed note;
  `live::stems` renders each part dry and mono through its own synth (they sum to the
  mix exactly) and writes its notes as text. `examples/stems.rs` makes seeded takes.
- `Input::SetChannelGain` mutes or levels any channel, the horns' too.
- **Breaking:** `font::CHANNELS` is 16 (a MIDI channel per engine channel), so
  `FontVoicing::programs` is `[Option<u8>; 16]`; `FontVoicing::with(ch, program)` sets
  one. `FontVoicing::combo` voices the horns too.

## v0.1.0 — 2026-11-07

The first release: the music engine behind Nat Han Adventures, as its own crate.

- **A live band in an NES-style synth.** Songs in MML with a chord chart, rendered a
  few milliseconds ahead of the speaker so a game can steer the band as it plays:
  reharmonised filters, feels (bossa, samba, rock, funk), arranged choruses
  (stop-time, breaks, riffs, soli in four voices, a shout chorus a key up), intros
  and endings.
- **Soloists like measured players.** Miles, Trane, Bird, Sonny, Wayne and Pops,
  from statistics of their transcribed solos (never their phrases), with each
  soloist's bassist walking under them, and the band reharmonising to suit them.
- **Off the grid.** Tempo drift, each player's pocket, and the mix ducking under
  the lead, measured from records.
- **12 public-domain tunes compiled in,** with their player profiles and bass lines.
- **No Bevy and no audio backend in the core;** builds for wasm. Features: `kira`
  (a kira `Sound` that plays engines on the audio thread), `reflect`
  (`bevy_reflect::Reflect` on the music types), `soundfont` (any channel through a
  General MIDI `.sf2`, live, via rustysynth).
