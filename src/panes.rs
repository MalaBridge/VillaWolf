//! The panes beside the page: keypad, inspector, mixer, parts, history and score check.

use crate::app::*;
use crate::commands::{get, keys_of};
use crate::draw::Elem;
use crate::look::{self, bold, chip, mono, narrow, Chip, Icon, Theme};
use crate::model::Id;
use crate::model::*;
use eframe::egui::{self, *};

/// A ribbon-style button for a command, with its name and shortcut as the tip.
pub fn button(ui: &mut Ui, app: &App, t: &Theme, id: &str, size: Vec2, label: bool) -> Response {
    let c = get(id).unwrap_or_else(|| panic!("no command {id}"));
    let key = keys_of(&app.prefs, c).into_iter().next();
    let tip = match key {
        Some(k) => format!("{}   [{k}]", c.name),
        None => c.name.to_string(),
    };
    let icon = if id == "play.toggle" && app.speaker.playing() { Icon::Line("stop") } else { c.icon };
    chip(ui, t, Chip { icon, label: if label { c.label } else { "" }, name: c.name, tip, on: app.is_on(id), enabled: app.can(id), size })
}

/// What is in a pane, under its title.
pub fn body(ui: &mut Ui, app: &mut App, t: &Theme, p: Pane) {
    match p {
        Pane::Keypad => crate::keypad::show(ui, app, t),
        Pane::Inspector => inspector(ui, app, t),
        Pane::Mixer => mixer(ui, app, t),
        Pane::Parts => parts(ui, app, t),
        Pane::History => history(ui, app, t),
        Pane::Checks => checks(ui, app, t),
        Pane::Filter => filters(ui, app, t),
        Pane::Fretted => crate::fretpad::show(ui, app, t),
        Pane::Neck => crate::neck::show(ui, app, t),
        Pane::Practice => crate::practice::show(ui, app, t),
    }
}
/// The left or right side with its panes. Its inner edge can be dragged; the width is kept.
/// None when nothing is docked there.
pub fn side(ctx: &Context, app: &mut App, t: &Theme, left: bool) -> Option<Option<egui::Id>> {
    let list = if left { &app.prefs.left } else { &app.prefs.right };
    if list.is_empty() {
        return None;
    }
    let least = if list.iter().all(|p| matches!(p, Pane::Keypad | Pane::Fretted)) { 140.0 } else { 170.0 };
    // The score always keeps some room.
    let other = if left && !app.prefs.right.is_empty() { app.prefs.right_w } else { 0.0 };
    let most = (ctx.available_rect().width() - other - 240.0).clamp(least, 900.0);
    let (name, w) = if left { ("left", app.prefs.left_w) } else { ("right", app.prefs.right_w) };
    let p = if left { SidePanel::left(name) } else { SidePanel::right(name) };
    let fr = Frame::new().fill(t.ground).inner_margin(6);
    let r = p.default_width(w).width_range(least..=most).resizable(true).show_separator_line(false).frame(fr).show(ctx, |ui| dock(ui, app, t, left));
    // Show where to take hold of the edge.
    let edge = ctx.read_response(egui::Id::new(name).with("__resize"));
    let hot = edge.as_ref().is_some_and(|e| e.hovered() || e.dragged());
    let b = r.response.rect;
    let x = if left { b.right() - 2.5 } else { b.left() + 2.5 };
    let half = if hot { b.height() / 2.0 } else { 24.0 };
    let bar = Rect::from_center_size(pos2(x, b.center().y), vec2(3.0, half * 2.0));
    ctx.layer_painter(LayerId::background()).rect_filled(bar, 0.0, if hot { t.red } else { t.dim });
    if edge.is_some_and(|e| e.drag_stopped()) {
        *(if left { &mut app.prefs.left_w } else { &mut app.prefs.right_w }) = b.width();
        app.prefs.save();
    }
    Some(r.inner)
}

/// Draw a dock's panes one under another. Returns the id of the first control, for F6.
pub fn dock(ui: &mut Ui, app: &mut App, t: &Theme, left: bool) -> Option<egui::Id> {
    let list = if left { app.prefs.left.clone() } else { app.prefs.right.clone() };
    let mut first = None;
    // A wide side must not grow the keypad so high that the panes under it go out of sight.
    let share = if list.len() > 1 { 0.6 } else { 1.0 };
    let keys = ((ui.available_height() * share - 45.0) / 1.78).max(126.0);
    ScrollArea::vertical().id_salt(("dock", left)).auto_shrink([false, true]).show(ui, |ui| {
        for (i, p) in list.iter().enumerate() {
            let mut r = None;
            look::pane(t, false).show(ui, |ui| {
                ui.set_width(ui.available_width());
                r = Some(header(ui, app, t, *p, left, i, list.len()));
                ui.push_id(p.name(), |ui| {
                    if matches!(p, Pane::Keypad | Pane::Fretted) {
                        ui.set_max_width(ui.available_width().min(keys));
                    }
                    body(ui, app, t, *p)
                });
            });
            first = first.or(r);
        }
    });
    first
}
/// A panel's name over it, shorter where there is little room.
pub fn title(p: Pane, room: f32) -> String {
    if p == Pane::Fretted && room < 250.0 { "FRETTED".into() } else { p.name().to_uppercase() }
}
fn header(ui: &mut Ui, app: &mut App, t: &Theme, p: Pane, left: bool, i: usize, n: usize) -> egui::Id {
    ui.horizontal(|ui| {
        let pad = matches!(p, Pane::Keypad | Pane::Fretted);
        let (r, _) = ui.allocate_exact_size(vec2(if pad { 12.0 } else { 6.0 }, 16.0), Sense::hover());
        if !crate::float::pad_light(ui, app, t, p, r.center()) {
            ui.painter().rect_filled(r, 0.0, t.red);
        }
        ui.label(RichText::new(title(p, ui.available_width())).font(look::poster(13.0)).color(t.text));
        crate::float::pull_out(ui, app, t, p);
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            let m = ui.menu_button(RichText::new("···").font(bold(14.0)), |ui| {
                if let Some(float) = crate::float::command(p) {
                    if ui.button("Float over the score").clicked() {
                        app.run(float);
                        ui.close_menu();
                        return;
                    }
                }
                let Prefs { left: l, right: r, .. } = &mut app.prefs;
                let (here, there) = if left { (l, r) } else { (r, l) };
                let mut done = false;
                if i > 0 && ui.button("Move up").clicked() {
                    here.swap(i, i - 1);
                    done = true;
                }
                if i + 1 < n && ui.button("Move down").clicked() {
                    here.swap(i, i + 1);
                    done = true;
                }
                if ui.button(if left { "Move to the right side" } else { "Move to the left side" }).clicked() {
                    there.push(here.remove(i));
                    done = true;
                }
                if ui.button("Close this panel").clicked() {
                    here.remove(i);
                    done = true;
                }
                if done {
                    app.prefs.save();
                    ui.close_menu();
                }
            });
            let name = format!("{} panel options", p.name());
            m.response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &name));
            m.response.id
        })
        .inner
    })
    .inner
}

pub fn grid(ui: &mut Ui, app: &mut App, t: &Theme, cols: usize, h: f32, ids: &[&'static str]) {
    let gap = 3.0;
    let w = ((ui.available_width() - gap * (cols - 1) as f32) / cols as f32).floor();
    ui.spacing_mut().item_spacing = vec2(gap, gap);
    for row in ids.chunks(cols) {
        ui.horizontal(|ui| {
            for id in row {
                let at = ui.cursor().min;
                ui.painter().rect_filled(Rect::from_min_size(at, vec2(w, h)), 0.0, t.raised);
                if button(ui, app, t, id, vec2(w, h), false).clicked() {
                    app.run(get(id).unwrap().id);
                }
            }
        });
    }
}

/// Text beside a control, in one column.
pub fn row<R>(ui: &mut Ui, t: &Theme, name: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    // What doesn't fit beside the name goes on to a new line, so a pane can be made narrow.
    if ui.available_width() < 185.0 {
        ui.label(RichText::new(name).font(narrow(14.0)).color(t.dim));
        return ui.horizontal_wrapped(f).inner;
    }
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(78.0, ui.spacing().interact_size.y), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, name, narrow(14.0), t.dim);
        ui.horizontal_wrapped(f).inner
    })
    .inner
}
/// A number that announces what it is.
pub fn number(ui: &mut Ui, name: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, speed: f32, unit: &str) -> bool {
    let r = ui.add(DragValue::new(v).range(range).speed(speed).custom_formatter(|n, _| format!("{}", (n * 100.0).round() / 100.0 + 0.0)).suffix(unit));
    r.widget_info(|| WidgetInfo::labeled(WidgetType::DragValue, true, name));
    r.changed()
}

fn inspector(ui: &mut Ui, app: &mut App, t: &Theme) {
    details(ui, app, t);
    if app.score.is_some() {
        crate::fontui::inspector(ui, app, t);
    }
}
fn details(ui: &mut Ui, app: &mut App, t: &Theme) {
    if app.score.is_none() {
        ui.label(RichText::new("Open a score to see its details here.").color(t.dim));
        return;
    }
    ui.add(Label::new(RichText::new(app.describe()).font(bold(15.0)).color(t.text)).wrap());
    let one = match &app.sel {
        Sel::Items(v) => v.first().copied(),
        _ => None,
    };
    match one {
        Some(Elem::Note { .. } | Elem::Rest { .. }) => note_details(ui, app, t),
        Some(e @ (Elem::Mark { .. } | Elem::Span { .. } | Elem::Tempo { .. } | Elem::Rehearsal { .. })) => mark_details(ui, app, t, e),
        Some(e @ (Elem::Lyric { .. } | Elem::Meta(_) | Elem::Key { .. } | Elem::Time { .. } | Elem::Name { .. } | Elem::Tuning { .. })) => {
            if ui.button("Change…").clicked() {
                return app.retype(e);
            }
            shifts(ui, app, t, e);
        }
        Some(e @ (Elem::Extra { .. } | Elem::Grace { .. } | Elem::Jump { .. } | Elem::Number { .. } | Elem::Change { .. } | Elem::Clef { .. })) => shifts(ui, app, t, e),
        _ if matches!(app.sel, Sel::Range(_)) => passage(ui, app, t),
        _ if app.caret.is_some() => {
            let p = &app.pen;
            ui.label(RichText::new(format!("Next: {}, voice {}", p.dur.name(), p.voice + 1)).color(t.dim));
            ui.label(RichText::new("Letters write notes. Shift and a letter adds to the chord. Escape stops.").font(narrow(13.5)).color(t.dim));
        }
        _ => {
            let s = app.s();
            let l = s.players.len();
            ui.label(RichText::new(format!("{} bars, {} player{}, {} notes", s.bars.len(), l, if l == 1 { "" } else { "s" }, s.note_count())).color(t.dim));
            ui.label(RichText::new("Click a note, a word or a bar. Its settings appear here.").font(narrow(13.5)).color(t.dim));
        }
    }
}
fn note_details(ui: &mut Ui, app: &mut App, t: &Theme) {
    let Some(x) = app.first_target() else { return };
    let s = app.s();
    let Some(e) = s.find_event(x.0, x.1, x.2, x.3).map(|e| e.1.clone()) else { return };
    let n = match &app.sel {
        Sel::Items(v) => match v[0] {
            Elem::Note { n, .. } => n,
            _ => 0,
        },
        _ => 0,
    };
    let note = e.notes.get(n).cloned();
    if let Some(nt) = &note {
        let (d, c, _) = s.shift_at(x.0, x.1);
        if (d, c) != (0, 0) {
            ui.label(RichText::new(format!("Sounds as {}", nt.pitch.name())).color(t.dim));
        }
        let ins = s.instr_at(x.0, x.1);
        let m = nt.pitch.midi();
        if ins.program < 128 && (m < ins.lo as i32 || m > ins.hi as i32) {
            ui.label(RichText::new(format!("Outside the usual range of {}", ins.name)).color(t.ochre));
        }
        if s.staves[x.0].kind != StaffKind::Percussion {
            let cents = nt.pitch.transpose(d, c).cents as i32;
            row(ui, t, "Fine tuning", |ui| {
                // Kept aside while it is dragged or typed, so it is one step to undo.
                let id = ui.id().with("cents");
                let mut c: i32 = ui.data(|d| d.get_temp(id)).unwrap_or(cents);
                let r = ui.add(DragValue::new(&mut c).range(-99..=99).suffix(" cents")).on_hover_text("Hundredths of a half step above or below the accidental: 50 is a quarter tone, 33 a sixth, 25 an eighth");
                if r.dragged() || r.has_focus() {
                    ui.data_mut(|d| d.insert_temp(id, c));
                } else {
                    ui.data_mut(|d| d.remove::<i32>(id));
                    if c != cents {
                        app.set_cents(c);
                    }
                }
            });
        }
        row(ui, t, "Notehead", |ui| {
            let now = Head::ALL.iter().find(|h| h.0 == nt.head).unwrap().1;
            ComboBox::from_id_salt("head").selected_text(now).width(110.0_f32.min(ui.available_width())).show_ui(ui, |ui| {
                for (h, name) in Head::ALL {
                    if ui.selectable_label(h == nt.head, name).clicked() {
                        app.head(h);
                    }
                }
            });
        });
        row(ui, t, "Accidental", |ui| {
            let names = [(AccMode::Auto, "Automatic"), (AccMode::Show, "Always show"), (AccMode::Paren, "In brackets"), (AccMode::Hide, "Hidden")];
            let now = names.iter().find(|h| h.0 == nt.acc).unwrap().1;
            ComboBox::from_id_salt("acc").selected_text(now).width(110.0_f32.min(ui.available_width())).show_ui(ui, |ui| {
                for (h, name) in names {
                    if ui.selectable_label(h == nt.acc, name).clicked() {
                        app.heads("Accidental", |n| n.acc = h);
                    }
                }
            });
        });
    }
    if !e.is_rest() {
        row(ui, t, "Stem", |ui| {
            for (v, name) in [(0, "Auto"), (1, "Up"), (-1, "Down")] {
                if ui.selectable_label(e.stem == v, name).clicked() {
                    app.each("Stem direction", |e, _| e.stem = v);
                }
            }
        });
        row(ui, t, "Tremolo", |ui| {
            for v in 0..7u8 {
                if ui.selectable_label(e.trem == v, match v { 0 => "None".into(), 6 => "z".into(), v => v.to_string() }).clicked() {
                    app.each("Tremolo", |e, _| e.trem = if e.is_rest() { 0 } else { v });
                }
            }
        });
    }
    row(ui, t, "Colour", |ui| {
        let mut c = e.color.unwrap_or([0x14, 0x11, 0x0F]);
        let r = ui.color_edit_button_srgb(&mut c);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::ColorButton, true, "Note colour"));
        if r.changed() {
            paint_notes(app, Some(c));
        }
        if e.color.is_some() && ui.button("Reset").clicked() {
            paint_notes(app, None);
        }
    });
    let (mut dx, mut dy) = (e.dx, e.dy);
    let mut moved = row(ui, t, "Shift across", |ui| number(ui, "Shift across, in staff spaces", &mut dx, -20.0..=20.0, 0.05, " sp"));
    if e.is_rest() {
        moved |= row(ui, t, "Shift up", |ui| {
            let mut up = -dy;
            let r = number(ui, "Shift up, in staff spaces", &mut up, -20.0..=20.0, 0.05, " sp");
            dy = -up;
            r
        });
    }
    if moved {
        app.edit_smooth("Move by hand", |s| {
            if let Some(e) = s.event_mut(x.0, x.1, x.2, x.3) {
                (e.dx, e.dy) = (dx, dy);
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        let (mut cue, mut hid) = (e.cue, e.hidden);
        if ui.checkbox(&mut cue, "Cue size").changed() {
            app.each("Cue size", |e, _| e.cue = cue);
        }
        if ui.checkbox(&mut hid, "Hidden").changed() {
            app.each("Hide or show", |e, _| e.hidden = hid);
        }
    });
    if let (Some(nt), true) = (note, app.s().staves.iter().any(|q| q.kind == StaffKind::Tab && q.player == app.s().staves[x.0].player)) {
        let tuning = app.tuning_for(x.0);
        let f = crate::staffdraw::tab_frets(&e.notes, &tuning).into_iter().find(|f| f.0 == n);
        if let Some((_, st, fr)) = f {
            row(ui, t, "Fingerboard", |ui| {
                ui.label(format!("string {}, fret {fr}{}", st + 1, if nt.string.is_none() { " (chosen for you)" } else { "" }));
            });
        }
    }
}
fn paint_notes(app: &mut App, c: Option<[u8; 3]>) {
    let ts = app.targets();
    app.edit_smooth("Note colour", |s| {
        for x in ts {
            if let Some(e) = s.event_mut(x.0, x.1, x.2, x.3) {
                e.color = c;
            }
        }
    });
}
fn mark_details(ui: &mut Ui, app: &mut App, t: &Theme, e: Elem) {
    if let Some((x, k)) = symbol_at(app.s(), e) {
        symbol_details(ui, app, t, &x, k);
        return shifts(ui, app, t, e);
    }
    if !matches!(e, Elem::Span { .. }) && ui.button("Change the words…").clicked() {
        return app.retype(e);
    }
    if let Elem::Span { id } = e {
        if let Some(x) = app.s().spans.iter().find(|x| x.id == id && x.kind == SpanKind::Change) {
            let (a, b) = x.text.split_once('|').unwrap_or((&x.text, ""));
            let mut w = [a.to_string(), b.to_string()];
            let mut changed = false;
            for (name, v) in ["From", "To"].into_iter().zip(&mut w) {
                changed |= row(ui, t, name, |ui| ui.add(TextEdit::singleline(v).desired_width(ui.available_width().min(150.0)))).changed();
            }
            if changed {
                let text = w.map(|v| v.replace('|', "")).join("|");
                app.edit_smooth("Change of sound", |s| s.spans.iter_mut().filter(|x| x.id == id).for_each(|x| x.text = text.clone()));
            }
        }
        let side = app.s().spans.iter().find(|x| x.id == id).map_or(0, |x| x.side);
        row(ui, t, "Side", |ui| {
            for (v, name) in [(0, "Auto"), (1, "Above"), (-1, "Below")] {
                if ui.selectable_label(side == v, name).clicked() {
                    app.edit("Line side", |s| s.spans.iter_mut().filter(|x| x.id == id).for_each(|x| x.side = v));
                }
            }
        });
    }
    shifts(ui, app, t, e);
}
/// A symbol and how much larger than usual it is.
fn symbol_at(s: &Score, e: Elem) -> Option<(Sym, f32)> {
    let Elem::Mark { staff, bar, id } = e else { return None };
    let m = s.cell(staff, bar).marks.iter().find(|m| m.id == id)?;
    if let MarkKind::Symbol(x) = &m.kind { Some((x.clone(), m.look.size.unwrap_or(1.0))) } else { None }
}
fn symbol_details(ui: &mut Ui, app: &mut App, t: &Theme, x: &Sym, mut k: f32) {
    if app.chosen_chart().is_some() && ui.button("Change the fingering…").on_hover_text("A double click on it does the same").clicked() {
        app.run("sym.fingers");
    }
    if row(ui, t, "Size", |ui| number(ui, "Size of the symbol", &mut k, 0.2..=6.0, 0.01, " ×")) {
        app.change_symbols("Symbol size", |_, l| l.size = (k != 1.0).then_some(k));
    }
    row(ui, t, "Place", |ui| {
        let now = Stand::ALL.iter().find(|q| q.0 == x.stand).unwrap().1;
        ComboBox::from_id_salt("stand").selected_text(now).width(130.0_f32.min(ui.available_width())).show_ui(ui, |ui| {
            for (q, name) in Stand::ALL {
                if ui.selectable_label(q == x.stand, name).clicked() {
                    app.change_symbols("Place of the symbol", |x, _| x.stand = q);
                }
            }
        });
    });
    row(ui, t, "Sounds", |ui| {
        let now = crate::symbols::SOUNDS.iter().find(|q| q.0 == x.sounds).map_or(x.sounds.as_str(), |q| q.1);
        ComboBox::from_id_salt("sounds").selected_text(now).width(130.0_f32.min(ui.available_width())).show_ui(ui, |ui| {
            for (w, name) in crate::symbols::SOUNDS {
                if ui.selectable_label(w == x.sounds, name).clicked() {
                    app.change_symbols("Sound of the symbol", |x, _| x.sounds = w.into());
                }
            }
        });
    });
    ui.label(RichText::new("How the note under it is played, where the instrument in Lobo Sounds can do it.").font(narrow(13.0)).color(t.dim));
}
/// How far a thing was moved by hand, for all of them.
fn shifts(ui: &mut Ui, app: &mut App, t: &Theme, e: Elem) {
    let Some([dx, dy]) = app.s().shift_of(e) else { return };
    let (mut nx, mut up) = (dx, -dy);
    let (across, height) = crate::place::free(e);
    let a = across && row(ui, t, "Shift across", |ui| number(ui, "Shift across, in staff spaces", &mut nx, -200.0..=200.0, 0.05, " sp"));
    let b = height && row(ui, t, "Shift up", |ui| number(ui, "Shift up, in staff spaces", &mut up, -200.0..=200.0, 0.05, " sp"));
    if a || b {
        app.shift_items(nx - dx, -up - dy);
    }
    let bent = matches!(e, Elem::Span { id } if app.s().spans.iter().any(|x| x.id == id && x.bend != Bend::default()));
    if ((dx, dy) != (0.0, 0.0) || bent) && ui.button("Put back").clicked() {
        app.reset_position();
    }
    ui.label(RichText::new("Your shift stays with it when the music around it changes.").font(narrow(13.0)).color(t.dim));
}
fn passage(ui: &mut Ui, app: &mut App, t: &Theme) {
    let Some((a, b)) = app.bar_range() else { return };
    let mut st = app.s().bars[a].stretch;
    if row(ui, t, "Bar width", |ui| number(ui, "Bar width factor", &mut st, STRETCH.0..=STRETCH.1, 0.01, " ×")) {
        app.edit_smooth("Bar width", |s| (a..=b).for_each(|i| s.bar_mut(i).stretch = st));
    }
    let n = app.targets().len();
    ui.label(RichText::new(format!("{n} notes and rests")).color(t.dim));
    ui.horizontal_wrapped(|ui| {
        for id in ["edit.copy", "edit.repeat", "pitch.transpose", "play.loop", "players.ossia"] {
            if button(ui, app, t, id, vec2(26.0, 24.0), true).clicked() {
                app.run(get(id).unwrap().id);
            }
        }
    });
    // Repeat ends say how often.
    let reps = app.s().bars[b].repeat_end;
    if reps > 0 {
        let mut v = reps as f32;
        if row(ui, t, "Play", |ui| number(ui, "Times played", &mut v, 2.0..=20.0, 0.05, " times")) {
            app.edit_smooth("Times played", |s| s.bar_mut(b).repeat_end = v.round() as u8);
        }
    }
}

/// What plays: MIDI sounds, Lobo Sounds or Loba Cero, and the room.
fn sounds(ui: &mut Ui, app: &mut App, t: &Theme) {
    use crate::lobo::room::Room;
    let was = (app.prefs.lobo_room(), app.prefs.loba, app.prefs.loba_at.clone());
    const WITH: [(bool, bool, &str, &str); 3] = [
        (false, false, "MIDI sounds", "The small synthesizer: light on any computer"),
        (true, false, "Lobo Sounds", "Recorded instruments that follow the articulations, techniques and dynamics in the score"),
        (true, true, "Loba Cero", "The instruments of the VillaWolf Suite, if it is installed on this computer. No other program has to be open."),
    ];
    let now = (app.prefs.lobo, app.prefs.lobo && app.prefs.loba);
    row(ui, t, "Play with", |ui| {
        ComboBox::from_id_salt("engine").selected_text(WITH.iter().find(|w| (w.0, w.1) == now).map_or("", |w| w.2)).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
            for (lobo, loba, name, tip) in WITH {
                if ui.selectable_label((lobo, loba) == now, name).on_hover_text(tip).clicked() {
                    (app.prefs.lobo, app.prefs.loba) = (lobo, loba);
                }
            }
        });
    });
    if app.prefs.lobo {
        row(ui, t, "Room", |ui| {
            ComboBox::from_id_salt("room").selected_text(app.prefs.room.name()).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
                for r in Room::ALL {
                    ui.selectable_value(&mut app.prefs.room, r, r.name());
                }
            });
        });
        if app.prefs.loba {
            band(ui, app, t);
        } else if app.speaker.busy() {
            ui.label(RichText::new("Preparing Lobo Sounds…").color(t.dim));
        }
    }
    if (app.prefs.lobo_room(), app.prefs.loba, app.prefs.loba_at.clone()) != was {
        app.choose_sound();
        app.prefs.save();
    }
}

/// How Loba Cero is getting on, and where it is.
fn band(ui: &mut Ui, app: &mut App, t: &Theme) {
    let r = app.speaker.report();
    let dim = |s: String| RichText::new(s).color(t.dim);
    let none = app.cero.is_none();
    if let Some(e) = r.problem.clone().or_else(|| app.cero_problem.clone()) {
        ui.label(dim(format!("Loba Cero can't play here: {e}. Lobo Sounds plays instead.")));
    } else if none {
        ui.label(dim("Loba Cero wasn't found on this computer. Lobo Sounds plays instead.".into()));
    } else if r.ready.0 < r.ready.1 {
        ui.label(dim(format!("Opening Loba Cero's instruments: {} of {}…", r.ready.0 + 1, r.ready.1)));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
    } else if app.speaker.busy() {
        ui.label(dim("Preparing…".into()));
    }
    if !r.missing.is_empty() {
        let names: Vec<&str> = r.missing.iter().map(|m| m.0.as_str()).collect();
        let why: Vec<String> = r.missing.iter().map(|m| format!("{}: {}", m.0, m.1)).collect();
        ui.label(dim(format!("Couldn't be opened, so Lobo Sounds plays instead: {}", names.join(", ")))).on_hover_text(why.join("\n"));
    }
    if none && ui.button("Show where it is…").on_hover_text("Choose the file loba-cero.clap. Its instruments folder has to be next to it.").clicked() {
        if let Some(p) = rfd::FileDialog::new().add_filter("Loba Cero", &["clap"]).pick_file() {
            app.prefs.loba_at = p.to_string_lossy().into_owned();
        }
    }
}
/// Which instrument of Loba Cero plays a player's notes.
fn seat(ui: &mut Ui, app: &mut App, p: &Player, i: usize) {
    use crate::loba::NOT;
    let Some(lib) = app.cero.clone() else { return };
    let part = crate::loba::parts(app.s()).swap_remove(i);
    let suits = lib.suit(part.inst, &Default::default(), part.chair).first().map_or("Lobo Sounds".into(), |s| lib.name(*s));
    let auto = format!("Automatic: {suits}");
    let now = match p.loba.as_str() {
        "" => suits,
        NOT => "Lobo Sounds".into(),
        c => lib.seat(c).map_or(format!("{} (not here)", c.replace('|', ": ")), |s| lib.name(s)),
    };
    let mut to = None;
    ComboBox::from_id_salt("seat").truncate().selected_text(now).width(ui.available_width() - 8.0).height(360.0).show_ui(ui, |ui| {
        for (code, name) in [("", auto.as_str()), (NOT, "Lobo Sounds")] {
            if ui.selectable_label(p.loba == code, name).clicked() {
                to = Some(code.to_string());
            }
        }
        let mut kind = "";
        for (c, card) in lib.cards.iter().enumerate() {
            if card.kind != kind {
                kind = &card.kind;
                ui.separator();
                ui.label(RichText::new(kind).strong());
            }
            for w in 0..card.who.len() {
                let code = lib.code((c, w));
                if ui.selectable_label(p.loba == code, lib.name((c, w))).on_hover_text(&card.about).clicked() {
                    to = Some(code);
                }
            }
        }
    });
    if let Some(code) = to.filter(|c| *c != p.loba) {
        change(app, p.id, "Loba Cero instrument", |q| q.loba = code);
        app.refresh_sound();
    }
}

fn mixer(ui: &mut Ui, app: &mut App, t: &Theme) {
    let r = row(ui, t, "Everything", |ui| ui.add(Slider::new(&mut app.prefs.volume, 0.0..=1.0).show_value(false)));
    r.widget_info(|| WidgetInfo::slider(true, app.prefs.volume as f64, "Overall volume"));
    if r.changed() && app.score.is_some() {
        app.send_mix();
    }
    if r.drag_stopped() {
        app.prefs.save();
    }
    sounds(ui, app, t);
    if app.score.is_none() {
        return;
    }
    for (i, p) in app.s().players.clone().into_iter().enumerate() {
        ui.push_id(p.id, |ui| {
            ui.separator();
            ui.horizontal(|ui| {
                let w = ui.available_width() - 48.0 - 2.0 * ui.spacing().item_spacing.x;
                ui.allocate_ui_with_layout(vec2(w, 20.0), egui::Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(w);
                    ui.add(Label::new(RichText::new(crate::staffdraw::pretty(&p.instr.name)).font(bold(14.0))).truncate());
                });
                for (on, l, name) in [(p.mute, "M", "Mute"), (p.solo, "S", "Solo")] {
                    let r = chip(ui, t, Chip { icon: Icon::None, label: l, name: &format!("{name} {}", p.instr.name), tip: name.into(), on, enabled: true, size: vec2(24.0, 20.0) });
                    if r.clicked() {
                        change(app, p.id, name, |q| if l == "M" { q.mute = !on } else { q.solo = !on });
                    }
                }
            });
            // One choice of sound for each player: that of what plays.
            let cero = app.prefs.lobo && app.prefs.loba && app.cero.is_some();
            if cero {
                seat(ui, app, &p, i);
            }
            let now = SOUNDS.iter().find(|x| x.0 == p.instr.program).map_or("Other", |x| x.1);
            if !cero {
                ComboBox::from_id_salt("sound").truncate().selected_text(now).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
                    for (g, name) in SOUNDS.iter().filter(|x| (x.0 == 128) == (p.instr.program == 128)) {
                        if ui.selectable_label(*g == p.instr.program, *name).clicked() {
                            change(app, p.id, "Sound", |q| q.instr.program = *g);
                            let i = Instrument { program: *g, ..p.instr.clone() };
                            app.tap(*g, Some(&i), ((p.instr.lo as u16 + p.instr.hi as u16) / 2) as u8, 0.7, 0.6);
                        }
                    }
                });
            }
            let (mut v, mut pan) = (p.volume, p.pan);
            let a = row(ui, t, "Volume", |ui| ui.add(Slider::new(&mut v, 0.0..=1.5).show_value(false)));
            a.widget_info(|| WidgetInfo::slider(true, v as f64, format!("Volume of {}", p.instr.name)));
            let b = row(ui, t, "Left–right", |ui| ui.add(Slider::new(&mut pan, -1.0..=1.0).show_value(false)));
            b.widget_info(|| WidgetInfo::slider(true, pan as f64, format!("Stereo place of {}", p.instr.name)));
            if a.changed() || b.changed() {
                let id = p.id;
                app.edit_smooth("Mixer", |s| {
                    if let Some(q) = s.players.iter_mut().find(|q| q.id == id) {
                        (q.volume, q.pan) = (v, if pan.abs() < 0.05 { 0.0 } else { pan });
                    }
                });
                app.send_mix();
            }
        });
    }
}
fn change(app: &mut App, id: Id, label: &str, f: impl FnOnce(&mut Player)) {
    app.edit(label, |s| s.players.iter_mut().filter(|q| q.id == id).take(1).for_each(f_once(f)));
    app.send_mix();
}
fn f_once<T>(f: impl FnOnce(&mut T)) -> impl FnMut(&mut T) {
    let mut f = Some(f);
    move |x| {
        if let Some(f) = f.take() {
            f(x)
        }
    }
}

fn parts(ui: &mut Ui, app: &mut App, t: &Theme) {
    if app.score.is_none() {
        return;
    }
    let w = ui.available_width();
    if ui.add_sized([w, 24.0], SelectableLabel::new(app.showing == Showing::Full, "Full score")).clicked() {
        app.show(Showing::Full);
    }
    let list = app.s().parts.clone();
    for p in &list {
        ui.push_id(p.id, |ui| {
            ui.horizontal(|ui| {
                let on = app.showing == Showing::Part(p.id);
                if ui.add_sized([w - 30.0, 24.0], SelectableLabel::new(on, &p.name)).clicked() {
                    app.show(Showing::Part(p.id));
                }
                ui.menu_button("···", |ui| {
                    let mut name = p.name.clone();
                    let r = ui.add(TextEdit::singleline(&mut name).desired_width(140.0));
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Part name"));
                    if r.changed() {
                        let id = p.id;
                        app.edit_smooth("Rename part", |s| s.parts.iter_mut().filter(|x| x.id == id).for_each(|x| x.name = name.clone()));
                    }
                    ui.label("Players in this part");
                    for q in app.s().players.clone() {
                        let mut on = p.players.contains(&q.id);
                        if ui.checkbox(&mut on, &q.instr.name).changed() && (on || p.players.len() > 1) {
                            let id = p.id;
                            app.edit("Players in part", |s| {
                                for x in s.parts.iter_mut().filter(|x| x.id == id) {
                                    x.players.retain(|i| *i != q.id);
                                    if on {
                                        x.players.push(q.id);
                                    }
                                }
                            });
                        }
                    }
                    if list.len() > 1 && ui.button("Copy its layout to other parts…").clicked() {
                        app.dialog = Some(Dialog::CopyPart(Some(p.id)));
                        ui.close_menu();
                    }
                    if ui.button("Remove this part").clicked() {
                        let id = p.id;
                        app.show(Showing::Full);
                        app.edit("Remove part", |s| s.parts.retain(|x| x.id != id));
                        ui.close_menu();
                    }
                });
            });
        });
    }
    if list.is_empty() {
        ui.label(RichText::new("A part shows one player's music on its own pages. Change a note anywhere and both follow.").font(narrow(13.5)).color(t.dim));
    }
    if ui.button("Make a part for every player").clicked() {
        app.run("parts.make");
    }
}

fn history(ui: &mut Ui, app: &mut App, t: &Theme) {
    if app.score.is_none() {
        return;
    }
    let mut go: i64 = 0;
    ScrollArea::vertical().id_salt("history").max_height(260.0).stick_to_bottom(true).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let n = app.undo.len();
        if ui.selectable_label(n == 0, "Opened").clicked() {
            go = -(n as i64);
        }
        for (i, (l, _)) in app.undo.iter().enumerate() {
            if ui.push_id(i, |ui| ui.selectable_label(i + 1 == n, l)).inner.clicked() {
                go = i as i64 + 1 - n as i64;
            }
        }
        for (i, (l, _)) in app.redo.iter().rev().enumerate() {
            if ui.push_id(("redo", i), |ui| ui.selectable_label(false, RichText::new(l).color(t.dim).italics())).inner.clicked() {
                go = i as i64 + 1;
            }
        }
    });
    for _ in 0..go.unsigned_abs() {
        if go < 0 {
            app.undo()
        } else {
            app.redo()
        }
    }
    if go.unsigned_abs() > 1 {
        app.toasts.clear();
        app.say(&format!("Moved {} steps through the history", go.abs()));
    }
}

/// Every filter under its heading, with how many things it would leave.
fn filters(ui: &mut Ui, app: &mut App, t: &Theme) {
    if app.score.is_none() {
        return;
    }
    app.count_filters();
    let on = app.filter_active();
    let small = |s: String| RichText::new(s).font(narrow(13.5)).color(t.dim);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for id in ["edit.copy", "edit.cut", "edit.paste", "edit.delete", "filter.off"] {
            if button(ui, app, t, id, vec2(26.0, 26.0), id == "filter.off").clicked() {
                app.run(id);
            }
        }
    });
    let text = if *app.filter_base() == Sel::None {
        "Select a passage, then choose what to keep.".to_string()
    } else if on {
        format!("{}. Ctrl+click adds another kind.", app.describe())
    } else {
        format!("{}. Choose what to keep.", app.describe())
    };
    ui.label(small(text));
    let find = ui.add(TextEdit::singleline(&mut app.filter_find).id(egui::Id::new("filter find")).font(narrow(15.0)).desired_width(ui.available_width() - 8.0).hint_text("Search the filters"));
    find.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Search the filters"));
    let q = app.filter_find.to_lowercase();
    let mut run = None;
    let tall = (ui.ctx().screen_rect().height() * 0.45).max(160.0);
    ScrollArea::vertical().id_salt("filters").max_height(tall).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let mut any = false;
        for (head, ids) in crate::filter::GROUPS {
            let hit = |s: &str| q.split_whitespace().all(|w| s.to_lowercase().contains(w));
            let show: Vec<_> = ids.iter().filter_map(|i| get(i)).filter(|c| hit(&format!("{head} {} {}", c.label, c.words))).collect();
            if show.is_empty() {
                continue;
            }
            any = true;
            ui.add_space(4.0);
            ui.label(RichText::new(*head).font(bold(13.5)).color(t.text));
            for c in show {
                let n = app.filter_counts.by.get(c.id).copied().unwrap_or(0);
                let lit = app.filter_on(c.id);
                let can = n > 0 || lit;
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), if can { Sense::click() } else { Sense::hover() });
                resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, can, lit, format!("{}, {n}", c.name)));
                if ui.is_rect_visible(r) {
                    let fg = if lit { t.on_red } else if can { t.text } else { t.dim.gamma_multiply(0.6) };
                    if lit || (can && (resp.hovered() || resp.has_focus())) {
                        ui.painter().rect_filled(r, 0.0, if lit { t.red } else { t.hover });
                    }
                    let p = ui.painter().with_clip_rect(r.with_max_x(r.right() - 32.0).intersect(ui.clip_rect()));
                    p.text(pos2(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, c.label, narrow(15.0), fg);
                    if n > 0 {
                        ui.painter().text(pos2(r.right() - 8.0, r.center().y), Align2::RIGHT_CENTER, n, mono(11.5), if lit { t.on_red } else { t.dim });
                    }
                }
                let key = keys_of(&app.prefs, c).into_iter().next().map_or(String::new(), |k| format!("   [{k}]"));
                let resp = resp.on_hover_text(format!("{}{key}", c.name));
                if resp.clicked() {
                    run = Some((c.id, ui.input(|i| i.modifiers.command || i.modifiers.shift)));
                }
            }
        }
        if !any {
            ui.label(small("No filter by that name.".into()));
        }
    });
    if let Some((id, add)) = run {
        app.apply_filter(id, add);
    }
}

fn checks(ui: &mut Ui, app: &mut App, t: &Theme) {
    if app.score.is_none() {
        return;
    }
    app.run_checks();
    if app.checks.is_empty() {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
            look::paint_icon(ui, Icon::Line("check"), r, t.text);
            ui.label("Nothing to query.");
        });
        return;
    }
    ui.label(RichText::new(format!("{} to look at. These are suggestions; nothing is changed for you.", app.checks.len())).font(narrow(13.0)).color(t.dim));
    let mut to = None;
    ScrollArea::vertical().id_salt("checks").max_height(280.0).show(ui, |ui| {
        for (i, (l, e, bad)) in app.checks.iter().enumerate().take(200) {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if *bad { "!" } else { "?" }).font(mono(14.0)).color(if *bad { t.red } else { t.ochre }));
                    if ui.add(Button::new(RichText::new(l).font(narrow(13.5))).wrap().frame(false)).clicked() {
                        to = Some(*e);
                    }
                });
            });
        }
    });
    if let Some(e) = to {
        app.caret = None;
        app.select(Sel::Items(vec![e]));
        app.reveal = true;
    }
}
