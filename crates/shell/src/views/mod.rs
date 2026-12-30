//! What each piece of glass shows. Views only read the state; clicking returns an `Act`.
pub mod av;
pub mod bar;
pub mod bookmarks;
pub mod calm;
pub mod clips;
pub mod events;
pub mod gifs;
pub mod home;
pub mod journal;
pub mod menu;
pub mod pet;
pub mod quick;
pub mod random;
pub mod services;
pub mod settings;
pub mod start;
pub mod switcher;
pub mod tongue;
pub mod update;
pub mod welcome;
pub mod wellness;
pub mod widgets;

use crate::state::*;
use crate::ui::{Ctx, Ui};
use smooth_compose::painter::Shared;
use smooth_core::color::Color;

/// Parts of the state. A view is painted again only when one of its parts changed.
pub mod topic {
    pub const CLOCK: u64 = 1;
    pub const MEDIA: u64 = 1 << 1;
    pub const SOUND: u64 = 1 << 2;
    pub const NET: u64 = 1 << 3;
    pub const POWER: u64 = 1 << 4;
    pub const STATS: u64 = 1 << 5;
    pub const APPS: u64 = 1 << 6;
    pub const ICONS: u64 = 1 << 7;
    pub const NOTES: u64 = 1 << 8;
    pub const TRAY: u64 = 1 << 9;
    pub const WEATHER: u64 = 1 << 10;
    pub const AGENDA: u64 = 1 << 11;
    pub const LISTS: u64 = 1 << 12;
    pub const TIMER: u64 = 1 << 13;
    pub const SEARCH: u64 = 1 << 14;
    pub const LIMITS: u64 = 1 << 15;
    pub const GITHUB: u64 = 1 << 16;
    pub const SCREEN: u64 = 1 << 17;
    pub const WALL: u64 = 1 << 18;
    pub const EDIT: u64 = 1 << 19;
    pub const PRIVACY: u64 = 1 << 20;
    pub const PILL: u64 = 1 << 21;
    pub const VIEW: u64 = 1 << 22;
    pub const UPDATE: u64 = 1 << 23;
    pub const DISPLAY: u64 = 1 << 24;
    pub const WELL: u64 = 1 << 25;
    pub const JOURNAL: u64 = 1 << 26;
    pub const CALM: u64 = 1 << 27;
    pub const TONGUE: u64 = 1 << 28;
    pub const SERVICES: u64 = 1 << 29;
    pub const MARKS: u64 = 1 << 30;
    pub const CHANCE: u64 = 1 << 31;
    pub const PET: u64 = 1 << 32;
    pub const GIFS: u64 = 1 << 33;
    /// Only the clock, every second.
    pub const TIME: u64 = 1 << 34;
    pub const ALL: u64 = u64::MAX;
}

/// What a surface is called, for those who cannot see it.
pub fn title(st: &State, w: &What) -> String {
    use smooth_core::i18n::tr;
    match w {
        What::Home => tr("Home").into(),
        What::Start => tr("Start").into(),
        What::Code => tr("Login code").into(),
        What::Clips => tr("Clipboard").into(),
        What::Shot => tr("Screenshot").into(),
        What::Update => tr("New version").into(),
        What::Quick(_) => tr("Quick settings").into(),
        What::Weather => tr("Weather").into(),
        What::System(m) => bar::metric_name(*m).into(),
        What::Av(p) => av::name(*p).into(),
        What::Windows(id) => st.app_name(id),
        What::Carried(w) => st.wins.iter().find(|x| x.hwnd == *w).map_or(String::new(), |x| x.title.clone()),
        What::Settings(_) => tr("Settings").into(),
        What::Welcome(_) => smooth_core::APP.into(),
        What::Switcher => tr("Switch windows").into(),
        What::Menu(Menu::Uninstall(id)) => menu::question(st, id),
        What::Menu(Menu::Program(exe)) => st.app_name(exe),
        What::Menu(_) => tr("Menu").into(),
        What::Tip(t) => t.clone(),
        What::Island(i) | What::Widget(i) => settings::name_of(&st.cfg.bar, *i),
    }
}

/// The same as `topics`, for a container that depends on what is in it.
pub fn topics_now(st: &State, w: &What) -> u64 {
    match w {
        What::Island(smooth_core::config::Island::Container(id)) => {
            let Some(b) = st.cfg.bar.container(*id) else { return 0 };
            // Shut, it only tells whether somebody in it wants something.
            let of = |i: &smooth_core::config::Island| if b.open || bar::may_call(*i) { topics(&What::Island(*i)) } else { 0 };
            topic::VIEW | b.items.iter().map(of).fold(0, |a, b| a | b)
        }
        _ => topics(w),
    }
}
pub fn topics(w: &What) -> u64 {
    use smooth_core::config::Island as I;
    use topic::*;
    match w {
        What::Island(I::Pill) => PILL | MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | TIME | SOUND | LISTS,
        What::Island(I::Status) => CLOCK | TIME | NET | SOUND | POWER | WEATHER | PRIVACY,
        What::Island(I::Apps) | What::Widget(I::Apps) => APPS | ICONS,
        What::Island(I::System) => STATS,
        What::System(_) => STATS | ICONS,
        What::Island(I::Wellness) => WELL | SCREEN,
        What::Widget(I::Wellness) => WELL | SCREEN | EDIT | VIEW,
        What::Island(I::Cameras | I::Twitch | I::Youtube | I::Vpn | I::Docker) => SERVICES,
        What::Widget(i) if i.service() => SERVICES | VIEW | CLOCK,
        // It always says the same, too.
        What::Island(I::Bookmarks) => 0,
        What::Widget(I::Bookmarks) => MARKS | EDIT | VIEW,
        What::Island(I::Gifs) => VIEW,
        What::Widget(I::Gifs) => GIFS | EDIT | VIEW,
        What::Island(I::Randomizer) => CHANCE,
        What::Island(I::Pet) => PET,
        What::Widget(I::Pet) => PET | VIEW | CLOCK,
        What::Widget(I::Randomizer) => CHANCE | EDIT | VIEW | ICONS,
        What::Island(I::Calm) => CALM,
        What::Widget(I::Calm) => CALM | VIEW,
        What::Island(I::Language) => TONGUE,
        What::Widget(I::Language) => TONGUE | VIEW,
        What::Island(I::Journal) => JOURNAL | CLOCK,
        What::Widget(I::Journal) => JOURNAL | EDIT | VIEW | ICONS,
        What::Island(I::Events) => AGENDA | CLOCK,
        What::Widget(I::Events) => AGENDA | CLOCK | EDIT | VIEW,
        What::Island(I::Av) => SOUND | PRIVACY | DISPLAY,
        What::Av(_) => SOUND | PRIVACY | DISPLAY | APPS,
        What::Island(I::Ai) | What::Widget(I::Ai) => LIMITS | CLOCK,
        What::Island(I::Github) | What::Widget(I::Github) => GITHUB,
        What::Island(I::ScreenTime) | What::Widget(I::ScreenTime) => SCREEN | ICONS | VIEW,
        What::Island(I::Wallpaper) | What::Widget(I::Wallpaper) => WALL | ICONS,
        // It always says the same.
        What::Island(I::Startup) => 0,
        // See `topics_now`.
        What::Island(I::Container(_)) => VIEW,
        What::Widget(_) => VIEW,
        What::Home => MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | LISTS | EDIT | VIEW | UPDATE,
        What::Start => SEARCH | ICONS | APPS | EDIT | VIEW,
        What::Code => PILL | VIEW,
        What::Clips => LISTS | ICONS | EDIT | VIEW | CLOCK,
        What::Shot => PILL | LISTS | ICONS | VIEW,
        What::Update => UPDATE | VIEW,
        What::Switcher => VIEW | ICONS | EDIT,
        What::Quick(_) => SOUND | NET | POWER | TRAY | ICONS | VIEW | EDIT | TIMER,
        What::Weather => WEATHER,
        What::Windows(_) | What::Carried(_) => APPS | ICONS,
        What::Menu(_) => VIEW,
        What::Tip(_) => 0,
        What::Settings(Page::Services) => VIEW | EDIT | SERVICES,
        What::Settings(_) | What::Welcome(_) => VIEW | EDIT | ICONS | UPDATE,
    }
}

/// What a surface is, in two parts: the panel around the list, and the list in it. The month
/// in Home is in neither: opening it only makes the panel taller, painted in place.
pub struct Key {
    shell: String,
    content: String,
}

/// How much of a surface a change replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The same list: paint in place.
    InPlace,
    /// The same panel, another list in it: the chrome stays, only the list cross-fades.
    Content,
    /// Another panel: the whole page cross-fades.
    Page,
}

pub fn change(old: &Key, new: &Key) -> Change {
    if old.shell != new.shell {
        Change::Page
    } else if old.content != new.content {
        Change::Content
    } else {
        Change::InPlace
    }
}

pub fn key(st: &State, w: &What) -> Key {
    use smooth_core::config::Island as I;
    let (shell, content) = match w {
        What::Island(I::Pill) => (
            match st.pill() {
                Pill::Media => format!("m{}", st.track.as_ref().map_or("", |t| t.title.as_str())),
                Pill::Shot => format!("s{}", st.shot.map_or(0, |s| s.id)),
                Pill::Toast => st.toast.as_ref().map_or(String::new(), |t| format!("t{}{}", t.note.id, t.note.title)),
                Pill::Word => st.toast.as_ref().map_or(String::new(), |t| format!("w{}{}", t.note.title, t.note.body)),
                p => format!("{p:?}"),
            },
            String::new(),
        ),
        What::Widget(I::Bookmarks) => ("marks".into(), format!("{:?}{}", st.marks.path, st.draft(Field::Marks).trim())),
        What::Widget(I::Gifs) => ("gifs".into(), st.gifs.turn.to_string()),
        // Each has a size of its own.
        What::Widget(I::Randomizer) => (format!("random{:?}", st.cfg.randomizer.tab), String::new()),
        What::Island(i) => (format!("{i:?}"), String::new()),
        What::Home => ("home".into(), format!("{:?}", st.tab)),
        What::Clips => ("clips".into(), format!("{:?}", st.sort)),
        // The results are chrome, not a list, and the panel changes size: a page change.
        What::Start => (format!("start{}", st.draft(Field::Search).is_empty()), String::new()),
        What::Update => (format!("update{:?}", std::mem::discriminant(&st.update.stage)), String::new()),
        What::Settings(p) => ("settings".into(), format!("{p:?}")),
        w => (format!("{w:?}"), String::new()),
    };
    Key { shell, content }
}

/// Size in units of the interface, before scaling.
pub fn size(st: &State, sh: &Shared, ctx: Ctx, w: &What) -> (f32, f32) {
    match w {
        What::Island(i) => bar::size(st, sh, ctx, *i),
        What::Home => home::size(st, ctx),
        What::Start => start::size(st, ctx),
        What::Code => bar::CODE_SIZE,
        What::Clips => clips::size(ctx),
        What::Shot => clips::shot_size(st),
        What::Update => update::size(st, sh, ctx),
        What::Switcher => switcher::size(st, ctx),
        What::Quick(q) => quick::size(st, ctx, *q),
        What::Av(_) => av::size(st, sh, ctx),
        What::Widget(smooth_core::config::Island::Wellness) => wellness::size(st, ctx),
        What::Widget(smooth_core::config::Island::Events) => events::size(st, ctx),
        What::Widget(smooth_core::config::Island::Journal) => journal::size(st, ctx),
        What::Widget(smooth_core::config::Island::Calm) => calm::size(st, ctx),
        What::Widget(smooth_core::config::Island::Language) => tongue::size(st, sh, ctx),
        What::Widget(smooth_core::config::Island::Bookmarks) => bookmarks::size(ctx),
        What::Widget(smooth_core::config::Island::Gifs) => gifs::size(ctx),
        What::Widget(smooth_core::config::Island::Randomizer) => random::size(st, ctx),
        What::Widget(smooth_core::config::Island::Pet) => pet::size(ctx),
        What::Widget(i) if i.service() => services::size(st, ctx, *i),
        What::Widget(_) | What::System(_) | What::Weather | What::Windows(_) => widgets::size(st, ctx, w),
        What::Carried(_) => widgets::PREVIEW,
        What::Menu(m) => menu::size(st, sh, m),
        What::Tip(t) => (sh.measure(t, 12.5, 400, None).0.min(420.0).ceil() + 22.0 + if swatch(t).is_some() { 22.0 } else { 0.0 }, 30.0),
        What::Settings(_) => (settings::W.min(ctx.w - 24.0), settings::H.min(ctx.h - 90.0)),
        What::Welcome(_) => welcome::SIZE,
    }
}

/// Whether one simply takes the place of the other, as colours under a moving pointer do.
pub fn flows(a: &What, b: &What) -> bool {
    matches!((a, b), (What::Tip(a), What::Tip(b)) if swatch(a).is_some() && swatch(b).is_some())
}
/// A tip that names a colour shows it too.
fn swatch(t: &str) -> Option<smooth_core::color::Color> {
    t.starts_with('#').then(|| smooth_core::color::Color::parse(t)).flatten()
}

/// The colours of the glass. The bar may be all but clear; what there is to read in panels has to stand out.
pub fn tint(st: &State, w: &What) -> (Color, Color) {
    match w {
        What::Island(_) => st.pal.tint,
        _ => st.pal.panel,
    }
}

/// Corner radius of the glass.
pub fn radius(w: &What, h: f32) -> f32 {
    match w {
        What::Island(_) => (h / 2.0).min(24.0),
        What::Menu(_) => 18.0,
        What::Carried(_) => 15.0,
        What::Tip(_) => 11.0,
        What::Widget(_) | What::System(_) | What::Weather | What::Windows(_) | What::Av(_) => 24.0,
        _ => 28.0,
    }
}

pub fn draw(ui: &mut Ui, w: &What) {
    match w {
        What::Island(i) => bar::draw(ui, *i),
        What::Home => home::draw(ui),
        What::Start => start::draw(ui),
        What::Code => bar::code(ui),
        What::Clips => clips::draw(ui),
        What::Shot => clips::shot(ui),
        What::Update => update::draw(ui),
        What::Switcher => switcher::draw(ui),
        What::Quick(q) => quick::draw(ui, *q),
        What::Av(p) => av::draw(ui, *p),
        What::Widget(smooth_core::config::Island::Wellness) => wellness::draw(ui),
        What::Widget(smooth_core::config::Island::Events) => events::draw(ui),
        What::Widget(smooth_core::config::Island::Journal) => journal::draw(ui),
        What::Widget(smooth_core::config::Island::Calm) => calm::draw(ui),
        What::Widget(smooth_core::config::Island::Language) => tongue::draw(ui),
        What::Widget(smooth_core::config::Island::Bookmarks) => bookmarks::draw(ui),
        What::Widget(smooth_core::config::Island::Gifs) => gifs::draw(ui),
        What::Widget(smooth_core::config::Island::Randomizer) => random::draw(ui),
        What::Widget(smooth_core::config::Island::Pet) => pet::draw(ui),
        What::Widget(i) if i.service() => services::draw(ui, *i),
        What::Widget(_) | What::System(_) | What::Weather | What::Windows(_) | What::Carried(_) => widgets::draw(ui, w),
        What::Menu(m) => menu::draw(ui, m),
        What::Tip(t) => {
            let mut a = ui.p.area();
            if let Some(c) = swatch(t) {
                a.cut_left(9.0);
                ui.p.fill(a.cut_left(16.0).center(16.0, 16.0), 5.0, c);
            }
            ui.center(t, a.inset(6.0, 0.0), 12.5, 400, ui.c.text)
        }
        What::Settings(p) => settings::draw(ui, *p),
        What::Welcome(n) => welcome::draw(ui, *n),
    }
}

/// The scrolled part, if `draw` declared one. The area is as wide as the window onto it.
pub fn body(ui: &mut Ui, w: &What) {
    match w {
        What::Home => home::body(ui),
        What::Start => start::body(ui),
        What::Clips => clips::body(ui),
        What::Quick(q) => quick::body(ui, *q),
        What::Av(p) => av::body(ui, *p),
        What::Widget(smooth_core::config::Island::Wellness) => wellness::body(ui),
        What::Widget(smooth_core::config::Island::Events) => events::body(ui),
        What::Widget(smooth_core::config::Island::Journal) => journal::body(ui),
        What::Widget(smooth_core::config::Island::Calm) => calm::body(ui),
        What::Widget(smooth_core::config::Island::Language) => tongue::body(ui),
        What::Widget(smooth_core::config::Island::Bookmarks) => bookmarks::body(ui),
        What::Widget(smooth_core::config::Island::Gifs) => gifs::body(ui),
        What::Widget(smooth_core::config::Island::Randomizer) => random::body(ui),
        What::Widget(i) if i.service() => services::body(ui, *i),
        What::Settings(p) => settings::body(ui, *p),
        What::Update => update::body(ui),
        What::Widget(_) | What::System(_) | What::Weather | What::Windows(_) => widgets::body(ui, w),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Pictures arrive later than the panel. Whoever shows one has to be painted again then.
    #[test]
    fn cards_are_painted_as_soon_as_they_are_there() {
        use smooth_core::config::Island as I;
        for i in [I::Journal, I::Randomizer] {
            assert!(topics(&What::Widget(i)) & topic::ICONS != 0, "{i:?}");
        }
    }
    #[test]
    fn only_the_list_changes_under_the_same_chrome() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false };
        let mut st = State::new(Default::default(), look);
        let home = key(&st, &What::Home);
        st.tab = Tab::Todo;
        let todo = key(&st, &What::Home);
        assert_eq!(change(&home, &todo), Change::Content);
        st.month = true;
        assert_eq!(change(&todo, &key(&st, &What::Home)), Change::InPlace);
        assert_eq!(change(&key(&st, &What::Settings(Page::General)), &key(&st, &What::Settings(Page::Look))), Change::Content);
        let clips = key(&st, &What::Clips);
        st.sort = smooth_core::stash::Sort::Pictures;
        assert_eq!(change(&clips, &key(&st, &What::Clips)), Change::Content);
        assert_eq!(change(&key(&st, &What::Quick(Quick::Main)), &key(&st, &What::Quick(Quick::Wifi))), Change::Page);
        assert_eq!(change(&key(&st, &What::Welcome(0)), &key(&st, &What::Welcome(1))), Change::Page);
        assert_eq!(change(&home, &key(&st, &What::Settings(Page::General))), Change::Page);
    }
}
