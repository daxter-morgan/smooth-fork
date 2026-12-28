//! The panel of the journal: the day, the sky above it, the page, and what was said.
use super::widgets::PAD;
use crate::journal::midnight;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::{Deck, Psyche};
use smooth_core::date::{countdown, Date};
use smooth_core::i18n::{plural, tr};
use smooth_core::{journal, psyche, rect, Rect};
use std::time::Instant;

const W: f32 = 500.0;
const SIZE: f32 = 14.0;
/// Inside a page, on every side.
const IN: (f32, f32) = (14.0, 11.0);
const PAGE: f32 = 190.0;
const WORD: f32 = 74.0;
const SKY: f32 = 58.0;
const HEAD: f32 = 26.0;
const CARD: f32 = 164.0;
const GAP: f32 = 6.0;
const FOOT: f32 = 50.0;
const VOICE: f32 = 40.0;

pub fn moon_name(phase: usize) -> &'static str {
    match phase {
        0 => tr("New moon"),
        1 => tr("Waxing crescent"),
        2 => tr("First quarter"),
        3 => tr("Waxing gibbous"),
        4 => tr("Full moon"),
        5 => tr("Waning gibbous"),
        6 => tr("Last quarter"),
        _ => tr("Waning crescent"),
    }
}
pub fn moon_picture(phase: usize) -> &'static str {
    ["🌑", "🌒", "🌓", "🌔", "🌕", "🌖", "🌗", "🌘"][phase % 8]
}
pub fn sign_picture(sign: usize) -> &'static str {
    ["♈", "♉", "♊", "♋", "♌", "♍", "♎", "♏", "♐", "♑", "♒", "♓"][sign % 12]
}
pub fn sign_name(sign: usize) -> &'static str {
    match sign {
        0 => tr("Sun in Aries"),
        1 => tr("Sun in Taurus"),
        2 => tr("Sun in Gemini"),
        3 => tr("Sun in Cancer"),
        4 => tr("Sun in Leo"),
        5 => tr("Sun in Virgo"),
        6 => tr("Sun in Libra"),
        7 => tr("Sun in Scorpio"),
        8 => tr("Sun in Sagittarius"),
        9 => tr("Sun in Capricorn"),
        10 => tr("Sun in Aquarius"),
        _ => tr("Sun in Pisces"),
    }
}
fn days(n: i64) -> String {
    plural(n as u64, "day", "days", ["dzień", "dni", "dni"])
}
/// `March equinox in 84 days`
fn turn(day: Date) -> String {
    let s = psyche::sky(day, &midnight);
    let name = match s.season {
        0 => tr("March equinox"),
        1 => tr("June solstice"),
        2 => tr("September equinox"),
        _ => tr("December solstice"),
    };
    if s.turn == 0 {
        format!("{name} {}", tr("today"))
    } else {
        format!("{name} {} {}", tr("in"), days(s.turn))
    }
}
/// `62% lit, full in 5 days`
fn lit(m: psyche::Moon) -> String {
    let share = format!("{:.0}% {}", m.lit * 100.0, tr("lit"));
    match m.next {
        (0, _) => share,
        (n, full) => format!("{share} · {} {} {}", if full { tr("full") } else { tr("new") }, tr("in"), days(n)),
    }
}
/// All of it in words, for those who cannot see the island.
pub fn sky(st: &State) -> String {
    let day = st.today();
    let mut v = vec![];
    for p in st.cfg.parts() {
        match p {
            Psyche::Word => v.push(psyche::word(day).word.to_string()),
            Psyche::Sun => v.push(sign_name(psyche::sky(day, &midnight).sign).into()),
            Psyche::Moon => v.push(moon_name(psyche::moon(day, &midnight).phase).into()),
            Psyche::Tarot => {}
        }
    }
    v.join(", ")
}

/// The lines above the entry. The sun and the moon share one if they are neighbours.
fn lines(st: &State) -> Vec<Vec<Psyche>> {
    let mut v: Vec<Vec<Psyche>> = vec![];
    for p in st.cfg.parts().filter(|p| *p != Psyche::Tarot || st.journal.card.is_some()) {
        let sky = |p: &Psyche| matches!(p, Psyche::Sun | Psyche::Moon);
        match v.last_mut() {
            Some(l) if sky(&p) && l.iter().all(sky) => l.push(p),
            _ => v.push(vec![p]),
        }
    }
    v
}
fn above(st: &State) -> f32 {
    let all: f32 = lines(st)
        .iter()
        .map(|l| match l[0] {
            Psyche::Word => WORD + GAP,
            Psyche::Tarot => CARD + GAP,
            Psyche::Sun | Psyche::Moon => SKY + GAP,
        })
        .sum();
    if all > 0.0 {
        HEAD + all + 4.0
    } else {
        0.0
    }
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    // The same however much is written: a panel that jumps with every line is in the way of thinking.
    (W, (PAD * 2.0 + 38.0 + above(st) + 300.0 + FOOT).min(ctx.h - 90.0))
}
fn high(sh: &Shared, text: &str, w: f32, least: f32) -> f32 {
    (sh.measure(text, SIZE, 400, Some(w - IN.0 * 2.0)).1.ceil() + IN.1 * 2.0 + 2.0).max(least)
}
/// Whether there is a page to write on below a voice note, or only a line that says why not.
fn note(st: &State, i: usize) -> Option<String> {
    let v = &st.journal.entry.voices[i];
    if st.journal.busy.contains(&v.file) {
        return Some(tr("Writing it down…").into());
    }
    st.journal.silent.iter().find(|s| s.0 == v.file && v.text.is_empty()).map(|s| s.1.clone())
}
fn length(st: &State, sh: &Shared) -> f32 {
    let w = W - PAD * 2.0;
    let voices = st.journal.entry.voices.iter().enumerate().map(|(i, v)| GAP + VOICE + if note(st, i).is_some() { 24.0 } else { 0.0 } + high(sh, &v.text, w, 42.0) + 4.0);
    high(sh, st.draft(Field::Journal), w, PAGE) + voices.sum::<f32>() + 4.0
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let j = &st.journal;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut h = a.cut_top(30.0);
    a.cut_top(8.0);
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::FOLDER, tr("Open the folder"), Act::Journal(Diary::Folder)).tip = Some(tr("Open the folder").into());
    if j.day < st.today() {
        ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("The day after"), Act::Journal(Diary::Day(j.day.add(1))));
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("The day before"), Act::Journal(Diary::Day(j.day.add(-1))));
    let title = if j.entry.title.is_empty() { journal::title(j.day) } else { j.entry.title.clone() };
    ui.text(&title, h, 16.0, 600, c.text);
    if above(st) > 0.0 {
        psyche_section(ui, a.cut_top(above(st)));
    }
    let mut foot = a.cut_bottom(FOOT);
    foot.cut_top(10.0);
    footer(ui, foot);
    let h = length(st, ui.p.shared());
    ui.out.body = Some((a, h));
}
fn psyche_section(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let day = st.journal.day;
    ui.text(tr("Psyche"), a.cut_top(HEAD).inset(4.0, 0.0), 12.5, 600, c.dim);
    for line in lines(st) {
        match line[0] {
            Psyche::Word => word(ui, &mut a, day),
            Psyche::Tarot => {
                let r = a.cut_top(CARD);
                a.cut_top(GAP);
                if let Some(card) = &st.journal.card {
                    tarot(ui, r, card);
                }
            }
            Psyche::Sun | Psyche::Moon => heavens(ui, &mut a, day, &line),
        }
    }
}
fn word(ui: &mut Ui, a: &mut Rect, day: Date) {
    let c = ui.c;
    let w = psyche::word(day);
    let r = a.cut_top(WORD);
    a.cut_top(GAP);
    ui.p.fill(r, 14.0, c.card);
    let r = r.inset(14.0, 9.0);
    let wide = ui.p.measure(w.word, 15.0, 600).ceil() + 1.0;
    ui.text(w.word, rect(r.x, r.y, wide, 20.0), 15.0, 600, c.text);
    ui.text(w.kind, rect(r.x + wide + 8.0, r.y + 1.0, 90.0, 20.0), 12.0, 400, c.faint);
    ui.right(tr("Word of the day"), rect(r.right() - 160.0, r.y, 160.0, 20.0), 11.5, 400, c.faint);
    ui.para(w.meaning, rect(r.x, r.y + 22.0, r.w, 36.0), 12.5, c.dim);
}
/// The sun, the moon, or both side by side.
fn heavens(ui: &mut Ui, a: &mut Rect, day: Date, which: &[Psyche]) {
    let c = ui.c;
    let mut cards = vec![];
    for p in which {
        if *p == Psyche::Sun {
            let sign = psyche::sky(day, &midnight).sign;
            cards.push((sign_picture(sign), sign_name(sign), turn(day)));
        } else {
            let m = psyche::moon(day, &midnight);
            cards.push((moon_picture(m.phase), moon_name(m.phase), lit(m)));
        }
    }
    let mut row = a.cut_top(SKY);
    a.cut_top(GAP);
    let w = (row.w - GAP * (cards.len() - 1) as f32) / cards.len() as f32;
    for (picture, name, sub) in cards {
        let r = row.cut_left(w);
        row.cut_left(GAP);
        ui.p.fill(r, 14.0, c.card);
        let mut r = r.inset(12.0, 0.0);
        ui.center(picture, r.cut_left(30.0), 22.0, 400, c.text);
        r.cut_left(9.0);
        ui.text(name, rect(r.x, r.cy() - 18.0, r.w, 19.0), 13.0, 600, c.text);
        ui.text(&sub, rect(r.x, r.cy() + 1.0, r.w, 17.0), 11.0, 400, c.dim);
    }
}
fn tarot(ui: &mut Ui, r: Rect, card: &Card) {
    let (st, c) = (ui.st, ui.c);
    ui.p.fill(r, 14.0, c.card);
    let mut r = r.inset(10.0, 8.0);
    let picture = st.icon(&card.key);
    // Cards come in all shapes. One that lies on its side still leaves room for its name.
    let w = picture.as_ref().map_or(r.h * 0.577, |b| r.h * b.w as f32 / b.h.max(1) as f32).min(r.w * 0.5);
    let at = r.cut_left(w);
    match picture {
        Some(b) => {
            let h = (w * b.h as f32 / b.w.max(1) as f32).min(at.h);
            ui.p.image(&b, at.center(w, h), 6.0, 1.0);
        }
        None => ui.p.fill(at, 6.0, c.track),
    }
    r.cut_left(14.0);
    r.cut_top(8.0);
    let label = if st.cfg.general.cards == Deck::Saints { tr("Saint of the day") } else { tr("Card of the day") };
    ui.text(label, r.cut_top(18.0), 11.5, 400, c.faint);
    ui.text(&card.name, r.cut_top(24.0), 15.0, 600, c.text);
    ui.para(psyche::card_meaning(&card.name).unwrap_or(""), r, 12.5, c.dim);
}
fn footer(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let j = &st.journal;
    if let Some((since, level)) = j.recording {
        let l = format!("{} {}", tr("Stop"), countdown(since.elapsed().as_secs() as i64));
        let b = a.cut_left(130.0);
        ui.p.fill(b, 14.0, c.bad);
        ui.p.icon(g::STOP, rect(b.x + 14.0, b.y, 16.0, b.h), 13.0, c.on_accent);
        ui.text(&l, rect(b.x + 38.0, b.y, b.w - 44.0, b.h), 13.0, 600, c.on_accent);
        ui.spot(b, tr("Stop recording"), 14.0, Act::Journal(Diary::Record));
        a.cut_left(14.0);
        let bar = rect(a.x, a.cy() - 3.0, a.w, 6.0);
        ui.p.fill(bar, 3.0, c.track);
        // Loudness is heard in steps, not in numbers.
        ui.p.fill(rect(bar.x, bar.y, (bar.w * level.sqrt().min(1.0)).max(6.0), 6.0), 3.0, c.accent);
        return;
    }
    if !j.shut {
        let w = ui.p.measure(tr("Voice note"), 13.0, 600) + 56.0;
        ui.button(a.cut_left(w), Some(g::MIC), tr("Voice note"), Kind::Normal, Act::Journal(Diary::Record));
        a.cut_left(8.0);
    }
    if st.cfg.journal.transcribe && !j.shut {
        match j.ear {
            Ear::Missing | Ear::Failed => {
                let l = tr("Better transcription, 200 MB");
                let w = ui.p.measure(l, 13.0, 600) + 28.0;
                ui.button(a.cut_left(w), None, l, Kind::Quiet, Act::Journal(Diary::Whisper(true))).tip = Some(tr("Whisper hears far better than Windows, and runs on this PC").into());
            }
            Ear::Fetching(v) => ui.text(&format!("{} {:.0}%", tr("Downloading…"), v * 100.0), a.cut_left(150.0), 12.0, 400, c.dim),
            Ear::Ready => {}
        }
    }
    match &j.error {
        _ if j.ear == Ear::Failed => ui.right(tr("The download failed"), a, 12.0, 400, c.warn),
        Some(e) => ui.right(e, a, 12.0, 400, c.warn),
        None if j.unsaved => ui.right(tr("Saving…"), a, 12.0, 400, c.faint),
        None if j.seen.is_some() => ui.right(tr("Saved"), a, 12.0, 400, c.faint),
        None => ui.right(tr("Saves by itself"), a, 12.0, 400, c.faint),
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let j = &st.journal;
    if j.shut {
        return;
    }
    let mut a = ui.p.area();
    let h = high(ui.p.shared(), st.draft(Field::Journal), a.w, PAGE);
    ui.page(a.cut_top(h), Field::Journal, tr("How was the day?"), IN, SIZE);
    for (i, v) in j.entry.voices.iter().enumerate() {
        a.cut_top(GAP);
        let mut r = a.cut_top(VOICE).inset(2.0, 3.0);
        let on = j.playing.as_ref().is_some_and(|p| p.0 == v.file && p.1 > Instant::now());
        let b = r.cut_left(32.0).center(32.0, 32.0);
        ui.p.fill(b, 11.0, if on { c.accent } else { c.track });
        ui.p.icon(if on { g::STOP } else { g::PLAY }, b, 13.0, if on { c.on_accent } else { c.text });
        ui.spot(b, if on { tr("Stop") } else { tr("Play") }, 11.0, Act::Journal(Diary::Play(i)));
        r.cut_left(10.0);
        let busy = j.busy.contains(&v.file);
        if !busy {
            ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::DELETE, tr("Delete the recording"), Act::Journal(Diary::Delete(i))).tip = Some(tr("Delete the recording").into());
            if v.text.is_empty() {
                let l = tr("Write it down");
                let w = ui.p.measure(l, 12.5, 600) + 26.0;
                ui.button(r.cut_right(w).center(w, 28.0), None, l, Kind::Normal, Act::Journal(Diary::Write(i)));
            }
        }
        let at = journal::recorded(&v.file).map_or(String::new(), |x| st.clock(x.1));
        ui.text(&format!("{} · {at}", tr("Voice note")), r, 13.0, 600, c.text);
        if let Some(n) = note(st, i) {
            ui.text(&n, a.cut_top(24.0).inset(4.0, 0.0), 12.0, 400, if busy { c.dim } else { c.warn });
        }
        let h = high(ui.p.shared(), st.draft(Field::Voice(i)), a.w, 42.0);
        ui.page(a.cut_top(h), Field::Voice(i), tr("What was said"), IN, SIZE);
        a.cut_top(4.0);
    }
}
