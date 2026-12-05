//! Per-world terrain: ground top / fill, one-way platforms, and deadly liquid.
//!
//! Seamlessness: every GroundTop is its world's cap rows stacked on the *same* rows of the fill
//! tile, so a top tile sits on a fill tile (and next to either) without a seam.

use super::palette::*;

pub const WORLDS: std::ops::RangeInclusive<u8> = 1..=6;

/// Clamp a world number into 1..=6 (anything else uses the nearest world's art). World 6 is the
/// dreidel level's mountains (`game::dreidel`).
pub fn world_index(w: u8) -> usize {
    (w.clamp(1, 6) - 1) as usize
}

struct World {
    pal: Palette,
    fill: &'static [&'static str],
    /// Rows drawn over the top of the fill to make the surface tile.
    cap: &'static [&'static str],
    oneway: &'static [&'static str],
    /// Brightness of the fill (below the cap), so surfaces pop and big ground masses stay calm.
    fill_shade: f32,
}

// ---------------------------------------------------------------- 1: bathroom

const BATH_PAL: Palette = &[
    ('k', hex(0x283a5a)), // dark blue edge
    ('h', hex(0xffffff)), // highlight
    ('w', hex(0xe4ecf8)), // white tile
    ('l', hex(0xb8c6dc)), // white tile shade
    ('c', hex(0x8cbce8)), // blue tile
    ('C', hex(0x5a8cc8)), // blue tile shade
    ('g', hex(0x6a7890)), // grout
];
const BATH_FILL: &[&str] = &[
    "hwwwwwwghcccccCg",
    "wwwwwwlgccccccCg",
    "wwwwwwlgccccccCg",
    "wwwwwwlgccccccCg",
    "wwwwwwlgccccccCg",
    "wwwwwwlgccccccCg",
    "lllllllgCCCCCCCg",
    "gggggggggggggggg",
    "hcccccCghwwwwwwg",
    "ccccccCgwwwwwwlg",
    "ccccccCgwwwwwwlg",
    "ccccccCgwwwwwwlg",
    "ccccccCgwwwwwwlg",
    "ccccccCgwwwwwwlg",
    "CCCCCCCglllllllg",
    "gggggggggggggggg",
];
const BATH_CAP: &[&str] = &[
    "kkkkkkkkkkkkkkkk",
    "hhhhhhhhhhhhhhhh",
    "wwwwwwwwwwwwwwww",
    "llllllllllllllll",
    "kkkkkkkkkkkkkkkk",
];
const BATH_ONEWAY: &[&str] = &[
    "kkkkkkkkkkkkkkkk",
    "hhhhhhhhhhhhhhhh",
    "wwwwwwwwwwwwwwww",
    "llllllllllllllll",
    "kkkkkkkkkkkkkkkk",
    "..kgk......kgk..",
    "...kk......kk...",
];

// ---------------------------------------------------------------- 2: pipes

const PIPE_PAL: Palette = &[
    ('k', hex(0x1c1616)),
    ('O', hex(0xf0a868)), // copper light
    ('o', hex(0xc87a3a)), // copper
    ('d', hex(0x7a4220)), // copper dark
    ('g', hex(0x9ac8b0)), // verdigris light
    ('v', hex(0x6a9a88)), // verdigris
    ('V', hex(0x3e6458)), // verdigris dark
    ('r', hex(0xf0e0b0)), // rivet
];
const PIPE_FILL: &[&str] = &[
    "OOOOOOOOOkOOkOOO",
    "oooooooookOokooo",
    "oooooooookrrkooo",
    "oooooooookookooo",
    "oooooooookookooo",
    "dddddddddkodkddd",
    "dddddddddkddkddd",
    "kkkkkkkkkkkkkkkk",
    "gkggkggggggggggg",
    "vkvvkvvvvvvvvvvv",
    "vkrrkvvvvvvvvvvv",
    "vkvvkvvvvvvvvvvv",
    "VkvVkVVVVVVVVVVV",
    "VkVVkVVVVVVVVVVV",
    "VkVVkVVVVVVVVVVV",
    "kkkkkkkkkkkkkkkk",
];
const PIPE_CAP: &[&str] = &[
    "kkkkkkkkkkkkkkkk",
    "OOOOOOOOOOOOOOOO",
    "oorooooooorooooo",
    "oooooooooooooooo",
    "oooooooookookooo",
];
const PIPE_ONEWAY: &[&str] = &[
    "kkkkkkkkkkkkkkkk",
    "OOOOOOOOOOOOOOOO",
    "oooooooooooooooo",
    "dddddddddddddddd",
    "kkkkkkkkkkkkkkkk",
    "...kok......kok.",
    "...kdk......kdk.",
];

// ---------------------------------------------------------------- 3: sewer

const SEWER_PAL: Palette = &[
    ('k', hex(0x1a1418)), // mortar
    ('h', hex(0x7a5e52)), // brick highlight
    ('b', hex(0x5e4640)), // brick
    ('B', hex(0x44322e)), // brick shade
    ('m', hex(0x3e6a26)), // moss
    ('M', hex(0x6e9e34)), // moss light
    ('w', hex(0x8a6038)), // plank
    ('W', hex(0x5a3a20)), // plank shade
];
const SEWER_FILL: &[&str] = &[
    "hhhhhhhkhhhhhhhk",
    "bbbbbbbkbbbbbbBk",
    "bbbbbbBkbbbbbbBk",
    "kkkkkkkkkkkkkkkk",
    "hhhkhhhhhhhkhhhh",
    "bbbkbbbbbbBkbbbb",
    "BbBkbbbbbbBkbbbB",
    "kkkkkkkkkkkkkkkk",
    "hhhhhhhkhhhhhhhk",
    "bbbbbbBkbbbbbbbk",
    "bbbbbBBkBbbbbbBk",
    "kkkkkkkkkkkkkkkk",
    "hhhkhhhhhhhkhhhh",
    "bbbkbbbbbbbkbbbb",
    "bBBkbbbbbbBkBbbb",
    "kkkkkkkkkkkkkkkk",
];
const SEWER_CAP: &[&str] = &[
    "MMMMMMMMMMMMMMMM",
    "MmMMMmMMMMmMMMmM",
    "mmmmmmmmmmmmmmmm",
    "kmmkmmmkkmmmkmmk",
    "hmhkhhhhhmhkhhmh",
];
const SEWER_ONEWAY: &[&str] = &[
    "MMMmMMMMMMMmMMMM",
    "mmmmmmmmmmmmmmmm",
    "wwwwwwwkwwwwwwwk",
    "WWWWWWWkWWWWWWWk",
    "kkkkkkkkkkkkkkkk",
    "..m..........m..",
];

// ---------------------------------------------------------------- 4: septic & festival

const SEPTIC_PAL: Palette = &[
    ('k', hex(0x2a2a28)),
    ('c', hex(0x8a8a84)), // concrete
    ('C', hex(0x66665e)), // concrete dark
    ('d', hex(0xaaaaa2)), // speckle
    ('g', hex(0x3aa04a)), // green plastic
    ('G', hex(0x1f6a2a)), // dark green
    ('L', hex(0x7ad86a)), // light green
];
const SEPTIC_FILL: &[&str] = &[
    "ccccdccccccccccC",
    "cccccccccCcccccC",
    "ccCcccccccccdccC",
    "cccccccdcccccccC",
    "cdcccccccccCcccC",
    "ccccCccccccccccC",
    "ccccccccdccccdcC",
    "ccdccccccCcccccC",
    "cccccCcccccccccC",
    "cccccccccccdcccC",
    "cCccdccccccccccC",
    "cccccccCcccccdcC",
    "cccdcccccccCcccC",
    "cccccccdcccccccC",
    "cdccCccccccccccC",
    "CCCCCCCCCCCCCCCC",
];
const SEPTIC_CAP: &[&str] = &[
    "GGGGGGGGGGGGGGGG",
    "LLLLLLLLLLLLLLLL",
    "gggGgggGgggGgggG",
    "gggGgggGgggGgggG",
    "GGGGGGGGGGGGGGGG",
    "kkkkkkkkkkkkkkkk",
];
const SEPTIC_ONEWAY: &[&str] = &[
    "GGGGGGGGGGGGGGGG",
    "LLLLLLLLLLLLLLLL",
    "gggGgggGgggGgggG",
    "GGGGGGGGGGGGGGGG",
    ".kGk........kGk.",
    ".kGk........kGk.",
];

// ---------------------------------------------------------------- 5: treatment plant / throne

const PLANT_PAL: Palette = &[
    ('k', hex(0x1a1e28)),
    ('h', hex(0xc0ccd8)), // steel highlight
    ('s', hex(0x8a98a8)), // steel
    ('S', hex(0x5a6878)), // steel dark
    ('y', hex(0xffd24a)), // gold
    ('Y', hex(0xb88a1a)), // gold dark
];
const PLANT_FILL: &[&str] = &[
    "hhhhhhhhhhhhhhhS",
    "hYssssssssssssYS",
    "hssssssssssssssS",
    "hsshSsssshSssssS",
    "hssssssssssssssS",
    "hssssshSssssshSS",
    "hssssssssssssssS",
    "hsshSsssshSssssS",
    "hssssssssssssssS",
    "hssssshSssssshSS",
    "hssssssssssssssS",
    "hsshSsssshSssssS",
    "hssssssssssssssS",
    "hssssshSssssshSS",
    "hYssssssssssssYS",
    "SSSSSSSSSSSSSSSS",
];
const PLANT_CAP: &[&str] = &[
    "yyyyyyyyyyyyyyyy",
    "YYYYYYYYYYYYYYYY",
    "kkkkkkkkkkkkkkkk",
    "hskkhskkhskkhskk",
    "hskkhskkhskkhskk",
    "SSSSSSSSSSSSSSSS",
    "kkkkkkkkkkkkkkkk",
];
const PLANT_ONEWAY: &[&str] = &[
    "yyyyyyyyyyyyyyyy",
    "YYYYYYYYYYYYYYYY",
    "hskkhskkhskkhskk",
    "hskkhskkhskkhskk",
    "SSSSSSSSSSSSSSSS",
    ".kSk........kSk.",
];

// ---------------------------------------------------------------- 6: the Maccabees' mountains

const MOUNT_PAL: Palette = &[
    ('k', hex(0x3a2e26)), // crack
    ('h', hex(0xe8d8b0)), // limestone highlight
    ('s', hex(0xc8b088)), // limestone
    ('S', hex(0x9a8262)), // limestone shade
    ('d', hex(0x76624a)), // deep shade
    ('g', hex(0x7a9a3a)), // scrub
    ('G', hex(0x4e6a26)), // scrub dark
    ('L', hex(0xb0c860)), // scrub light
    ('w', hex(0x8a5a30)), // ledge wood
    ('W', hex(0x5a3a1e)), // ledge wood dark
];
const MOUNT_FILL: &[&str] = &[
    "hssssSkhsssssssS",
    "ssssSSkssssssSSS",
    "sssSSdksssssSSdk",
    "ssSSddkksssSSdkk",
    "kkkkkkkkkkSSddkh",
    "hssssssSkkkkkkks",
    "sssssssSSksssssS",
    "ssssssSSdksssSSS",
    "sssssSSddkssSSdS",
    "kSSSSddkkkkkkkkk",
    "hkkkkkkkhsssssSS",
    "sssssssShsssssSd",
    "ssssssSSdssssSSd",
    "sssssSSddksssSdk",
    "SSSSSddkkkSSSddk",
    "kkkkkkkkkhkkkkkk",
];
const MOUNT_CAP: &[&str] = &[
    "..g....L.....g..",
    ".gLg..gLg...gLg.",
    "gGLgggGgLgggGLgg",
    "GGgGGGGGgGGGGgGG",
    "kGGkGGGkkGGkGGGk",
    "hskssssSkhsGsssS",
];
const MOUNT_ONEWAY: &[&str] = &[
    "SSssssSSSssssSSS",
    "hhhhhhhhhhhhhhhh",
    "sssssssssssssssS",
    "SSSSSSSSSSSSSSSS",
    "kkkkkkkkkkkkkkkk",
    "..kSk.......kSk.",
    "...k.........k..",
];

const WORLD_DATA: [World; 6] = [
    World { pal: BATH_PAL, fill: BATH_FILL, cap: BATH_CAP, oneway: BATH_ONEWAY, fill_shade: 0.8 },
    World { pal: PIPE_PAL, fill: PIPE_FILL, cap: PIPE_CAP, oneway: PIPE_ONEWAY, fill_shade: 0.6 },
    World { pal: SEWER_PAL, fill: SEWER_FILL, cap: SEWER_CAP, oneway: SEWER_ONEWAY, fill_shade: 0.85 },
    World { pal: SEPTIC_PAL, fill: SEPTIC_FILL, cap: SEPTIC_CAP, oneway: SEPTIC_ONEWAY, fill_shade: 0.72 },
    World { pal: PLANT_PAL, fill: PLANT_FILL, cap: PLANT_CAP, oneway: PLANT_ONEWAY, fill_shade: 0.7 },
    World { pal: MOUNT_PAL, fill: MOUNT_FILL, cap: MOUNT_CAP, oneway: MOUNT_ONEWAY, fill_shade: 0.82 },
];

pub fn ground_fill(w: u8) -> Vec<Pixels> {
    let d = &WORLD_DATA[world_index(w)];
    vec![grid(d.fill, d.pal).shade(d.fill_shade)]
}

pub fn ground_top(w: u8) -> Vec<Pixels> {
    let d = &WORLD_DATA[world_index(w)];
    let mut p = grid(d.fill, d.pal).shade(d.fill_shade);
    p.blit(&grid(d.cap, d.pal), 0, 0);
    vec![p]
}

/// Grease: an oily amber layer with a sheen, dripping down over the world's ground.
const GREASE_PAL: Palette = &[
    ('o', hex(0x3a2a10)), // oil, dark
    ('O', hex(0x8a6a20)), // amber
    ('y', hex(0xe0c060)), // sheen
    ('w', hex(0xfff4c8)), // glint
];
const GREASE_CAP: &[&str] = &[
    "oooooooooooooooo",
    "OyyOOOOwyOOOOyOO",
    "OOOOyOOOOOOOOOOO",
    "oOOOoOOOOoOOyOoO",
    "o.oo.ooo.o.oo..o",
    "o..o....o.....o.",
    "...o..........o.",
];

/// Grease on this world's ground (a GroundTop with the grease cap over the fill).
pub fn grease(w: u8) -> Vec<Pixels> {
    let d = &WORLD_DATA[world_index(w)];
    let mut p = grid(d.fill, d.pal).shade(d.fill_shade);
    p.blit(&grid(GREASE_CAP, GREASE_PAL), 0, 0);
    vec![p]
}

pub fn one_way(w: u8) -> Vec<Pixels> {
    let d = &WORLD_DATA[world_index(w)];
    let mut out = Pixels::new(16, 16);
    out.blit(&grid(d.oneway, d.pal), 0, 0);
    vec![out]
}

// ---------------------------------------------------------------- liquids

/// Liquid colours per world: foam, light, mid, dark.
const LIQUID_COLOURS: [[Rgba; 4]; 6] = [
    // 1: bluish toilet water
    [hex(0xe8f8ff), hex(0x7ac8f0), hex(0x3a8ad0), hex(0x2a64a8)],
    // 2: murky green-brown (pipes)
    [hex(0xc8c890), hex(0x8a8a48), hex(0x5e6030), hex(0x44461e)],
    // 3: darker sewer sludge
    [hex(0xb8b080), hex(0x7a7040), hex(0x524a28), hex(0x3a341a)],
    // 4: septic green-brown
    [hex(0xd0d090), hex(0x90983a), hex(0x626a22), hex(0x464c16)],
    // 5: toxic bright green
    [hex(0xf0ffb0), hex(0xa8ff40), hex(0x50d020), hex(0x2a9a18)],
    // 6: a mountain stream
    [hex(0xf0fcff), hex(0x9ad8f0), hex(0x4aa0d8), hex(0x2a70b0)],
];

/// Surface wave, 8 wide (tiles twice per tile), rows 0..=5 of LiquidTop.
const WAVE: &[&str] = &[
    "........",
    "...ww...",
    ".wwLLww.",
    "wLLmmLLw",
    "LmmmmmmL",
    "mmmmmmmm",
];
/// Liquid body, 16x16, tiles in every direction (bubbles `L`, dither `d`).
const BODY: &[&str] = &[
    "mmmmmmmmmmmmmmmm",
    "mmmmdmmmmmmmmmmm",
    "mmmmmmmmmmmLmmmm",
    "mmmmmmmmmmmmmmmm",
    "mmdmmmmmmdmmmmmm",
    "mmmmmmmmmmmmmmdm",
    "mmmmmLmmmmmmmmmm",
    "mmmmmmmmmmmmmmmm",
    "mmmmmmmmmmdmmmmm",
    "mdmmmmmmmmmmmmmm",
    "mmmmmmmmmmmmLmmm",
    "mmmmmmdmmmmmmmmm",
    "mmLmmmmmmmmmmdmm",
    "mmmmmmmmmmmmmmmm",
    "mmmmmmmmdmmmmmmm",
    "mmmmdmmmmmmmmmmm",
];

fn liquid_pal(w: u8) -> [(char, Rgba); 4] {
    let c = LIQUID_COLOURS[world_index(w)];
    [('w', c[0]), ('L', c[1]), ('m', c[2]), ('d', c[3])]
}

pub fn liquid_fill(w: u8) -> Vec<Pixels> {
    vec![grid(BODY, &liquid_pal(w))]
}

pub fn liquid_top(w: u8) -> Vec<Pixels> {
    let pal = liquid_pal(w);
    let body = grid(BODY, &pal);
    let wave = grid(WAVE, &pal);
    [0i32, 3, 5]
        .iter()
        .map(|&shift| {
            let mut p = Pixels::new(16, 16);
            for y in WAVE.len() as i32..16 {
                for x in 0..16 {
                    p.set(x, y, body.get(x, y));
                }
            }
            for x in 0..16 {
                for y in 0..WAVE.len() as i32 {
                    let c = wave.get((x + shift).rem_euclid(8), y);
                    if c[3] > 0 {
                        p.set(x, y, c);
                    }
                }
            }
            p
        })
        .collect()
}

#[cfg(test)]
/// A palette containing every liquid char (colours irrelevant), for grid validation.
const LIQUID_CHARS: Palette = &[('w', CLEAR), ('L', CLEAR), ('m', CLEAR), ('d', CLEAR)];

#[cfg(test)]
pub fn grids() -> Vec<(&'static str, Vec<&'static str>, Palette)> {
    let mut v: Vec<(&'static str, Vec<&'static str>, Palette)> = vec![
        ("WAVE", WAVE.to_vec(), LIQUID_CHARS),
        ("BODY", BODY.to_vec(), LIQUID_CHARS),
        ("GREASE_CAP", GREASE_CAP.to_vec(), GREASE_PAL),
    ];
    for d in &WORLD_DATA {
        v.push(("fill", d.fill.to_vec(), d.pal));
        v.push(("cap", d.cap.to_vec(), d.pal));
        v.push(("oneway", d.oneway.to_vec(), d.pal));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_and_fills_are_tile_sized() {
        for d in &WORLD_DATA {
            assert_eq!(d.fill.len(), 16);
            assert!(d.cap.len() < 16);
            assert!(d.oneway.len() <= 8);
        }
    }

    /// The bottom row of GroundTop continues into the top row of GroundFill exactly like fill-on-fill.
    #[test]
    fn top_matches_fill_below() {
        for w in WORLDS {
            let top = &ground_top(w)[0];
            let fill = &ground_fill(w)[0];
            for x in 0..16 {
                assert_eq!(top.get(x, 15), fill.get(x, 15), "world {w}");
            }
        }
    }
}
