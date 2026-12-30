//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{limit, metric_name, utc, views};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::*;
use smooth_core::date::minutes;
use smooth_core::i18n::{plural, tr};
use smooth_core::notice::{Chime, Notice, Rule};
use smooth_core::release::{Version, UPDATES};
use smooth_core::usage::seats;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 880.0;
pub const H: f32 = 620.0;
const NAV: f32 = 216.0;
const ROW_PAD: f32 = 16.0;
const ROW_RADIUS: f32 = 14.0;

fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Islands => (g::LAYERS, tr("Islands")),
        Page::Home => (g::HOME, tr("Home panel")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Ai => (g::BOLT, tr("AI limits")),
        Page::Feeds => (g::GLOBE, tr("Weather and accounts")),
        Page::Services => (g::LINK, tr("Services")),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::About => (g::INFO, tr("About")),
    }
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(46.0);
    top.cut_left(8.0);
    mark(ui, top.cut_left(22.0).center(20.0, 20.0));
    top.cut_left(10.0);
    ui.text(smooth_core::APP, top, 15.0, 600, c.text);
    nav.cut_top(6.0);
    for x in Page::ALL {
        let r = nav.cut_top(40.0).inset(0.0, 1.5);
        let on = x == p;
        let (gl, name) = page(x);
        if on {
            ui.out.ring = Some((r, 12.0));
        }
        ui.spot(r, name, 12.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
        let mut q = r.inset(11.0, 0.0);
        ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.accent } else { c.dim });
        q.cut_left(11.0);
        ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
        if x == Page::About && ui.st.update.newer().is_some() {
            ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
        }
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(page(p).1, head, 20.0, 600, c.text);
    a.cut_top(8.0);
    // Measure the page by laying it out without painting.
    let h = {
        let mut l = List { ui, a: rect(0.0, 0.0, a.w, 1e5), dry: true };
        rows(&mut l, p);
        1e5 - l.a.h
    };
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    rows(&mut List { ui, a, dry: false }, p);
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    fn section(&mut self, s: &str) {
        self.a.cut_top(8.0);
        let r = self.a.cut_top(28.0);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5, 600, self.ui.c.dim);
        }
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let r = self.a.cut_top(if sub.is_empty() { 50.0 } else { 62.0 }).inset(0.0, 3.0);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let q = r.inset(ROW_PAD, 0.0);
        let w = q.w - ctl - 14.0;
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(sub, rect(q.x, q.y + 29.0, w, 18.0), 12.0, 400, c.faint);
        }
        Some(r)
    }
    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0) {
            self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
        }
    }
    /// A switch with arrows that move it among the others.
    fn part(&mut self, title: &str, sub: &str, on: bool, flip: Act, earlier: Option<Act>, later: Option<Act>) {
        let Some(mut q) = self.row(title, sub, 118.0) else { return };
        self.ui.toggle(q.cut_right(44.0).center(44.0, 30.0), 1.0, 12.0, on, title, flip);
        q.cut_right(8.0);
        for (glyph, l, act) in [(g::DOWN, tr("Later"), later), (g::UP, tr("Earlier"), earlier)] {
            let r = q.cut_right(30.0).center(28.0, 28.0);
            match act {
                Some(a) => {
                    let s = self.ui.icon_button(r, glyph, l, a);
                    (s.detail, s.tip) = (title.into(), Some(l.into()));
                }
                None => self.ui.p.icon(glyph, r, 15.0, self.ui.c.track),
            }
        }
    }
    /// Small switches next to each other, each with its icon. Pointed at, they say what they do.
    fn chips(&mut self, title: &str, items: &[(char, &'static str, bool, Act)]) {
        let Some(mut q) = self.row(title, "", 46.0 * items.len() as f32) else { return };
        let c = self.ui.c;
        for (glyph, what, on, act) in items.iter().rev() {
            let r = q.cut_right(40.0).center(40.0, 30.0);
            q.cut_right(6.0);
            self.ui.p.fill(r, 10.0, if *on { c.accent } else { c.track });
            self.ui.p.icon(*glyph, r, 14.0, if *on { c.on_accent } else { c.dim });
            let s = self.ui.spot(r, what, 10.0, act.clone());
            (s.role, s.detail, s.tip) = (Role::Toggle(*on), title.into(), Some(format!("{what}: {}", if *on { tr("on") } else { tr("off") })));
        }
    }
    /// A value with a button on either side.
    fn steps(&mut self, title: &str, value: &str, less: Act, more: Act) {
        let Some(mut q) = self.row(title, "", 150.0) else { return };
        for (glyph, l, act) in [(g::ADD, tr("Later"), Some(more)), (' ', "", None), (g::MINUS, tr("Earlier"), Some(less))] {
            match act {
                Some(act) => {
                    let r = q.cut_right(32.0).center(32.0, 30.0);
                    self.ui.p.fill(r, 10.0, self.ui.c.track);
                    self.ui.icon_button(r, glyph, l, act).detail = title.into();
                }
                None => {
                    let r = q.cut_right(84.0);
                    self.ui.center(value, r, 13.5, 600, self.ui.c.text);
                }
            }
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        let w = items.iter().map(|i| self.ui.p.measure(i.0, 12.5, 600)).fold(0.0, f32::max) + 26.0;
        let w = (w * items.len() as f32).min((self.a.w - 2.0 * ROW_PAD) * 0.62);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 17.0, w, 34.0);
        let v: Vec<_> = items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect();
        let from = self.ui.out.spots.len();
        self.ui.segments(r, &v);
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = (self.a.w - 2.0 * ROW_PAD) * 0.36;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn note(&mut self, s: &str) {
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5, self.ui.c.dim);
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

pub use smooth_core::islands::name as island_name;
/// The same, with the names the user gave to containers.
pub fn name_of(b: &smooth_core::config::Bar, i: Island) -> String {
    let own = if let Island::Container(id) = i { b.container(id).map(|c| c.name.trim()).filter(|n| !n.is_empty()) } else { None };
    own.unwrap_or(island_name(i)).to_string()
}
/// The containers, each with its name and what is in it.
fn containers(l: &mut List) {
    let (st, b) = (l.ui.st, &l.ui.st.cfg.bar);
    l.section(tr("Containers"));
    l.note(tr("A container keeps other islands behind one name. Click it on the bar to see them side by side, and again to hide them."));
    l.toggle(tr("Close by themselves"), tr("After a click into another island. Otherwise they stay open until you close them"), b.containers_fold, |c| c.bar.containers_fold ^= true);
    for c in &b.containers {
        let (id, name) = (c.id, name_of(b, Island::Container(c.id)));
        l.section(&name);
        l.field(tr("Name"), "", Field::Box(id), tr("Container"));
        let edits = st.box_edit == Some(id);
        let what = if c.items.is_empty() { tr("It is empty").to_string() } else { c.items.iter().map(|i| island_name(*i)).collect::<Vec<_>>().join(", ") };
        l.button(tr("Islands in it"), &what, if edits { tr("Done") } else { tr("Choose") }, Act::Box(BoxDo::Edit(id)));
        if edits {
            let n = c.items.len();
            for (k, i) in c.items.iter().copied().chain(Island::ALL.iter().copied().filter(|i| i.loose() && !c.items.contains(i))).enumerate() {
                let to = |yes: bool, earlier| {
                    yes.then(|| {
                        Act::Set(Rc::new(move |c: &mut Config| {
                            if let Some(b) = c.bar.container_mut(id) {
                                shift(&mut b.items, &i, earlier);
                            }
                        }))
                    })
                };
                // Whoever takes it from another container should know.
                let other = b.holder(i).filter(|h| h.id != id).map_or(String::new(), |h| format!("{} {}", tr("Now in"), name_of(b, Island::Container(h.id))));
                l.part(island_name(i), &other, k < n, Act::Set(Rc::new(move |c| c.bar.stow(id, i))), to(k > 0 && k < n, true), to(k + 1 < n, false));
            }
        }
        l.button(tr("Remove the container"), tr("Its islands go back to the bar"), tr("Remove"), Act::Box(BoxDo::Remove(id)));
    }
    l.button(tr("Another container"), "", tr("Add"), Act::Box(BoxDo::New));
}

/// The parts of an island: those of `list` in their order, then those of `all` that are not in it.
fn parts<T: Copy + PartialEq + 'static>(
    l: &mut List,
    list: &[T],
    all: &[T],
    name: impl Fn(T) -> (&'static str, &'static str),
    on: impl Fn(T) -> bool,
    flip: fn(&mut Config, T),
    order: fn(&mut Config) -> &mut Vec<T>,
) {
    for (i, p) in list.iter().chain(all.iter().filter(|p| !list.contains(p))).copied().enumerate() {
        // It changes places with its neighbour here: others may be in the list, but not in sight.
        let to = |n: Option<usize>| {
            let other = *list.get(n?)?;
            Some(Act::Set(Rc::new(move |c: &mut Config| swap(order(c), &p, &other))))
        };
        let (title, sub) = name(p);
        l.part(title, sub, on(p), Act::Set(Rc::new(move |c| flip(c, p))), to(i.checked_sub(1).filter(|_| i < list.len())), to(Some(i + 1)));
    }
}

fn rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    match p {
        Page::General => {
            l.section(tr("Basics"));
            l.pick(tr("Language"), "", picks!(cfg.general.language, general.language; tr("Automatic") => Lang::Auto, "English" => Lang::En, "Polski" => Lang::Pl));
            l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
            l.pick(tr("Size"), "", picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger));
            l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, "24 h" => Clock::H24, "12 h" => Clock::H12));
            l.toggle(tr("Time on the main island"), tr("Next to the greeting, the music or the timer in the middle"), cfg.general.time_in_pill, |c| c.general.time_in_pill ^= true);
            l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
            l.section(tr("How the bar shows time and date"));
            formats(l);
            let typed = st.draft(Field::Format).trim();
            let shown = if typed.is_empty() { tr("Such as dddd, MMMM d, yyyy h:mm tt").to_string() } else { format!("{} {}", tr("Shows"), st.written(typed)) };
            l.field(tr("Your own format"), &shown, Field::Format, "ddd d MMM HH:mm");
            l.button(
                tr("Microsoft format strings"),
                tr("The same letters as in .NET and PowerShell"),
                tr("See them all"),
                Act::Url("https://learn.microsoft.com/dotnet/standard/base-types/custom-date-and-time-format-strings".into()),
            );
            l.note(tr("A click on the time copies it just as it is shown."));
            l.section(tr("Cards"));
            l.pick(
                tr("Deck"),
                tr("In the journal and the randomizer"),
                picks!(cfg.general.cards, general.cards; tr("Tarot") => Deck::Tarot, tr("Christian saints") => Deck::Saints, tr("None") => Deck::None),
            );
            match cfg.general.cards {
                Deck::Tarot => l.note(tr("With the tarot come the star signs and the phase of the moon in the journal.")),
                Deck::Saints => l.note(tr("Without the star signs and the phase of the moon.")),
                Deck::None => l.note(tr("No cards, no star signs and no phase of the moon. The journal keeps its word of the day.")),
            }
            if cfg.general.cards != Deck::None {
                l.field(
                    tr("Your own cards"),
                    tr("A folder with pictures of your own, such as PNG; the name of a file is the name of the card"),
                    Field::Deck,
                    &crate::journal::usual_deck(st).to_string_lossy(),
                );
                l.button(tr("Change the cards"), tr("Replace the pictures in the folder, or delete them all for the usual deck"), tr("Open the folder"), Act::Journal(Diary::Deck));
            }
            l.section("Windows");
            l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
            l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
            l.toggle(tr("Step aside for games"), tr("Hides everything and lets go of the keyboard while a game is full screen"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
        }
        Page::Look => {
            l.section(tr("Glass"));
            l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
            l.pick(
                tr("Background"),
                tr("Live blurs what is behind; wallpaper costs less"),
                picks!(cfg.look.glass, look.glass; tr("Live") => Glass::Live, tr("Wallpaper") => Glass::Wallpaper, tr("No blur") => Glass::Clear),
            );
            if let Some(q) = l.row(tr("Tint"), tr("From nearly clear to opaque"), 230.0) {
                let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                l.ui.slider(r, (cfg.look.tint - 0.02) / 0.98, None, tr("Tint"), Slide::Tint);
            }
            if !st.look.transparency && cfg.look.glass != Glass::Clear {
                l.note(tr("Transparency effects are switched off in Windows, so only “No blur” lets anything through here."));
            }
            accent(l);
            l.field(tr("Typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
            l.section(tr("Motion"));
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
            l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
            if !st.look.animations {
                l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
            }
        }
        Page::Bar => {
            l.section(tr("Position"));
            l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top));
            l.pick(tr("Alignment"), "", picks!(cfg.bar.align, bar.align; tr("Left") => Side::Left, tr("Center") => Side::Center, tr("Right") => Side::Right));
            l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
            l.pick(
                tr("Hide by itself"),
                tr("Touch the edge of the screen to bring it back"),
                picks!(cfg.bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When in the way") => Hide::Covered, tr("Always") => Hide::Always),
            );
            match cfg.bar.hide {
                Hide::Never => l.toggle(tr("Keep space for the bar"), tr("Maximised windows end above it"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true),
                Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
                Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
            }
            l.section(tr("Islands"));
            l.note(tr("Drag islands along the bar to arrange them."));
            l.button(tr("What they show"), tr("Containers for them, their size and their parts"), tr("Islands"), Act::Open(What::Settings(Page::Islands)));
            for i in Island::ALL.iter().copied().filter(|i| !i.fixed() && !i.service()) {
                let on = cfg.bar.has(i);
                l.switch(island_name(i), "", on, Act::Set(Rc::new(move |c| c.bar.flip(i))));
            }
            l.button(tr("Cameras, Twitch, YouTube, VPN and Docker"), tr("They have a page of their own"), tr("Services"), Act::Open(What::Settings(Page::Services)));
            l.section(tr("Apps"));
            l.switch(tr("Hide the pinned apps"), tr("Until you press the arrow next to the open ones"), cfg.bar.fold_pins, Act::FoldPins);
            l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
            l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
        }
        Page::Islands => {
            containers(l);
            l.section(tr("How much they show"));
            l.note(tr("Minimized: only the icon; point at it to read the rest. Expanded: all details. If the bar gets too full, some show less, and it says so here."));
            for i in cfg.bar.all().filter(|i| !views(*i).is_empty()) {
                let now = cfg.bar.view(i);
                // An island without details has nothing to expand.
                let now = if views(i).contains(&now) { now } else { View::Standard };
                let items: Vec<Pick> = views(i)
                    .iter()
                    .map(|v| {
                        let v = *v;
                        let name = match v {
                            View::Minimal => tr("Minimized"),
                            View::Standard => tr("Standard"),
                            View::Expanded => tr("Expanded"),
                        };
                        (name, v == now, Rc::new(move |c: &mut Config| c.bar.set_view(i, v)) as Change)
                    })
                    .collect();
                l.pick(&name_of(&cfg.bar, i), super::bar::cramped(st, l.ui.ctx, i), &items);
            }
            l.section(tr("In the clock and status"));
            parts(
                l,
                &cfg.bar.status,
                &StatusPart::ALL,
                |p| match p {
                    StatusPart::Weather => (tr("Weather"), ""),
                    StatusPart::Quick => (tr("Quick settings"), ""),
                    StatusPart::Clock => (tr("Clock"), ""),
                },
                |p| cfg.bar.status.contains(&p),
                |c, p| c.bar.flip_status(p),
                |c| &mut c.bar.status,
            );
            if cfg.bar.has(Island::System) {
                l.section(tr("In the system monitor"));
                parts(l, &cfg.bar.metrics, &Metric::ALL, |m| (metric_name(m), ""), |m| cfg.bar.metrics.contains(&m), |c, m| c.bar.flip_metric(m), |c| &mut c.bar.metrics);
            }
            if cfg.bar.has(Island::Av) {
                l.section(tr("In audio and video"));
                parts(l, &cfg.bar.av, &Av::ALL, |p| (super::av::name(p), ""), |p| cfg.bar.av.contains(&p), |c, p| c.bar.flip_av(p), |c| &mut c.bar.av);
            }
            if cfg.bar.has(Island::Wellness) {
                l.section(tr("In wellness"));
                let n = st.well.checks.len();
                for (i, k) in st.well.checks.iter().enumerate() {
                    let to = |yes: bool, earlier| yes.then_some(Act::Check(i, Do::Move(earlier)));
                    l.part(super::wellness::name(&k.kind), "", k.on, Act::Check(i, Do::Flip), to(i > 0, true), to(i + 1 < n, false));
                }
            }
            if cfg.bar.has(Island::Randomizer) {
                l.section(tr("In the randomizer"));
                l.toggle(tr("Animations"), tr("Even if they are off in Windows"), cfg.randomizer.animate, |c| c.randomizer.animate ^= true);
            }
            if cfg.bar.has(Island::Pet) {
                l.section(tr("With the pet"));
                l.toggle(tr("Let it talk"), tr("In a bubble above the bar, every few minutes and when it needs something"), cfg.pet.talk, |c| c.pet.talk ^= true);
                l.toggle(tr("Let it move"), tr("Even if animations are off in Windows"), cfg.pet.animate, |c| c.pet.animate ^= true);
                l.toggle(tr("Earn by typing"), tr("One Wuwabuck for six keys, in any program. Only their number is counted, never which ones"), cfg.pet.typing, |c| c.pet.typing ^= true);
                l.toggle(tr("Rare surprises"), tr("The pony can be scary and loud, but hardly ever"), cfg.pet.fright, |c| c.pet.fright ^= true);
            }
            if cfg.bar.has(Island::Journal) {
                l.section(tr("In the journal"));
                parts(
                    l,
                    &cfg.psyche(),
                    &[],
                    |p| match p {
                        Psyche::Word => (tr("Word of the day"), ""),
                        Psyche::Tarot if cfg.general.cards == Deck::Saints => (tr("Saint of the day"), tr("One drawn at random for each day")),
                        Psyche::Tarot => (tr("Tarot card"), tr("One drawn at random for each day")),
                        Psyche::Sun => (tr("Sun and seasons"), tr("Its sign of the zodiac, and the next equinox or solstice")),
                        Psyche::Moon => (tr("Phase of the moon"), ""),
                    },
                    |p| cfg.journal.has(p),
                    |c, p| c.journal.flip(p),
                    |c| &mut c.journal.order,
                );
                l.toggle(tr("Write down voice notes"), tr("On this PC; nothing is sent anywhere"), cfg.journal.transcribe, |c| c.journal.transcribe ^= true);
                if cfg.journal.transcribe {
                    let (name, what) = (tr("Better transcription"), tr("Whisper hears far better than Windows, and runs on this PC"));
                    match st.journal.ear {
                        Ear::Missing => l.button(name, what, tr("Download 200 MB"), Act::Journal(Diary::Whisper(true))),
                        Ear::Failed => l.button(name, tr("The download failed"), tr("Try again"), Act::Journal(Diary::Whisper(true))),
                        Ear::Fetching(v) => l.note(&format!("{} {:.0}%", tr("Downloading…"), v * 100.0)),
                        Ear::Ready => l.button(name, tr("Whisper is installed"), tr("Remove"), Act::Journal(Diary::Whisper(false))),
                    }
                }
                l.field(tr("Folder"), tr("Each day has a folder of its own, for the entry and the voice notes"), Field::Folder, &crate::journal::usual().to_string_lossy());
                if crate::journal::in_cloud(&crate::journal::folder(st)) {
                    l.note(tr("This folder is in OneDrive, so your entries and recordings are kept there too. For a journal only on this PC, choose another folder."));
                }
            }
        }
        Page::Home => {
            l.section(tr("What the pill opens"));
            l.toggle(tr("Music"), "", cfg.home.media, |c| c.home.media ^= true);
            l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
            l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
            l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
            l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
            l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
            l.section(tr("Focus"));
            l.pick(tr("Length"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
        }
        Page::Search => {
            l.section(tr("Search"));
            l.pick(
                tr("Search the web with"),
                "",
                picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave),
            );
            l.toggle(tr("Find files"), tr("Uses the index Windows already keeps"), cfg.search.files, |c| c.search.files ^= true);
            l.section(tr("Start"));
            l.toggle(tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true);
            l.toggle(tr("Show all apps"), tr("Without them only the pinned ones; search still finds everything"), cfg.search.all_apps, |c| c.search.all_apps ^= true);
            l.section(tr("Good to know"));
            l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
        }
        Page::Alerts => {
            let a = &cfg.alerts;
            l.section(tr("Quiet"));
            l.toggle(tr("Do not disturb"), tr("Only what you allowed below still shows. The rest waits quietly in the home panel"), a.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
            l.toggle(tr("Quiet hours"), tr("The same every day by itself"), a.hours, |c| c.alerts.hours ^= true);
            if a.hours {
                for (name, at, end) in [(tr("They begin"), a.from, false), (tr("They end"), a.to, true)] {
                    let step = |by: u16| {
                        Act::Set(Rc::new(move |c: &mut Config| {
                            let t = if end { &mut c.alerts.to } else { &mut c.alerts.from };
                            *t = (*t + by) % 1440;
                        }))
                    };
                    l.steps(name, &st.clock(at.into()), step(1440 - 30), step(30));
                }
            }
            l.section(tr("What may speak up"));
            l.note(tr("For each: show it on the bar, play a sound, and do so even when it is quiet."));
            for n in Notice::ALL {
                if n == Notice::Agents && st.found.t3.is_none() {
                    continue;
                }
                let r = a.rule(n);
                let flip = |f: fn(&mut Rule)| Act::Set(Rc::new(move |c: &mut Config| c.alerts.change(n, f)));
                l.chips(
                    notice(n),
                    &[
                        (g::BELL, tr("Show"), r.pop, flip(|r| r.pop ^= true)),
                        (if r.sound { g::VOLUME[2] } else { g::MUTE }, tr("Sound"), r.sound, flip(|r| r.sound ^= true)),
                        (g::MOON, tr("Even when it is quiet"), r.always, flip(|r| r.always ^= true)),
                    ],
                );
            }
            l.toggle(tr("Pets may talk"), "", cfg.pet.talk, |c| c.pet.talk ^= true);
            l.section(tr("Sound"));
            l.toggle(tr("Sounds"), tr("Off: nothing here ever makes a sound"), a.sounds, |c| c.alerts.sounds ^= true);
            if a.sounds {
                l.pick(tr("Which one"), "", picks!(a.chime, alerts.chime; tr("Soft") => Chime::Soft, tr("Little bell") => Chime::Bell, tr("Drops") => Chime::Drop, tr("Tick") => Chime::Tick));
                if let Some(q) = l.row(tr("Volume"), "", 230.0) {
                    l.ui.slider(rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0), a.volume, None, tr("Volume"), Slide::Chime);
                }
            }
            l.section(tr("How they show"));
            l.pick(tr("For how long"), "", picks!(a.seconds, alerts.seconds; "3 s" => 3, "6 s" => 6, "10 s" => 10, "20 s" => 20, "1 min" => 60));
            l.toggle(tr("Show what messages say"), tr("Off: only which program they are from"), a.words, |c| c.alerts.words ^= true);
            l.toggle(tr("Programs that call light up"), tr("Their place on the bar takes your colour"), a.glow, |c| c.alerts.glow ^= true);
            l.toggle(tr("Come out for messages"), tr("When the bar is hidden, the main island appears to tell them"), a.come_out, |c| c.alerts.come_out ^= true);
            if a.come_out {
                l.toggle(tr("Reminders over full screen"), tr("Wellness, events and channels also over a video"), a.over_video, |c| c.alerts.over_video ^= true);
            }
            l.toggle(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), a.codes, |c| c.alerts.codes ^= true);
            l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), a.shots, |c| c.alerts.shots ^= true);
            l.button(tr("Try it"), tr("One like this, whatever the switches above say"), tr("Show one"), Act::TryAlert);
            l.section("T3 Code");
            l.pick(
                tr("Agents"),
                if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
                picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
            l.section(tr("From other programs"));
            for id in senders(st) {
                let (shows, sounds) = (!a.muted.contains(&id), !a.silent.contains(&id));
                let flip = |of: fn(&mut Config) -> &mut Vec<String>| {
                    let id = id.clone();
                    Act::Set(Rc::new(move |c: &mut Config| {
                        let v = of(c);
                        match v.iter().position(|x| *x == id) {
                            Some(i) => drop(v.remove(i)),
                            None => v.push(id.clone()),
                        }
                    }))
                };
                let sound = sounds && a.rule(Notice::Programs).sound;
                let chips = [(g::BELL, tr("Show"), shows, flip(|c| &mut c.alerts.muted)), (if sound { g::VOLUME[2] } else { g::MUTE }, tr("Sound"), sound, flip(|c| &mut c.alerts.silent))];
                // Without sounds for programs there is nothing to choose for one.
                l.chips(&st.app_name(&id), if a.rule(Notice::Programs).sound { &chips } else { &chips[..1] });
            }
            if st.notes_denied {
                l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
            }
            l.button(tr("Windows shows its own banners too"), tr("With sounds of their own. You can switch both off there"), tr("Open settings"), Act::Url("ms-settings:notifications".into()));
        }
        Page::Keys => {
            l.section(tr("Taken over from Windows"));
            if st.trial {
                l.note(tr("This copy was started with --try, so all keys stay with Windows for now. Start it without --try to use these."));
            }
            l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+B, Win+S"), cfg.general.win_key, |c| c.general.win_key ^= true);
            l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
            l.toggle(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
            l.toggle(
                "Win+V",
                if cfg.feeds.clipboard { tr("What you copied, with pictures and a search") } else { tr("Needs “Remember what I copy”, under Privacy") },
                cfg.general.clips_key,
                |c| c.general.clips_key ^= true,
            );
            l.section(tr("All shortcuts"));
            for (k, t) in [
                ("Win", tr("Start and search")),
                ("Win + 1…9", tr("Open or switch to an app on the bar")),
                ("Win + Shift + 1…9", tr("New window of that app")),
                ("Win + A", tr("Quick settings")),
                ("Win + B", tr("Apps in the background")),
                ("Win + V", tr("What you copied")),
                ("Alt + Tab", tr("Switch windows")),
                ("Ctrl + ↵", tr("Open a result as administrator")),
                ("Esc", tr("Close")),
            ] {
                if let Some(q) = l.row(t, "", 190.0) {
                    let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
                    let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
                    l.ui.p.fill(r, 8.0, l.ui.c.track);
                    l.ui.center(k, r, 12.5, 600, l.ui.c.dim);
                }
            }
            l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
        }
        Page::Ai => {
            l.section(tr("Where the numbers come from"));
            match st.found.t3 {
                Some(n) => {
                    let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits", ["konto z limitami", "konta z limitami", "kont z limitami"]));
                    l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
                }
                None => {
                    l.row("T3 Code", tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
                }
            }
            if st.claude_ready {
                l.row("Claude Code", tr("Connected: limits update while you use it"), 0.0);
            } else {
                l.button("Claude Code", tr("Reads your limits from its status line, never your account"), tr("Connect"), Act::ClaudeSetup);
            }
            l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
            for (i, s) in cfg.ai.sources.iter().enumerate() {
                let name = if s.starts_with("https://") { short_url(s) } else { smooth_platform::util::file_stem(s) };
                let sub = match st.found.own.get(i) {
                    Some(0) => tr("No limits in there").to_string(),
                    Some(n) => plural(*n as u64, "account with limits", "accounts with limits", ["konto z limitami", "konta z limitami", "kont z limitami"]),
                    None => String::new(),
                };
                let gone = s.clone();
                l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
            }
            l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
            l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
            if !st.accounts.is_empty() {
                l.section(tr("Accounts"));
                for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                    let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
                    let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
                    let to = |s: Seat| -> Change {
                        let id = p.id.clone();
                        Rc::new(move |c: &mut Config| {
                            c.ai.accounts.insert(id.clone(), s);
                        })
                    };
                    l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
                }
            }
            l.section(tr("On the bar"));
            l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
            l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
            let on = cfg.bar.has(Island::Ai);
            l.switch(
                tr("Show this island"),
                "",
                on,
                Act::Set(Rc::new(move |c| {
                    if on == c.bar.has(Island::Ai) {
                        c.bar.flip(Island::Ai)
                    }
                })),
            );
            l.section(tr("Notifications"));
            l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);
        }
        Page::Feeds => {
            l.section(tr("Weather"));
            match &cfg.weather.town {
                Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
                None => {
                    l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
                    for t in st.towns.iter().take(6) {
                        l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                    }
                }
            }
            l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
            l.section(tr("Calendars"));
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                l.button(
                    &short_url(u),
                    tr("Refreshes every half hour"),
                    tr("Remove"),
                    Act::Set(Rc::new(move |c| {
                        if i < c.feeds.calendars.len() {
                            c.feeds.calendars.remove(i);
                        }
                    })),
                );
            }
            l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://…");
            l.section(tr("Accounts"));
            l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
        }
        Page::Services => {
            let s = &cfg.services;
            l.section(tr("On the bar"));
            for i in Island::SERVICES {
                l.switch(island_name(i), "", cfg.bar.has(i), Act::Set(Rc::new(move |c| c.bar.flip(i))));
            }
            l.section(tr("GIFs"));
            for s in smooth_core::gifs::Source::ALL {
                if let Some(door) = s.door() {
                    l.button(s.name(), tr("The key is free; make an account and an app there"), tr("Get a key"), Act::Url(door.into()));
                    l.field(&tr("Key for {}").replace("{}", s.name()), "", Field::GifKey(s), tr("Paste it here"));
                }
            }
            l.note(tr("Wikimedia Commons needs no key. What you type goes to the service you search, and the keys are encrypted on this PC."));
            l.section(tr("Cameras"));
            for (i, cam) in s.cameras.iter().enumerate() {
                l.button(&cam.name, &short_url(&cam.url), tr("Remove"), {
                    let gone = s.cameras[i].clone();
                    Act::Set(Rc::new(move |c| c.services.cameras.retain(|x| *x != gone)))
                });
            }
            l.field(tr("Add a page"), tr("Ring, or a name and an address that shows a camera"), Field::CameraPage, "Door https://…");
            l.note(tr("Pages open in a window above the bar and remember who is signed in. Blink has no live view for browsers, only its app for phones."));
            l.section("Twitch");
            match &st.twitch.door {
                Door::In(name) => l.button(tr("Connected"), name, tr("Disconnect"), Act::Serve(Serve::Leave)),
                door => {
                    l.button(
                        tr("1. Register a program"),
                        tr("Free: any name, http://localhost as address, type Public"),
                        tr("Open the page"),
                        Act::Url("https://dev.twitch.tv/console/apps/create".into()),
                    );
                    l.field(tr("2. Its Client ID"), tr("Paste it here"), Field::TwitchId, "Client ID");
                    let (sub, label) = match door {
                        Door::Code(code, _) => (format!("{} {code}", tr("Confirm this code on the page:")), tr("Start again")),
                        Door::Knocking => (tr("Asking Twitch…").to_string(), tr("Start again")),
                        Door::Shut(why) if !why.is_empty() => (why.clone(), tr("Connect")),
                        Door::Shut(_) => (tr("Nothing came of it").to_string(), tr("Connect")),
                        _ => (tr("It may see whom you follow, and nothing else").to_string(), tr("Connect")),
                    };
                    l.button(tr("3. Connect"), &sub, label, Act::Serve(Serve::Join));
                }
            }
            l.toggle(tr("Tell me who goes live"), "", s.twitch_tell, |c| c.services.twitch_tell ^= true);
            l.section("YouTube");
            l.field(tr("Add a channel"), tr("Its @name or address, or subscriptions.csv from Google Takeout"), Field::Channel, "@name");
            for ch in &s.youtube {
                let gone = ch.id.clone();
                l.button(if ch.name.is_empty() { &ch.id } else { &ch.name }, "", tr("Remove"), Act::Set(Rc::new(move |c| c.services.youtube.retain(|x| x.id != gone))));
            }
            l.toggle(tr("Tell me about new videos and broadcasts"), "", s.youtube_tell, |c| c.services.youtube_tell ^= true);
            l.toggle(tr("Shorts too"), "", s.shorts, |c| c.services.shorts ^= true);
            l.section("ExpressVPN");
            l.toggle(tr("Hide its notifications"), tr("While its island is on the bar. Those of Windows may stop only after you sign in again."), s.vpn_hush, |c| c.services.vpn_hush ^= true);
            l.note(tr("It is switched by the program that comes with it. Choose the place to connect to in its own window."));
            l.section("Docker");
            l.button("Docker Desktop", &super::services::docker_words(st), tr("Open"), Act::Serve(Serve::DockerWindow));
            l.note(tr("Starts and stops the containers of this PC. New ones are made, and old ones deleted, in Docker itself."));
        }
        Page::Privacy => {
            l.section(tr("What stays here"));
            l.note(tr("There is no account and no tracking. Notes, codes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
            l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
            l.note(tr("What you copy, codes and the addresses of calendars are encrypted for your Windows account."));
            l.note(tr("The journal has a folder of its own, with plain files that any program of yours can read."));
            l.section(tr("What goes online"));
            l.note(if UPDATES {
                tr("GitHub is asked for new versions, unless you switch that off. The rest only if you switch it on: weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub. Web searches open in your browser.")
            } else {
                tr("Only what you switch on: weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub. Web searches open in your browser.")
            });
            l.note(tr("Services too are asked only while they are on the bar: Twitch with your account, YouTube without one, and pages with cameras when you open them. GIFs are looked for only when you open their island."));
            l.button(tr("Your data"), "", tr("Open folder"), Act::Url(smooth_platform::util::data_dir().to_string_lossy().into_owned()));
        }
        Page::About => {
            l.section(smooth_core::APP);
            let u = &st.update;
            let title = format!("{} {}", tr("Version"), Version::own());
            let last = || u.looked.map_or(String::new(), |t| format!("{} {}", tr("looked at"), st.clock(minutes(t))));
            match (&u.stage, u.newer()) {
                _ if !UPDATES => drop(l.row(&title, tr("This copy does not look for new versions"), 0.0)),
                (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
                (_, Some(r)) => l.button(&title, &tr("Smooth {} is here").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update)),
                (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
                (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
            }
            if UPDATES {
                l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day; nothing is installed by itself"), cfg.general.updates, |c| c.general.updates ^= true);
            }
            l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
            l.button(tr("When something goes wrong"), tr("Errors and crashes are written down here, without anything private"), tr("Open folder"), Act::Logs);
            l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
        }
    }
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

/// Ways to write the time, each shown as it would look now.
fn formats(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.general.time_format.trim();
    let all: Vec<&str> = [""].into_iter().chain(smooth_core::when::READY).collect();
    for two in all.chunks(2) {
        let mut row = l.a.cut_top(44.0).inset(0.0, 3.0);
        if l.dry {
            continue;
        }
        let (c, w) = (l.ui.c, (row.w - 6.0) / 2.0);
        for f in two {
            let r = row.cut_left(w);
            row.cut_left(6.0);
            let (on, own) = (*f == cur, f.to_string());
            let name = if f.is_empty() { tr("Automatic").to_string() } else { st.written(f) };
            l.ui.p.fill(r, ROW_RADIUS, if on { c.accent } else { c.card });
            l.ui.center(&name, r.inset(10.0, 0.0), 13.0, if on { 600 } else { 400 }, if on { c.on_accent } else { c.text });
            let s = l.ui.spot(r, &name, ROW_RADIUS, Act::Set(Rc::new(move |c| c.general.time_format = own.clone())));
            s.role = Role::Radio(on);
            s.tip = Some(if f.is_empty() { tr("The date is as long as the view of the island says").into() } else { f.to_string() });
        }
    }
}

fn notice(n: Notice) -> &'static str {
    match n {
        Notice::Programs => tr("Other programs"),
        Notice::Codes => tr("Login codes"),
        Notice::Done => tr("Answers such as “Copied”"),
        Notice::Trouble => tr("When something did not work"),
        Notice::Timer => tr("Timer"),
        Notice::Events => tr("Events"),
        Notice::Wellness => tr("Wellness"),
        Notice::Live => tr("Live channels and new videos"),
        Notice::Services => tr("VPN and Docker"),
        Notice::Limits => tr("AI limits"),
        Notice::Agents => tr("Agents"),
        Notice::Updates => tr("New versions of Smooth"),
    }
}
/// Programs with a rule of their own, those that have a message waiting, and the others that ever sent one.
fn senders(st: &State) -> Vec<String> {
    let a = &st.cfg.alerts;
    let known = st.senders.iter().filter(|s| st.app(s).is_some());
    let mut all: Vec<String> = a.muted.iter().chain(&a.silent).chain(st.notes.iter().map(|n| &n.aumid)).chain(known).filter(|s| !s.is_empty()).cloned().collect();
    all.sort_by_cached_key(|s| (st.app_name(s).to_lowercase(), s.clone()));
    all.dedup();
    all
}

fn accent(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.look.accent.clone();
    let Some(q) = l.row(tr("Accent"), tr("Automatic follows the wallpaper"), 290.0) else { return };
    let c = l.ui.c;
    let choices = ["", "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        let col = smooth_core::color::Color::parse(hex).unwrap_or(st.accent);
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if hex.is_empty() {
            l.ui.center("A", r, 11.0, 600, smooth_core::color::rgb(0x101014));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = if hex.is_empty() { tr("Automatic") } else { hex };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}
