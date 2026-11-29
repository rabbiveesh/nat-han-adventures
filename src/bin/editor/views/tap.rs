//! The Tap view: the notes typed, the time and the grid, what to tap against, the pad, the
//! take as a roll (taps underneath, snapped notes above) and its MML.
//!
//! Keys: Space held for each note while a take runs (the pad does the same with the mouse),
//! Esc stops, Enter starts a new take.

use bevy_egui::egui::{self, Align2, Color32, Event, Key, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use nat_han_adventures::audio::tap::{Grid, phrase_starts};

use crate::app::Editor;
use crate::tap::{Against, GRIDS};
use crate::theme::*;
use crate::views::tracker::{note_name, seg};

/// Triplet beats' tint.
const TRIPLET: Color32 = Color32::from_rgb(0xe0, 0x7a, 0x3c);
const TAP_FILL: Color32 = Color32::from_rgba_premultiplied(0x3c, 0x33, 0x1c, 0xa0);

pub fn keys(ed: &mut Editor, ctx: &egui::Context) {
    let events = ctx.input(|i| i.events.clone());
    for e in events {
        if let Event::Key { key, pressed, repeat, .. } = e {
            match (key, pressed, repeat) {
                (Key::Space, true, false) => ed.tap_press(),
                (Key::Space, false, _) => ed.tap_release(),
                (Key::Escape, true, _) => ed.tap_stop(),
                (Key::Enter, true, false) if ed.tap.running.is_none() => ed.tap_new(),
                _ => {}
            }
        }
    }
}

pub fn ui(ed: &mut Editor, ui: &mut egui::Ui) {
    ed.tap_sync();
    let pitches = ed.tap.pitches();
    let notes = pitches.as_ref().map(|p| ed.tap.notes(p)).unwrap_or_default();
    let full = ui.available_rect_before_wrap();
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink2(vec2(18.0, 14.0))));
    let ui = &mut ui;
    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        // The notes.
        caption(ui, "THE NOTES · each letter the nearest to the one before · c# or c+, e- · g' up an octave, g, down · > < the next one · o5 c exactly · a new line starts a phrase · | ignored");
        let edit = egui::TextEdit::multiline(&mut ed.tap.pitches).font(mono(14.0)).desired_rows(3).desired_width(f32::INFINITY).text_color(TEXT).background_color(RAISED);
        ui.add(edit);
        if let Err(e) = &pitches {
            ui.label(egui::RichText::new(e.to_string()).color(ERR_TEXT));
        }
        // Time and grid.
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("tempo").color(TEXT_DIM));
            ui.add(egui::DragValue::new(&mut ed.tap.settings.bpm).range(30.0..=320.0).speed(0.5).suffix(" bpm"));
            ui.label(egui::RichText::new(format!("{}/4", ed.bar_beats())).color(TEXT_DIM)).on_hover_text("the song's meter");
            ui.add_space(8.0);
            ui.label(egui::RichText::new("swing").color(TEXT_DIM));
            ui.spacing_mut().item_spacing.x = 0.0;
            for (v, l) in [(0.0, "straight"), (0.25, "light"), (1.0 / 3.0, "triplet")] {
                if seg(ui, (ed.tap.settings.swing - v).abs() < 0.02, l).clicked() {
                    ed.tap.settings.swing = v;
                }
            }
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add_space(8.0);
            ui.label(egui::RichText::new("snap").color(TEXT_DIM));
            ui.spacing_mut().item_spacing.x = 0.0;
            for g in GRIDS {
                if seg(ui, ed.tap.settings.grid == g, g.label()).on_hover_text(if g == Grid::Auto { "straight 16ths or 8th triplets, beat by beat, whichever fits the taps" } else { "" }).clicked() {
                    ed.tap.settings.grid = g;
                }
            }
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add_space(8.0);
            if chip(ui, ed.tap.settings.legato, true, "held to the next").on_hover_text("each note lasts till the next unless you let go a beat or more early").clicked() {
                ed.tap.settings.legato = !ed.tap.settings.legato;
            }
            ui.add_space(8.0);
            ui.label(egui::RichText::new("taps late by").color(TEXT_DIM));
            let mut ms = ed.tap.settings.latency * 1000.0;
            if ui.add(egui::DragValue::new(&mut ms).range(-100.0..=300.0).speed(1.0).suffix(" ms")).changed() {
                ed.tap.settings.latency = ms / 1000.0;
            }
        });
        // Against what, and where it goes.
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("tap against").color(TEXT_DIM));
            ui.spacing_mut().item_spacing.x = 0.0;
            if seg(ui, ed.tap.against == Against::Click, "the click").clicked() {
                ed.tap.against = Against::Click;
            }
            if seg(ui, ed.tap.against == Against::Recording, "a recording").clicked() {
                ed.tap.against = Against::Recording;
            }
            ui.spacing_mut().item_spacing.x = 8.0;
            if ed.tap.against == Against::Recording {
                ui.add(egui::TextEdit::singleline(&mut ed.tap.rec_path).hint_text("path to a .wav").desired_width(260.0).font(mono(12.0)));
                if ui.button("Load").clicked() {
                    let path = std::path::PathBuf::from(shellexpand(&ed.tap.rec_path));
                    match crate::tap::read_wav(&path) {
                        Ok(r) => {
                            let msg = format!("loaded {}: {:.1} s", r.name, r.frames.len() as f64 / r.rate as f64);
                            ed.tap.rec = Some(r);
                            ed.say(msg);
                        }
                        Err(e) => ed.complain(e),
                    }
                }
                if let Some(r) = &ed.tap.rec {
                    ui.label(egui::RichText::new(&r.name).color(GREEN));
                }
                ui.label(egui::RichText::new("beat 1 at").color(TEXT_DIM));
                ui.add(egui::DragValue::new(&mut ed.tap.beat1).speed(0.005).range(-30.0..=600.0).suffix(" s").max_decimals(3));
                if chip(ui, ed.tap.click_over, true, "click over it").clicked() {
                    ed.tap.click_over = !ed.tap.click_over;
                }
            }
            ui.add_space(12.0);
            ui.label(egui::RichText::new("write into").color(TEXT_DIM));
            ui.spacing_mut().item_spacing.x = 0.0;
            for ch in 0..3 {
                if seg(ui, ed.tap.ch == ch, &format!("{} · {}", CHANNEL_NAME[ch].to_lowercase(), ROLE[ch])).clicked() {
                    ed.tap.ch = ch;
                }
            }
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(egui::RichText::new("from bar").color(TEXT_DIM));
            let bars = ed.bars().max(1);
            let mut b = ed.tap.bar + 1;
            if ui.add(egui::DragValue::new(&mut b).range(1..=bars).speed(0.1)).on_hover_text("the song bar the take's bar 1 (the count-in bar) lands on").changed() {
                ed.tap.bar = b - 1;
            }
        });
        // The buttons and the pad.
        ui.horizontal(|ui| {
            let running = ed.tap.running.is_some();
            if ui.add_enabled(!running, egui::Button::new(egui::RichText::new("● New take").strong().color(BG)).fill(GOLD)).on_hover_text("Enter · a click (or the recording) from bar 1: let it count you in").clicked() {
                ed.tap_new();
            }
            if ui.add_enabled(running, egui::Button::new("■ Stop")).on_hover_text("Esc").clicked() {
                ed.tap_stop();
            }
            if ui.add_enabled(!notes.is_empty(), egui::Button::new("▶ Hear it")).clicked() {
                ed.tap_hear();
            }
            if chip(ui, ed.tap.hear_click, true, "with click").clicked() {
                ed.tap.hear_click = !ed.tap.hear_click;
            }
            let label = format!("Write into {} from bar {}", CHANNEL_NAME[ed.tap.ch].to_lowercase(), ed.tap.bar + 1);
            if ui.add_enabled(!notes.is_empty() && !running, egui::Button::new(egui::RichText::new(label).strong())).on_hover_text("replaces what the take covers; Ctrl+S saves").clicked() {
                ed.tap_write();
            }
            if ui.add_enabled(!notes.is_empty(), egui::Button::new("Copy MML")).clicked() {
                let m = ed.tap_mml();
                ui.ctx().copy_text(m);
                ed.say("MML copied");
            }
        });
        pad(ed, ui);
        // Which note is next, and the phrases to tap again from.
        if let Ok(p) = &pitches {
            let starts = phrase_starts(p);
            let n = ed.tap.take.taps.len();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
                for (i, q) in p.iter().enumerate() {
                    if let Some(k) = starts.iter().position(|s| *s == i) {
                        if k > 0 {
                            ui.end_row();
                        }
                        let label = if k == 0 { "↺ from the top".to_string() } else { format!("↺ phrase {}", k + 1) };
                        if ui.small_button(label).on_hover_text("tap again from here: the taps before it are kept").clicked() {
                            ed.tap_redo(i);
                        }
                    }
                    let (fill, fg) = if i == n { (GOLD, BG) } else if i < n { (HILITE, TEXT) } else { (RAISED, TEXT_FAINT) };
                    let t = egui::RichText::new(note_name(q.note)).font(mono(12.0)).color(fg);
                    ui.add(egui::Button::new(t).fill(fill).stroke(Stroke::new(1.0, LINE)).sense(Sense::hover()));
                }
            });
        }
        roll(ed, ui, &notes);
        let m = ed.tap_mml();
        if !m.is_empty() {
            caption(ui, "MML · bar 1 is the count-in bar");
            let mut m = m;
            ui.add(egui::TextEdit::multiline(&mut m).font(mono(12.0)).desired_width(f32::INFINITY).interactive(true).text_color(TEXT_DIM).background_color(RAISED));
        }
    });
    if ed.tap.running.is_some() || ed.player.playing {
        ui.ctx().request_repaint();
    }
}

/// `~/` at the front of a path.
fn shellexpand(p: &str) -> String {
    match (p.strip_prefix("~/"), std::env::var("HOME")) {
        (Some(rest), Ok(home)) => format!("{home}/{rest}"),
        _ => p.trim().to_string(),
    }
}

/// The tap pad: hold the mouse on it for each note (as Space).
fn pad(ed: &mut Editor, ui: &mut egui::Ui) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::click_and_drag());
    let held = ed.tap.take.down.is_some();
    let running = ed.tap.running.is_some();
    let fill = if held { GOLD } else if running { HILITE } else { RAISED };
    ui.painter().rect(rect, 8.0, fill, Stroke::new(1.0, if running { GOLD } else { LINE }), StrokeKind::Inside);
    let n = ed.tap.take.taps.len();
    let total = ed.tap.pitches().map_or(0, |p| p.len());
    let next = ed.tap.pitches().ok().and_then(|p| p.get(n).map(|q| note_name(q.note)));
    let text = match (running, &next) {
        (true, Some(nx)) => format!("TAP · hold Space · next {nx} · {n}/{total}"),
        (true, None) => format!("every note tapped · {n}/{total} · stopping two bars on"),
        (false, _) => format!("New take (Enter) to tap · {n} of {total} notes tapped"),
    };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, pixel(16.0), if held { BG } else { TEXT });
    if running {
        if resp.drag_started() || (resp.is_pointer_button_down_on() && !held) {
            ed.tap_press();
        }
        if held && !resp.is_pointer_button_down_on() && !ui.input(|i| i.key_down(Key::Space)) {
            ed.tap_release();
        }
    }
}

/// The take: bars and beats, the snapped notes by pitch, the raw taps underneath, the playhead.
fn roll(ed: &Editor, ui: &mut egui::Ui, notes: &[nat_han_adventures::audio::tap::Snapped]) {
    let s = &ed.tap.settings;
    let spb = 60.0 / s.bpm.max(1.0);
    let bb = ed.bar_beats();
    let taps = &ed.tap.take.taps;
    let now = ed.tap.time(ed.now);
    let last = notes.iter().map(|n| n.end()).chain(taps.iter().map(|t| (t.off - s.latency) / spb)).chain(now.map(|t| t / spb)).fold(0.0, f64::max);
    let beats = ((last / bb).ceil().max(3.0) + 1.0) * bb;
    let px = ((ui.available_width() as f64 - 8.0) / beats).clamp(10.0, 40.0) as f32;
    let h = 200.0;
    egui::ScrollArea::horizontal().id_salt("tap-roll").show(ui, |ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(beats as f32 * px + 8.0, h), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 6.0, PANEL);
        let x = |b: f64| rect.left() + 4.0 + b as f32 * px;
        let (top, bottom) = (rect.top() + 20.0, rect.bottom() - 30.0);
        let ps: Vec<u8> = notes.iter().map(|n| n.note).collect();
        let lo = ps.iter().copied().min().unwrap_or(60).min(60) as f32 - 2.0;
        let hi = ps.iter().copied().max().unwrap_or(72).max(67) as f32 + 2.0;
        let row = (bottom - top) / (hi - lo + 1.0);
        let y = |m: u8| top + (hi - m as f32) * row;
        for b in notes.iter().filter(|n| n.triplet).map(|n| n.start.floor()) {
            p.rect_filled(Rect::from_min_max(pos2(x(b), top), pos2(x(b + 1.0), bottom)), 0.0, TRIPLET.gamma_multiply(0.15));
        }
        for b in 0..=beats as usize {
            let bar = b % (bb.round() as usize).max(1) == 0;
            p.line_segment([pos2(x(b as f64), top - if bar { 8.0 } else { 0.0 }), pos2(x(b as f64), bottom)], Stroke::new(if bar { 1.0 } else { 0.5 }, if bar { BAR_LINE } else { LINE_SOFT }));
            if bar && (b as f64) < beats {
                let k = b / bb.round() as usize;
                let label = if ed.tap.bar == 0 { format!("{}", k + 1) } else { format!("{} (song {})", k + 1, k + ed.tap.bar + 1) };
                p.text(pos2(x(b as f64) + 3.0, rect.top() + 7.0), Align2::LEFT_CENTER, label, mono(10.0), TEXT_FAINT);
            }
        }
        for t in taps.iter() {
            let (a, z) = ((t.on - s.latency) / spb, (t.off - s.latency) / spb);
            p.rect_filled(Rect::from_min_max(pos2(x(a), bottom + 8.0), pos2(x(z).max(x(a) + 2.0), bottom + 22.0)), 2.0, TAP_FILL);
            p.line_segment([pos2(x(a), bottom + 6.0), pos2(x(a), bottom + 24.0)], Stroke::new(1.0, GOLD));
        }
        if let (Some(on), Some(t)) = (ed.tap.take.down, now) {
            let a = (on - s.latency) / spb;
            p.rect_filled(Rect::from_min_max(pos2(x(a), bottom + 8.0), pos2(x(t / spb), bottom + 22.0)), 2.0, GOLD);
        }
        for n in notes {
            let r = Rect::from_min_size(pos2(x(n.start) + 1.0, y(n.note)), vec2((n.dur as f32 * px - 2.0).max(3.0), row.max(5.0)));
            p.rect_filled(r, 2.0, if n.triplet { TRIPLET } else { CHANNEL[ed.tap.ch] });
            p.text(r.left_top() + vec2(1.0, -2.0), Align2::LEFT_BOTTOM, note_name(n.note), mono(10.0), TEXT);
        }
        if let Some(t) = now {
            let b = t / spb;
            p.line_segment([pos2(x(b), rect.top()), pos2(x(b), rect.bottom())], Stroke::new(2.0, RED));
        }
    });
}
