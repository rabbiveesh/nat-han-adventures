# Nat Han Adventures

A 2D platformer (crate `nat-han-adventures`): a brave little poo named Nat (the hero) runs, jumps and toot-double-jumps through 10 levels
of increasingly unsanitary terrain, followed everywhere by **Han the plumber**, his sidekick. The hero is named **Nat** (Nat + Han = the brother, Nathan).
Golden nuggets are the coins; toilet-paper holders are checkpoints; a plunger with a flag is the goal.
The soundtrack is chunky 8-bit covers of public-domain (pre-1931) jazz standards, synthesized at runtime.
It's a (loving) prank on the dev's brother: keep it cartoonish and silly, never genuinely gross.

## Ground rules
- **Rust everywhere. Use maintained crates where they fit**; hand-rolled where feel matters
  (platformer physics is hand-rolled on purpose: tile AABB collision gives tight, responsive control).
- Versions are pinned to **Bevy 0.19.1**. Model knowledge of Bevy APIs is often stale, so before
  using an API, grep the crate source/examples in `~/.cargo/registry/src/*/<crate>-<ver>/`.
  (Bevy 0.17+ calls buffered events *messages*: `#[derive(Message)]`, `add_message`, `MessageReader/Writer`.)
- **No asset files** except the font (`assets/fonts/PressStart2P-Regular.ttf`, OFL, loaded via
  `include_bytes!`). Sprites are generated from ASCII pixel grids (`src/art`), music/sfx from a synth
  (`crates/bandstand`), levels are `include_str!`'d text (`levels/`). The web build loads nothing at runtime.
- **Never use xdotool or anything that grabs the user's screen/focus/keyboard.** The user works on this
  machine. Avoid `trunk build --release` (slow fat-LTO) unless asked; CI does that.
- Builds use `kache` as rustc-wrapper (machine-local `.cargo/config.local.toml`, gitignored).

## Layout
- `src/lib.rs`: `gameplay` (headless-testable: state, input, events, save, game) vs `presentation`
  (art, visuals, ui, audio). Tests build an app from `gameplay` alone on `MinimalPlugins`.
- `src/state.rs` AppState (Title, LevelSelect, Playing{Running,Paused}, LevelComplete, Victory) + `CurrentLevel`.
- `src/input.rs` leafwing `Action`s on one global entity: `Single<&ActionState<Action>>`.
- `src/events.rs` gameplay messages (NuggetCollected, Jumped, Landed, PlayerDied, ...).
- `src/level.rs` the ASCII level format (documented at the top of the file, gate marks
  included) and parser; `src/level/validate.rs` the level validator (reachability, platform carry, gates,
  splat stains, grease chutes, Han's gates, teaching hints); `src/level/nav.rs` Han's lazily
  built nav graph; `src/level/buddy.rs` Han's physics and reflexes (shared by the game and the
  validator). Pure and wasm-safe; `tests/levels.rs` runs the validator on the campaign.
- `src/game/` simulation (+ `visuals_plugin`: sprites, animation, camera, particles).
  `src/game/crushers.rs` the gadget tiles that move or break: crushers (`X`/`<`/`>` blocks on a
  slam/hold/creep cycle, `crusher@c,r: phase= beat=N`: `beat` slams on the music's ONE every N
  bars), crumbling platforms (`-`), bricks (`%`, smashed from below) and beat blocks (`[` red on
  even bars, `]` blue on odd ones, swapped from `Groove::clock`); trampolines (`T`), conveyor
  belts (`{` `}`), fans (`*`, `Level::updraft`) and bumpers (`(` `)`, rubber ducks) are all
  `step_body`. `levels/playground/gadgets.txt` has every one (not in the campaign yet:
  `Topic::GADGETS`); free play's "gadget run" and "beat hall" rooms use them; `tests/gadgets.rs`
  (headless tests set `Groove::clock` themselves: nothing plays the music there).
  `src/game/han/` is Han, the AI buddy (`docs/han-buddy.md`); `tests/han.rs` and
  `tests/han_campaign.rs` play him headless.
- `src/adapt/` the adaptive difficulty engine (pure reducers); `src/game/adaptive.rs` wires it
  into play: story deaths/checkpoints → the invisible `Assists` (coyote, buffer, hitboxes, rafts,
  Han's eagerness, a hidden midway respawn, hint repeats), Han's encouragement, the band's
  freedom. Story segments are also per-skill evidence in the profile free play uses (every
  `PlayerDied` carries its cause and skill, `hazards::death_skill` from the gate marks); a death
  at a skill the profile finds easy is a *slip*, and only slips set the band laughing
  (`EasySkills`). `AssistMode` picks story / free play / manual (tests). Never shown on screen.
- `src/art/` `Sprites` resource + `SpriteId`: pixel art built at startup.
- `crates/tilebody/` the body physics as its own crate (shared with Latka Adventures): `Tile` and the
  gadget constants, the `Grid` trait (`Level` implements it), `Body`/`Fall`/`step_body`; the game's
  feel (`player_body`, `fall_of`, `tile_mood`) stays in `src/game/physics.rs`.
- `crates/adapt_engine/` the adaptive engine's pure logic as its own crate (shared with Latka),
  generic over a `SkillSet`; `src/adapt/` names Nat Han's skills (`Skill`), aliases the engine's
  types for them, and keeps `sim` (synthetic players).
- `crates/bandstand/` the music engine as its own crate (workspace member, no Bevy, no audio
  backend, builds for wasm; `kira` feature: `live::playback`, `reflect` feature: Reflect derives;
  renders its own `Frame`; `soundfont` feature: `live::font`, channels played through a General
  MIDI `.sf2` via rustysynth, live, per channel, for the ear-training game, never in Nat Han;
  `cargo run --release -p bandstand --features soundfont --example font_render` renders chip vs font). A big band (`live::horns`: bass trombone, bari, tuba doubling the bass line, pedals, pads, hits; a Freddie Green guitar; trumpet/alto/tenor sections in four-way close and drop 2, planned a chorus at a time by `live::arranger`: the tune passed round, soloists standing up from their sections, riffs and answers building behind them, the lead phrasing the head as a call while the sections answer (`arranger::call_phrasing`, `EngineConfig::call_and_response`); `EngineConfig::horns`, off in the game) and stems (`live::stems`, `Engine::tap`; `--example stems`: a WAV and a note file per part, for training a stem separator; `--lead-program N` puts the lead on any GM program, `--one-pianist` and `--guitar-comp`/`--rhythm-program`/`--feel` rewrite the take's roles with `live::roles` first) are SoundFont-only. `live::roles` itself is not: `one_pianist` (lead and piano as one pianist's hands: block chords under the tune, left-hand shells) and `guitar_comp` (a rhythm guitarist in each bar's feel or one of the `RhythmStyle` idioms: arpeggios, pedal riffs, double-stops, disco, skank, boogie, punk, metal, Travis, country, montuno, highlife, 80s pedals), for lead-vs-accompaniment separation data. Its `src/` holds what was `src/audio/` (MML parser, NES-style synth
  blocks, sfx, the director, `live/`), re-exported as `crate::audio::*` so game paths are unchanged;
  its `music/` holds the songs, `.player` files and bass lines (inside the crate so it can be
  published). Below, `src/audio/live/` and `music/` mean those under `crates/bandstand/`.
  Releasing it: bump `version` in `crates/bandstand/Cargo.toml` (and Cargo.lock) and add a
  `## v<version> — <date>` section to `crates/bandstand/CHANGELOG.md`; merging to main tags
  `bandstand-v<version>`, publishes to crates.io and makes the GitHub Release from that section
  (`.github/workflows/release-bandstand.yml`; `scripts/bandstand/check-version.sh`,
  `scripts/bandstand/release-notes.sh v<version>` previews the notes).
- `src/audio/` the Bevy side: the plugin (`audio::plugin`: music + sfx on one kira manager;
  `AudioOutput::Headless` for tests) and capture.
- `src/audio/live/` the real-time music engine (game-free): the game's music, generated a few
  ms ahead of the speaker so the band follows play (filters land on the next bar line; the
  waltz switches meter at a shared bar line). Songs are `music/*.song` (with FamiTracker-style
  `[instruments]`: macros, kits, palettes; `@i name` in the MML). The musicians ornament by
  their freedom dial (`musician/`, `ornament.rs`; the bar's shared `band.rs` plan keeps hits,
  reharms, trades, flourishes and the feel in step); at high freedom the band picks feels on
  its own (`feel.rs`: bossa, samba, rock, funk sections; music only, never in the waltz; the funk bass plays two-bar riffs of our own, `music/bass/funk.riffs` / `riffs.rs`, shaped on Lakh MIDI funk lines, and the kick follows them); each pass is
  a chorus the band arranges by the dial (`chorus.rs`: two-feel, stop-time, breaks, riffs,
  strolling, soli, shout + key-up; the soli is four-voice counterpoint, `soli.rs`: a texture per
  8-bar section (front line, canon, chorale, answers, line cliché, locked drop-2), the tenor on a
  third pulse (VRC6-style, channel 4, only the soli plays it)), the band plays off the grid like players do: the tempo drifts up to 4 bpm either way over a pass (pushing into each 8-bar turn, settling after) (`Shape::drifting`, each bar its own tempo, a pass as long as written; held strict in Side B and levels on the beat, `plugin::strict_tempo`) and each player sits a few ms off the beat (`pocket.rs`, from measured trio and soloist data: drums on it, bass either side, comp behind, the lead laying back on the beat less as the tempo rises; funk/rock/samba drums keep their 16ths' shape from the Groove MIDI Dataset, `groove_ms`; `EngineConfig::on_grid()` for tests that check timing against the written notes); the comp and drums duck under the lead's phrases and the bass sits lower, to levels measured on records (`mix.rs`, off on the grid); the lead can solo like a measured player (`soloist.rs`; profiles in `music/players/*.player`, `player_file.rs`: Miles, Trane, Bird, Sonny, Wayne, Pops from statistics of their transcribed solos in the Weimar Jazz Database, never their phrases (and the funk and Latin feels' soloists, `funk.player` / `latin.player`, in those sections), and our own licks that rhyme with theirs (`[licks]`); each phrase aims its ending like theirs (`end_beats`, `end_push`, `end_tones`, `end_chromatic`: the target beat, an anticipation into it, the target's degree, a half step off it left hanging) and starts like theirs (`start_place`, `start_on`, `start_and`, `start_tones`, `start_chromatic`, `start_up`: the slot, the first note, the way the line heads; measured by `scripts/analysis/wjazzd_phrase_endings.py`, the other analyses beside it); seeing the chart ahead (`Changes::ahead`), each phrase plans a skeleton of voice-led target notes across the changes it crosses (by the chord, as Josh Walsh teaches Oscar Peterson's lines: 3 5 7 and the 9th (as the records have it) on major and minor chords, a tension on a dominant `dom_tensions` of the time, altered `altered` of those and more so into a minor chord, `target_weights`; with `dom_tensions` absent, R 3 5 7 9 about evenly as `scripts/analysis/results/strategies.txt` measured; mostly arch-shaped), gets into each strong-beat target by a device (`Device`: a half step, an enclosure, a scale run, a blues-scale run, an arpeggio, `devices`, `device_weights`), and plays between them in a mode (`Mode`: over the changes, scalar runs, or the key's blues scale, `modes`, `Changes::key`); every weighted choice goes through `soloist::choose`, its context a `Moment`, so a critic can lean it, an idea carries on as a 4-5 note cell taken into the next phrase in a new rhythm (`carry`; head restatements are rare, `motif`), each chorus takes a shape (`Arc`: arch, builds, front-loaded, flat, in the records' shares, about ±15%), its 16ths follow the player's share by tempo band (`sixteenths`; a dotted pair swings as 8ths above 180 bpm), its phrases and rests by tempo band (`phrase_tempo`, `rest_tempo`), lighter and busier bars through each 8-bar section and the turnaround (`sections`), strong-beat tensions resolving by step (`resolve`), long notes on chord tones, Pops' blue 3rds (`blue`), and the band reharms to suit it (`reharm`: rate, tritone subs, ii-Vs, from `scripts/analysis/results/reharm.txt`), and it listens: lands on the band's hits, comes in on a drummer's crash, leaves a fill room, picks up the comp's last figure; the comp answers in its breaths (`Orn::CompAnswer`); `EngineConfig::soloist`: by default a chorus each, passed round like a jam session, `soloist::take_the_solo`; the walking bass walks like the bassist on the soloist's records, `walkers.rs` / `music/bass/walking.bass`, from the Weimar Jazz Database's bass pitches: Chambers behind Miles, Garrison behind Trane, Carter behind Wayne...; a song can name its own, `bassist = bryant` in `[song]`: Sunny Side's paired quarters); level tunes open with a pedal/vamp intro, `Input::End`
  plays an ending (the jingle gets a Basie one);
  `cargo run --release --example ornaments` renders listening WAVs with a log of what fired
  per bar (`-- <dir> feels`: the feels; `-- <dir> choruses`: the choruses, combos with feels, whole shows; `-- <dir> soli`: soli choruses; `-- <dir> human`: on the grid vs as played; `-- <dir> soloists`: a blowing chorus by each soloist, and the anthem; `-- <dir> lineup`: the solo passed round; `-- <dir> walkers`: each soloist's bassist, the bass up front). Offline renders
  (`synth::render_song_with`, `examples/render_audio`, `examples/live_render`) run the same
  engine. `NATHAN_MUSIC=waltz+ji cargo run` forces the filters.
- `src/freeplay/` FREE PLAY: room templates per skill (registry in `templates.rs`), generator
  (seeded dice + `validate::check_room` with a lean jump set, re-roll on failure), rooms stitched
  pipe-to-pipe into one growing level, the adaptive engine picks each next room. On web the
  validation runs in a Web Worker (`offload.rs`; `src/bin/roomgen.rs`, a second Trunk wasm in
  `index.html`): only the plan and the verdict cross as text, the game redraws the room and
  checks its fingerprint, and falls back to the main thread on any mismatch or worker error.
  `cargo run --release --example freeplay_rooms` reports validity/timing per template and band.
  Once B1 is cleared, a run now and then hands a room to Han alone (`alone.rs`: Side B's
  building blocks, more with each Side B level cleared, at most three calls' worth: the room's
  set list, `alone::setlist_for`, read off its gates and drips; Nat waits in the pipe, the set
  list comes up, a rewind rewinds only the room, `sideb::start_room`). Those are built with their
  solution, not validated: `tests/side_b.rs` plays them (`SIDE_B_ROOMS=n` seeds, `try_a_room`).
- `src/freeplay/blocks.rs` Side B's building blocks: a cursor `Builder` whose pieces (pits,
  walls, drips, shafts, trapezes, doors, bridges, drums, ferries, springboards, the scratch
  back, the shelf and deck forks...) draw themselves with the plan that gets Han through (calls
  with their leads, hits where the beat blocks' colours want them, holds on the record);
  `pick` chooses a fork's way, so a level is built once per route on one grid.
  `cargo run --example side_b_levels` builds B1-B3 and B5-B7 from them and writes the level files
  and `levels/side-b/routes.txt` (the routes `tests/side_b.rs` plays); edit the example, not
  the text.
- `src/game/encore.rs` the story's ending: level 10's goal starts an encore lap (free calls,
  the band all out, a shout chorus a key up), then a Basie ending whose last chord (`FinalHit`,
  the engine's `end_step`) knocks Nat into the throne; Han dives and misses; FLUSH; to be
  continued (into NAT ALONE, the second world). Each world is to end in an "encore gone wrong" that leads into the
  next: NAT ALONE's (`Gag::Grate`, The Grand Flush's goal) plays its lap under a ceiling, and the
  last chord's rubber duck bounces Nat up through its grate; Han pops out of the throne below
  ("Nat?!"), a shutter SLAMs over the hole: Nat upstairs, Han downstairs (into Side B, the third
  world: Han alone). Side B's (B10's goal): Han's
  celebratory plunge yanks Nat up, and the throne blows him on up through the ceiling, SPLOOSH
  (`encore/side_b.rs`; into World 4: "find all ten grates" while it's shut). `tests/encore.rs`; video: `NATHAN_START=333 scripts/record-run --capture out.mp4
  scripts/tours/encore.timeline 10` (`NATHAN_START=<col>`: start on that column's floor);
  NAT ALONE's: `NATHAN_SOLO=10 NATHAN_START=507 ... scripts/tours/encore-solo.timeline`.
- `src/game/sideb.rs` SIDE B, the post-game: Nat's off screen, Han walks
  `levels/side-b/` alone and the player calls the band from each level's set list (`setlist:`
  header, shown in one fixed order: three calls on every level, all free, of five (`giant gap waltz nervous melt`; in the waltz Han swings a `gate: trapeze` gap on his own, letting go on ONE; nervous, he climbs a `gate: shaft` wall, also the cliff face over a drip pipe: `brain::cliff_ahead`; B4, B6 and B7 trade one call for them); nuggets are only the score; 1/2/3 call (a phone: a tap on a third of the strip along the bottom); the *record* steers Han (`SideB::pan`, `steer_sound`): hold Down and the band drags to a tape stop and Han waits, hold Left and it scratches back over the band's last seconds while Han moonwalks back, let go and the needle zips forward and he runs on (a phone: the left half above the strip is a turntable, `window.nathanScratch` read by `sideb::scratch_touch`: thumb down holds, drag left scratches at drag speed, lift plays). `NATHAN_STEER=balance` / `?steer=balance` steers by the stereo balance instead (Left/Right taps lean the band a step: hard over, middle, hard over; Han follows the sound, stopping in the middle; Down calls the last again). Both are `audio::live::desk` (`Input::SetBalance`/`SetSteer`); Jump or Up is the *hit* (a phone: the right half above the strip, the middle with the balance), free, landing on the next beat: the band plays it (`Input::Hit`: a stab of the sounding chord, kick and crash, the band ducked under it), Side B's beat blocks swap on hits instead of bars, and a trapdoor (`-`) under Han drops (`sideb::land_hits`, `HitLanded`: a shock ring and flashes); no signs: the obstacles say which call they want; every level forks (up on a shelf or under it, a trapdoor to hit, a bridge left there or not) and has checkpoints (`C`): a death puts Han back at the last one he passed (`sideb::Mouth`, the beat blocks as they were) as the story's checkpoints do, the tune playing on; B1-B7 teach in turn the calls and holding the record (B1, a pit straight off a step's top), the alley (B2), the hit (B3: doors, bridges, trapdoors), then B4 from high up, B5 bridges to drum across, B6 two towers, B7 a trapeze chasm; gap pits are 10 wide (Han clears 9 flat out), bridges too; B1-B3 and B5-B7 are built from `freeplay::blocks` (`examples/side_b_levels.rs`, also springboards: a hit takes the lid off and Han springs to the high road; the scratch back: a dead end, moonwalk him back onto a trapdoor and hit), B4 and B8-B10 are hand-made text; R restarts the level and the tune; Han no longer knocks himself out at a wall he can't get over, he keeps at it; `melt` holds the laughing band on its melting phrase and
  shrinks Han; a call holds 6 s, not the story's 20). Side B plays its own tunes (`Music::SideB`, `Music::side_b`: its levels in runs, one tune
  to each run; free play's Han rooms take them in turn; the band starts hot there and still follows play, `adaptive::side_b_mood`;
  `cargo run --release --example side_b_tunes` renders them as played). Han just runs and jumps at what's ahead
  (`han::brain::charge`: he also waits for and rides ferries, rides lifts to the top, stops at
  drips unless melted, never jumps off grease; fired up he leaps holes), so a wrong call and he
  comically dies, the level rewinds. `turns: walls` levels (B8-B10) are mazes: he turns round at
  walls, ducks, grease walls and drips (`sideb::turn_at_walls`). Their `secret@` is Nat behind a
  grate that Han finds (`sideb_secrets`), and their `shout:` goes by Han. Each
  level's routes are plans in `tests/side_b.rs` (`ROUTES`; `try_a_plan` tries one, `how_tight` shows each call's slack). Ways in: SIDE B on the title once NAT ALONE's last level is cleared (the third world; its own level select, the
  `Shelf`; progress saved as fewest rewinds per level), Up Up Down Down on the title, `?sideb=1` on the web, `NATHAN_SIDE_B=1 cargo run` (`NATHAN_SIDE_B_FILE=<path>` plays a level file as it; `NATHAN_SIDE_B_PLAN="<plan>"` plays a route by itself, for recordings: `sideb::parse_plan`, `col/k` when Han crosses a column, `+secs/k` after the last step). `tests/side_b.rs` (a plan's `col/20` is a hit, `col/30`/`31` lean left/right; `play_steps`, `try_a_file`).
- `src/game/solo.rs` NAT ALONE, the gadget world: 10 levels of Nat without Han (`solo: nat`,
  `levels/solo/`), the gadget tiles sideways and upside down too (wall/ceiling fans `e` `w` `!`,
  wall/ceiling cushions `b` `d` `m`, wall brushes `|`; a wall cushion catches Nat, holds him
  0.2 s (the waltz: till ONE, then 1.4x) and slings him, aimed by what's held as it fires: into
  it steep, away long and flat, neither plain; a jump fires it early, `level::cushion_shot`;
  `tests/sideways.rs`). A `GeneratedLevel` like Side B, its own
  `Shelf` and progress (`solo_*`). Ways in: NAT ALONE on the title once story level 10 is cleared (the second world),
  Down Down Up Up on the title, `?solo=1` on the web, `NATHAN_SOLO=1 cargo run`. Each level's
  run is `scripts/tours/<level>.timeline`, played in `tests/showcase.rs` (it documents the
  tracing knobs for writing one). A level can hide a secret (`secret@`: Han glimpsed behind a
  grate, saved per level in `solo_secrets`; finding one sets the band loose at full freedom
  until the next decision; all ten open World 4, `Progress::world_4_unlocked`) and name its closing stretch (`shout:`, a column or `row N` in a tower; shout
  choruses): `src/game/secret.rs`. How a NAT ALONE level is built (the design checklist every level
  follows, per-level notes, lessons): `docs/level-design.md`; `scripts/held-gaps <tour>` checks its flow rule.
- `src/ui/` title, level select, HUD, the band's counter strip (`strip.rs`: charge, then Down
  calls the band) and its teaching (`lesson.rs`: nothing freezes; the levels teach what you can see, one line under the strip
  teaches each band counter, the call and Han's head trick (back after deaths at a spot), a key bubble over Nat teaches the
  toot; the cards are a manual in the pause menu; `NATHAN_LESSONS=0` turns the lines off; off in capture unless `=1`), pause, results, victory, Han's speech bubble. `src/save.rs` progress.
- `src/capture/` deterministic video capture (native dev, the `capture` feature): frame-stepped
  time, screenshots, lockstep audio, the input timeline (Dev loop 4).
- `src/bin/editor/` the native music editor (`cargo run --bin editor`; the `editor` feature, in
  `dev`, never in the game binary or the web build): egui on Bevy, the full live engine with
  gameplay simulated by buttons/dials (the same `Input`s and director as the game), tracker /
  piano roll / text views of one `.song` text, hot-swapped into the engine on every parse,
  Save writes `music/<song>.song`; SOLOIST chips and OFF THE GRID switches (pocket, duck, drift: `Input::ForceSoloist`, `Input::SetHuman`); an Instruments tab edits `[instruments]` (macro graphs,
  previews, try-outs); a Thinking tab shows the band's decisions scrolling under the playhead (the soloist's chorus shape, each phrase's idea, aimed landing and skeleton of target notes, what it heard; the band's plan; the comp, bass and drums' ornaments: `CommittedBar::thought`, `soloist::Thought`); `--capture <dir>` records a video's frames and its sound in lockstep. `--help` lists the scripting options; screenshots:
  `NATHAN_AUDIO=headless VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.x86_64.json
  xvfb-run -a cargo run --bin editor -- --view piano --play --screenshot out.png`.

## Look
- Virtual resolution: 216px tall (13.5 tiles), width follows the window aspect. Camera2d with
  `ScalingMode::FixedVertical { viewport_height: 216.0 }`. Nearest-neighbour sampling.
- Z order: backdrop -100, tiles 0, moving platforms 1, things (nuggets, hazards, checkpoints, goal) 2,
  Han 4, player 5, particles 6, speech bubble 10.
- Text: Press Start 2P at multiples of 8px.

## Dev loop
1. `cargo build` with no warnings. Run cargo under `nice -n 15` (full parallelism, low priority:
   the user's desktop stays responsive).
2. `cargo nextest run` (unit tests + `tests/*.rs` headless gameplay/level tests, all binaries in
   parallel, ~30 s; `cargo test --doc` for doctests). Wall-time budget tests sit in a serial
   `timing` group (`.config/nextest.toml`): name new timing tests so its filter catches them.
   Plain `cargo test` still works (~50 s, binaries in sequence). Prefer adding a test over eyeballing.
3. To see the real game: `scripts/headless-run` (Xvfb + lavapipe, no window), then drive it with
   `scripts/brp` on port **15799** (`brp_extras/send_keys`, `brp_extras/screenshot`). Never use 15702
   (the user's own game).
4. To record a video of a scripted run (smooth, audio in sync, the same every take, however
   busy the machine): `scripts/record-run --capture out.mp4 scripts/tours/flourish.timeline [level]`
   (`CAPTURE_FPS=60`, `CAPTURE_DIR=dir` keeps the PNG frames + `audio.wav`). It runs the game
   in capture mode (`NATHAN_CAPTURE=<dir>`, the `capture` feature in `dev`; `src/capture/`)
   under Xvfb + lavapipe: game time steps exactly one frame per rendered frame, each frame's
   screenshot is saved before the next update, music + sfx render in lockstep into a WAV
   (`src/audio/capture.rs`: 48000/fps samples a frame, so its length is exactly frames/fps),
   and keys come from a timeline in game time (`wait 4`, `hold Right Space 300ms`, `tap R`,
   `t=4.1 press Space`, `repeat 5` ... `end`; format in `src/capture/timeline.rs`) sent as
   keyboard messages, the path real keys take. Quits at the timeline's end; ~2x faster than
   real time here. `tests/capture.rs` checks it headless. The old real-time recorder (x11grab
   + a PulseAudio null sink + BRP keys, choppy under load) is `scripts/record-run out.mp4
   tours/flourish.sh` without `--capture`.
5. To see the phone/touch UI: `scripts/phone-shots [out-dir] [url]` drives headless Chrome at a
   landscape phone size with touch emulation (live Pages build with `?touch=1` by default) and
   saves screenshots of title → level select → level 1 with the stick and jump zone in use.
   `?touch=1`/`?touch=0` force touch mode on or off in any browser; `NATHAN_TOUCH=1 cargo run`
   does it natively. `?debug=1` shows an on-screen debug overlay (phones have no console; add lines with
   `nathanDebug.line(label, fn)` in `index.html`): the audio lag the beat clock compensates.
6. F9 in the game writes a debug dump (every reflected resource, Nat/Han state, director, raw
   save, recent events): a download on web, a file next to the save on native.

## Formal checks
Two tiers check the reachable states of the music × physics × levels, so soft-locks (a mode
you can never summon, grip that never comes) are caught before a player finds them.
- **Tier 1** (`tests/formal.rs`, every `cargo test` / `cargo nextest run`, ≤ 2 s CPU, enforced by
  `tier1_director_properties_within_budget`): the real `director::Band` (driven as
  `audio::plugin` does, physics via `Groove` + the grip layer) explored breadth-first over
  toots, nuggets, deaths, slips, checkpoints, ground jumps, calls, restarts and waits on a 0.25 s
  grid (depth 5, ~48k distinct states, deduplicated by an abstraction of the band that a test
  proves sound). From every state: (a) deaths always reach grip (also with ghost nuggets
  re-grabbed every lap); (b) 5 toots / 4 quick nuggets / 3 even ground jumps put their mode on
  the call (the full counter ticked last) and a call plays it at once; (c) with no input the harmony changes at most once; (d) holds expire without
  keep-alive input; (e) restart returns to the initial state; (f) the laughing band never
  blocks grip; (g) only a slip starts the laughing band. Mutants (the old chute soft-lock, a
  leaky restart, lazy calls, a band laughing at every death) must be caught.
- **Tier 2** (`tests/deep.rs`, `#[ignore]`d: `scripts/check-deep`, or `cargo nextest run --test
  deep --run-ignored only --no-capture`): the director deeper and with two events per frame;
  every campaign band gate crossable from every tier-1 music state with the level's own runway
  / nugget line / chute laps (a bar line's latency included); Han's chain boosts near band
  gates; Han's nav (every mode) or his parachute reaching each of his gates. Each test caches
  its pass in `target/tmp/deep-check/` keyed by a hash of `levels/*.txt` and the sources it
  reads (`SOURCES` in `tests/deep.rs`); unchanged, it prints "cached" (`--force` reruns). CI
  runs it on pushes to main and daily (`.github/workflows/deep-check.yml`, non-blocking).
  Known, accepted findings are listed in `tests/deep.rs` (`KNOWN`, `KNOWN_BYPASSES`) and
  printed every run; remove an entry once fixed (a stale one is reported).
- **Agents: run tier 2 (`scripts/check-deep`) whenever you touch the director, physics, the
  groove, Han or the levels**, and don't leave new counterexamples behind.
- **Reading a counterexample**: `property (a) fails: …`, then `state:` (the shortest trace
  from a level start to the state the property fails from), `full:` (with the property's own
  witness appended) and `because:`. A trace reads `t=0 nugget ×4 | t=1 death | t=2.25 wait`:
  frames at play time t (s; `×n`: n frames at that time; `a+b`: two events in one frame;
  `restart`), a final `wait` for when it ends. Turn one into a regression test by pasting its
  `state:` into `regressions` in `tests/formal.rs` (`regression("…")` replays it and checks
  every property from each state on the way); `formal_model::replay` gives the `Sim` to
  assert on directly.
