//! The panel of the audio and video island: what sound comes out of, who may listen and look, and the screens.
use super::bar::{percent, volume_glyph};
use super::quick::choice;
use super::widgets::{tiles, title, PAD, TILES};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_platform::audio::closest;
use smooth_platform::camera::Camera;
use smooth_platform::display::Layout;

const W: f32 = 400.0;

pub fn name(p: Av) -> &'static str {
    match p {
        Av::Output => tr("Sound output"),
        Av::Input => tr("Microphone"),
        Av::Camera => tr("Camera"),
        Av::Screens => tr("Screens"),
    }
}
/// The parts there is something to say about: first those on the bar, in their order.
pub fn parts(st: &State) -> Vec<Av> {
    let there = |p: &Av| match p {
        Av::Output => true,
        Av::Input => !st.sound.inputs.is_empty() || st.sound.input_off,
        Av::Camera => st.camera != Camera::None,
        Av::Screens => !st.display.outputs.is_empty(),
    };
    let shown = &st.cfg.bar.av;
    shown.iter().copied().chain(Av::ALL.into_iter().filter(|p| !shown.contains(p))).filter(there).collect()
}
pub fn glyph(st: &State, p: Av) -> char {
    match p {
        Av::Output if st.sound.devices.iter().any(|d| d.id == st.sound.device && d.headphones) && !st.sound.muted => g::HEADPHONES,
        Av::Output => volume_glyph(st),
        Av::Input => g::MIC,
        Av::Camera => g::CAMERA,
        Av::Screens => g::SCREEN,
    }
}
/// It gives nothing away.
pub fn shut(st: &State, p: Av) -> bool {
    match p {
        Av::Input => st.sound.input_muted || st.sound.input_off,
        Av::Camera => st.camera == Camera::Off,
        _ => false,
    }
}
fn users(st: &State, p: Av) -> &[String] {
    match p {
        Av::Input => &st.in_use.microphone,
        Av::Camera => &st.in_use.camera,
        _ => &[],
    }
}
pub fn used(st: &State, p: Av) -> bool {
    !users(st, p).is_empty()
}
/// What it is: the device by its name, who uses it, or how large the picture is.
pub fn device(st: &State, p: Av) -> String {
    let s = &st.sound;
    let of = |all: &[smooth_platform::audio::Device], id: &str| all.iter().find(|d| d.id == id).map(|d| d.name.clone());
    let known = match p {
        _ if used(st, p) => users(st, p).first().map(|id| st.app_name(id)),
        Av::Output => of(&s.devices, &s.device),
        Av::Input => of(&s.inputs, &s.input),
        Av::Camera => None,
        Av::Screens => st.display.outputs.first().map(|o| format!("{} × {}", o.w, o.h)),
    };
    known.filter(|n| !n.is_empty()).unwrap_or_else(|| name(p).into())
}
/// How it is, in a word.
pub fn state(st: &State, p: Av) -> String {
    match p {
        Av::Output if st.sound.muted => tr("Muted").into(),
        Av::Output => percent(st.sound.volume),
        Av::Camera if st.camera == Camera::Off => tr("Off").into(),
        Av::Input if st.sound.input_off => tr("Off").into(),
        Av::Input if st.sound.input_muted => tr("Muted").into(),
        Av::Input | Av::Camera if used(st, p) => tr("In use").into(),
        Av::Input | Av::Camera => tr("On").into(),
        Av::Screens => st.display.outputs.iter().map(|o| format!("{} Hz", o.rate)).next().unwrap_or_default(),
    }
}
/// What a click on the bar does, and how to say so. The microphone and the camera are one click away; the rest needs a choice.
pub fn press(st: &State, p: Av) -> (&'static str, Act) {
    match p {
        Av::Input if st.sound.input_off => (tr("Turn on the microphone"), Act::BlockInputs(false)),
        Av::Input if st.sound.input_muted => (tr("Unmute the microphone"), Act::MuteInputs(false)),
        Av::Input => (tr("Turn off the microphone"), Act::BlockInputs(true)),
        Av::Camera => {
            let off = st.camera == Camera::Off;
            (if off { tr("Turn on the camera") } else { tr("Turn off the camera") }, Act::Camera(off))
        }
        p => (name(p), Act::Toggle(What::Av(p))),
    }
}

type Segments = Vec<(String, bool, Act)>;
enum Row {
    Head(String, String),
    Note(String, bool),
    /// With a button that silences it.
    Volume(f32, char, &'static str, Slide, bool, Act),
    Choice(String, bool, Act),
    Switch(&'static str, String, bool, Act),
    Segments(Segments),
    Buttons(Vec<(&'static str, Kind, Act)>),
}
impl Row {
    fn height(&self, sh: &Shared, w: f32) -> f32 {
        match self {
            Row::Head(..) => 32.0,
            Row::Note(s, _) => sh.measure(s, 12.5, 400, Some(w - 8.0)).1 + 12.0,
            Row::Volume(..) => 48.0,
            Row::Choice(..) => 42.0,
            Row::Switch(..) => 62.0,
            Row::Segments(_) => 44.0,
            Row::Buttons(_) => 44.0,
        }
    }
}

fn rows(st: &State, p: Av) -> Vec<Row> {
    let s = &st.sound;
    let head = |t: &str| Row::Head(t.into(), String::new());
    let mut v = vec![];
    match p {
        Av::Output => {
            v.push(Row::Volume(if s.muted { 0.0 } else { s.volume }, volume_glyph(st), tr("Volume"), Slide::Volume, s.muted, Act::Mute));
            v.push(head(tr("Play through")));
            v.extend(s.devices.iter().map(|d| Row::Choice(d.name.clone(), d.id == s.device, Act::Output(d.id.clone()))));
            if let Some(now) = s.format {
                v.push(Row::Head(tr("Sample rate, kHz").into(), format!("{} kbit/s", now.bitrate())));
                let mut rates: Vec<u32> = s.formats.iter().map(|f| f.rate).collect();
                rates.dedup();
                let khz = |r: u32| format!("{}", r as f32 / 1000.0);
                v.push(Row::Segments(rates.iter().filter_map(|r| Some((khz(*r), *r == now.rate, Act::Format(closest(&s.formats, *r, now.bits)?)))).collect()));
                v.push(head(tr("Bit depth")));
                v.push(Row::Segments(s.formats.iter().filter(|f| f.rate == now.rate).map(|f| (format!("{} bit", f.bits), *f == now, Act::Format(*f))).collect()));
                v.push(match s.formats.len() {
                    _ if s.refused => Row::Note(tr("The device did not accept this format.").into(), true),
                    1 => Row::Note(tr("Windows knows of no other format for this device.").into(), false),
                    _ => Row::Note(tr("Sound may stop for a moment when the format changes.").into(), false),
                });
            }
            v.push(Row::Buttons(vec![(tr("Sound settings"), Kind::Normal, Act::Url("ms-settings:sound".into()))]));
        }
        Av::Input => {
            v.push(Row::Switch(tr("Turn off for all programs"), tr("No program can listen, also after a restart.").into(), s.input_off, Act::BlockInputs(!s.input_off)));
            if s.input_off {
                v.push(Row::Note(tr("One that you plug in now is turned off too.").into(), false));
            } else {
                who(st, p, &mut v);
                v.push(head(tr("Volume")));
                v.push(Row::Volume(s.input_volume, g::MIC, tr("Microphone volume"), Slide::Input, s.input_muted, Act::MuteInputs(!s.input_muted)));
                v.push(Row::Note(tr("Some microphones take no notice when they are muted. Turning them off always works.").into(), false));
                v.push(head(tr("Listen with")));
            }
            v.extend(s.inputs.iter().map(|d| Row::Choice(d.name.clone(), d.id == s.input, Act::Input(d.id.clone()))));
            v.push(Row::Buttons(vec![(tr("Microphone privacy"), Kind::Normal, Act::Url("ms-settings:privacy-microphone".into()))]));
        }
        Av::Camera => {
            let off = st.camera == Camera::Off;
            v.push(Row::Switch(tr("Turn off for all programs"), tr("Stays off after a restart. Windows asks for permission once.").into(), off, Act::Camera(off)));
            who(st, p, &mut v);
            v.push(Row::Note(tr("A helper in the background that holds on to the camera is ended. Programs with a window are left alone.").into(), false));
            v.push(Row::Note(tr("Which camera is used is chosen in each program; Windows has no common choice.").into(), false));
            v.push(Row::Buttons(vec![
                (tr("Camera settings"), Kind::Normal, Act::Url("ms-settings:camera".into())),
                (tr("Camera privacy"), Kind::Normal, Act::Url("ms-settings:privacy-webcam".into())),
            ]));
        }
        Av::Screens => {
            let d = &st.display;
            if d.trial.is_some() {
                v.push(Row::Note(tr("Is the picture fine? If you do not answer, the old rate returns in 15 seconds.").into(), true));
                v.push(Row::Buttons(vec![(tr("Keep"), Kind::Primary, Act::KeepRate(true)), (tr("Go back"), Kind::Normal, Act::KeepRate(false))]));
            }
            if d.refused {
                v.push(Row::Note(tr("Windows did not allow it").into(), true));
            }
            if d.connected > 1 {
                v.push(head(tr("Show on")));
                for l in Layout::ALL {
                    let name = match l {
                        Layout::First => tr("First screen only"),
                        Layout::Same => tr("The same on all"),
                        Layout::Extend => tr("All, side by side"),
                        Layout::Second => tr("Second screen only"),
                    };
                    v.push(Row::Choice(name.into(), d.layout == Some(l), Act::Layout(l)));
                }
            }
            for o in &d.outputs {
                v.push(Row::Head(format!("{} · Hz", if o.name.is_empty() { tr("Screen") } else { &o.name }), format!("{} × {}", o.w, o.h)));
                // The slower ones are the rarer wish, but the one in use has to be there.
                let few = o.rates.iter().enumerate().filter(|(i, r)| *i < 7 || **r == o.rate).map(|x| *x.1);
                v.push(Row::Segments(few.map(|r| (r.to_string(), r == o.rate, Act::Rate(o.id.clone(), r))).collect()));
            }
            v.push(Row::Buttons(vec![(tr("Display settings"), Kind::Normal, Act::Url("ms-settings:display".into()))]));
        }
    }
    v
}
fn who(st: &State, p: Av, v: &mut Vec<Row>) {
    let users: Vec<String> = users(st, p).iter().map(|u| st.app_name(u)).collect();
    if !users.is_empty() {
        v.push(Row::Note(format!("{} {}", tr("In use by:"), users.join(", ")), true));
    }
}

fn length(st: &State, sh: &Shared, p: Av) -> f32 {
    rows(st, p).iter().map(|r| r.height(sh, W - PAD * 2.0)).sum()
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    // The same for all parts, so that the tiles stay under the pointer.
    let most = parts(st).into_iter().map(|p| length(st, sh, p)).fold(0.0, f32::max);
    (W, (PAD * 2.0 + 30.0 + TILES + 12.0 + most).min(560.0).min(ctx.h - 90.0))
}
pub fn draw(ui: &mut Ui, p: Av) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let device = match p {
        Av::Output => st.sound.devices.iter().find(|d| d.id == st.sound.device),
        Av::Input => st.sound.inputs.iter().find(|d| d.id == st.sound.input),
        _ => None,
    };
    title(ui, &mut a, name(p), device.map_or("", |d| &d.name));
    let all = parts(st).into_iter().map(|x| {
        let col = if shut(st, x) { c.bad } else { c.accent };
        (glyph(st, x), name(x), state(st, x), col, x == p, What::Av(x))
    });
    tiles(ui, a.cut_top(TILES), all.collect());
    a.cut_top(12.0);
    let h = length(st, ui.p.shared(), p);
    ui.out.body = Some((a, h));
}
pub fn body(ui: &mut Ui, p: Av) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for row in rows(st, p) {
        let r = a.cut_top(row.height(ui.p.shared(), a.w));
        match row {
            Row::Head(l, right) => {
                let r = rect(r.x + 4.0, r.y + 6.0, r.w - 8.0, r.h - 6.0);
                ui.right(&right, r, 12.0, 400, c.faint);
                ui.text(&l, rect(r.x, r.y, r.w - 110.0, r.h), 12.5, 600, c.dim);
            }
            Row::Note(s, loud) => {
                ui.para(&s, rect(r.x + 4.0, r.y + 4.0, r.w - 8.0, r.h - 8.0), 12.5, if loud { c.warn } else { c.faint });
            }
            Row::Volume(v, glyph, label, slide, muted, mute) => {
                let mut r = r.inset(0.0, 5.0);
                let b = r.cut_right(38.0);
                r.cut_right(8.0);
                ui.slider(r, v, Some(glyph), label, slide);
                ui.p.fill(b, 14.0, if muted { c.bad.alpha(0.3) } else { c.card });
                ui.p.icon(g::MUTE, b, 15.0, if muted { c.text } else { c.dim });
                ui.spot(b, if muted { tr("Unmute") } else { tr("Mute") }, 14.0, mute).role = Role::Toggle(muted);
            }
            Row::Choice(l, on, act) => choice(ui, r.inset(0.0, 2.0), &l, on, act),
            Row::Switch(l, sub, on, act) => {
                let r = r.inset(0.0, 3.0);
                ui.p.fill(r, 14.0, if on { c.bad.alpha(0.18) } else { c.card });
                ui.text(l, rect(r.x + 14.0, r.y + 9.0, r.w - 80.0, 20.0), 13.0, 600, c.text);
                ui.text(&sub, rect(r.x + 14.0, r.y + 29.0, r.w - 80.0, 18.0), 11.5, 400, c.dim);
                ui.toggle(r, 14.0, 14.0, on, l, act);
            }
            Row::Segments(v) => ui.segments(rect(r.x, r.y + 3.0, r.w, 36.0), &v),
            Row::Buttons(v) => {
                for (r, (l, kind, act)) in rect(r.x, r.y + 8.0, r.w, 34.0).columns(v.len(), 8.0).into_iter().zip(v) {
                    ui.button(r, None, l, kind, act);
                }
            }
        }
    }
}
