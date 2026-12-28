//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::chance::RandomCfg;
use crate::color::Color;
use crate::feeds::Town;
use crate::pet::PetCfg;
use crate::services::{Camera, Channel};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Lang { Auto, En, Pl });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    /// The load of the computer, all in one. What of it: `Bar::metrics`.
    System,
    /// Sound, microphone, camera and screens.
    Av,
    /// Sitting, water, videos and other things to be reminded of.
    Wellness,
    /// What comes round after days, weeks or months.
    Events,
    /// A page for every day.
    Journal,
    /// A sentence in the language one learns.
    Language,
    /// Calming sounds.
    Calm,
    /// Links saved in the browsers.
    Bookmarks,
    /// A wheel, dice, a coin, cards and passwords.
    Randomizer,
    /// Somebody to look after.
    Pet,
    /// Pages with cameras.
    Cameras,
    /// Who is live.
    Twitch,
    /// New videos, and who is live there.
    Youtube,
    Vpn,
    /// Containers.
    Docker,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    /// A link to what starts with Windows.
    Startup,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::System,
        Island::Av,
        Island::Wellness,
        Island::Events,
        Island::Journal,
        Island::Language,
        Island::Calm,
        Island::Bookmarks,
        Island::Randomizer,
        Island::Pet,
        Island::Cameras,
        Island::Twitch,
        Island::Youtube,
        Island::Vpn,
        Island::Docker,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Startup,
    ];
    /// Those that depend on a service. They have a page of their own in the settings.
    pub const SERVICES: [Island; 5] = [Island::Cameras, Island::Twitch, Island::Youtube, Island::Vpn, Island::Docker];
    pub fn service(self) -> bool {
        Island::SERVICES.contains(&self)
    }
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

/// Where the row of islands stands along its edge of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Left,
    #[default]
    Center,
    Right,
}
impl Side {
    /// The share of the free room that is on its left.
    pub fn share(self) -> f32 {
        match self {
            Side::Left => 0.0,
            Side::Center => 0.5,
            Side::Right => 1.0,
        }
    }
}

/// How much an island says: only its icon, a few words too, or all there is room for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum View {
    Minimal,
    #[default]
    Standard,
    Expanded,
}

/// One part of the audio and video island.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Av {
    Output,
    Input,
    Camera,
    Screens,
}
impl Av {
    pub const ALL: [Av; 4] = [Av::Output, Av::Input, Av::Camera, Av::Screens];
}

/// One part of the island with the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StatusPart {
    Weather,
    Quick,
    Clock,
}
impl StatusPart {
    pub const ALL: [StatusPart; 3] = [StatusPart::Weather, StatusPart::Quick, StatusPart::Clock];
}

/// What stands above an entry of the journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Psyche {
    Word,
    Tarot,
    Sun,
    Moon,
}
impl Psyche {
    pub const ALL: [Psyche; 4] = [Psyche::Word, Psyche::Tarot, Psyche::Sun, Psyche::Moon];
}

/// Swap one of a list with its neighbour, if there is one on that side.
pub fn shift<T: PartialEq>(v: &mut [T], x: &T, earlier: bool) {
    let Some(i) = v.iter().position(|y| y == x) else { return };
    let to = if earlier { i.checked_sub(1) } else { Some(i + 1).filter(|n| *n < v.len()) };
    if let Some(n) = to {
        v.swap(i, n);
    }
}
fn flip_in<T: PartialEq>(v: &mut Vec<T>, x: T) {
    match v.iter().position(|y| *y == x) {
        Some(i) => drop(v.remove(i)),
        None => v.push(x),
    }
}
fn once<T: Copy + Eq + std::hash::Hash>(v: &mut Vec<T>) {
    let mut seen = std::collections::HashSet::new();
    v.retain(|x| seen.insert(*x));
}

/// One part of the system island.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Metric {
    Cpu,
    Memory,
    Disk,
    Network,
}
impl Metric {
    pub const ALL: [Metric; 4] = [Metric::Cpu, Metric::Memory, Metric::Disk, Metric::Network];
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub journal: JournalCfg,
    pub language: LanguageCfg,
    pub calm: CalmCfg,
    pub randomizer: RandomCfg,
    pub pet: PetCfg,
    pub services: ServicesCfg,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServicesCfg {
    /// The id of the program the user registered with Twitch. It is no secret.
    pub twitch_id: String,
    pub twitch_tell: bool,
    pub youtube_tell: bool,
    pub shorts: bool,
    /// The window with a camera stays above the others.
    pub camera_on_top: bool,
    /// Its size; 0 until it was changed.
    pub camera_size: (i32, i32),
    /// The one shown last.
    pub camera: usize,
    pub youtube: Vec<Channel>,
    pub cameras: Vec<Camera>,
}
impl Default for ServicesCfg {
    fn default() -> Self {
        Self { twitch_id: String::new(), twitch_tell: true, youtube_tell: true, shorts: true, camera_on_top: true, camera_size: (0, 0), camera: 0, youtube: vec![], cameras: vec![Camera::ring()] }
    }
}
/// More would take too long to ask.
pub const MOST_CHANNELS: usize = 200;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LanguageCfg {
    /// Its code; empty until one is chosen.
    pub learn: String,
    /// Minutes until the next sentence.
    pub every: i64,
    pub meaning: bool,
    /// Read new sentences aloud, without being asked.
    pub aloud: bool,
}
impl Default for LanguageCfg {
    fn default() -> Self {
        Self { learn: String::new(), every: 30, meaning: true, aloud: false }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalmCfg {
    /// The last one, as `calm::Sound` writes it.
    pub sound: String,
    pub volume: f32,
    /// 0 plays until it is stopped.
    pub minutes: i64,
}
impl Default for CalmCfg {
    fn default() -> Self {
        Self { sound: "ocean".into(), volume: 0.45, minutes: 10 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct JournalCfg {
    /// What stands above the entry.
    pub word: bool,
    pub sun: bool,
    pub moon: bool,
    pub tarot: bool,
    /// All four of them, the first on top.
    pub order: Vec<Psyche>,
    /// Write down what is said in voice notes.
    pub transcribe: bool,
    /// Empty for the usual one.
    pub folder: String,
    /// Where the user's own cards are; empty for the usual place.
    pub deck: String,
}
impl Default for JournalCfg {
    fn default() -> Self {
        Self { word: true, sun: true, moon: true, tarot: true, order: Psyche::ALL.to_vec(), transcribe: true, folder: String::new(), deck: String::new() }
    }
}
impl JournalCfg {
    fn part(&mut self, p: Psyche) -> &mut bool {
        match p {
            Psyche::Word => &mut self.word,
            Psyche::Tarot => &mut self.tarot,
            Psyche::Sun => &mut self.sun,
            Psyche::Moon => &mut self.moon,
        }
    }
    pub fn flip(&mut self, p: Psyche) {
        *self.part(p) ^= true;
    }
    pub fn has(&self, p: Psyche) -> bool {
        match p {
            Psyche::Word => self.word,
            Psyche::Tarot => self.tarot,
            Psyche::Sun => self.sun,
            Psyche::Moon => self.moon,
        }
    }
    /// What is to be seen, in its order.
    pub fn parts(&self) -> impl Iterator<Item = Psyche> + '_ {
        self.order.iter().copied().filter(|p| self.has(*p))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Lang,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub align: Side,
    pub order: Vec<Island>,
    /// What the system island shows, from left to right.
    pub metrics: Vec<Metric>,
    /// The same of the audio and video island, and of the one with the clock.
    pub av: Vec<Av>,
    pub status: Vec<StatusPart>,
    /// How much each island says. Those that are not in here say the usual.
    pub views: BTreeMap<Island, View>,
    pub all_screens: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    pub magnify: bool,
    pub labels: bool,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    /// Show pinned apps only while they are open.
    pub fold_pins: bool,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// The link to the startup apps was put on the bar once. Whoever takes it off does not get it back.
    pub startup_offered: bool,
    /// The same of the audio and video island.
    pub av_offered: bool,
    pub wellness_offered: bool,
    pub events_offered: bool,
    pub journal_offered: bool,
    pub language_offered: bool,
    pub calm_offered: bool,
    pub bookmarks_offered: bool,
    pub randomizer_offered: bool,
    pub pet_offered: bool,
    /// All four of them.
    pub services_offered: bool,
    pub docker_offered: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Lang::Auto,
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            align: Side::Center,
            order: vec![System, Av, Startup, Wellness, Events, Journal, Language, Calm, Bookmarks, Randomizer, Pet, Status, Pill, Apps, Ai],
            metrics: vec![Metric::Cpu, Metric::Memory, Metric::Disk],
            av: self::Av::ALL.to_vec(),
            status: StatusPart::ALL.to_vec(),
            views: BTreeMap::new(),
            all_screens: true,
            hide: Hide::Never,
            reserve_space: true,
            magnify: true,
            labels: true,
            pins: None,
            hidden_apps: vec![],
            fold_pins: true,
            icons: BTreeMap::new(),
            start_pins: None,
            startup_offered: true,
            av_offered: true,
            wellness_offered: true,
            events_offered: true,
            journal_offered: true,
            language_offered: true,
            calm_offered: true,
            bookmarks_offered: true,
            randomizer_offered: true,
            pet_offered: true,
            services_offered: true,
            docker_offered: true,
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Bar {
    /// Switch an island on or off.
    pub fn flip(&mut self, i: Island) {
        if self.order.contains(&i) {
            self.order.retain(|x| *x != i);
            return;
        }
        self.order.push(i);
        if i == Island::System && self.metrics.is_empty() {
            self.metrics = Bar::default().metrics;
        }
        if i == Island::Av && self.av.is_empty() {
            self.av = Av::ALL.to_vec();
        }
    }
    pub fn view(&self, i: Island) -> View {
        self.views.get(&i).copied().unwrap_or_default()
    }
    pub fn set_view(&mut self, i: Island, v: View) {
        if v == View::default() {
            self.views.remove(&i);
        } else {
            self.views.insert(i, v);
        }
    }
    /// Show or hide a part of the audio and video island. Without any there is no island either.
    pub fn flip_av(&mut self, p: Av) {
        flip_in(&mut self.av, p);
        if self.av.is_empty() {
            self.order.retain(|x| *x != Island::Av);
        }
    }
    /// The same of the island with the clock, which has to stay: its last part does too.
    pub fn flip_status(&mut self, p: StatusPart) {
        if self.status != [p] {
            flip_in(&mut self.status, p);
        }
    }
    /// Show or hide a part of the system island. Without any there is no island either.
    pub fn flip_metric(&mut self, m: Metric) {
        if self.metrics.contains(&m) {
            self.metrics.retain(|x| *x != m);
        } else {
            self.metrics.push(m);
        }
        if self.metrics.is_empty() {
            self.order.retain(|x| *x != Island::System);
        }
    }
}
/// The processor, memory, disks and network used to be islands of their own. They become one, where the first of
/// them was, and it shows what was on the bar, in the same order.
fn join_metrics(t: &mut toml::Table) {
    let Some(bar) = t.get_mut("bar").and_then(|b| b.as_table_mut()) else { return };
    let Some(order) = bar.get_mut("order").and_then(|o| o.as_array_mut()) else { return };
    let old = |v: &toml::Value| v.as_str().is_some_and(|s| ["cpu", "memory", "disk", "network"].contains(&s));
    let Some(at) = order.iter().position(old) else { return };
    let found: Vec<_> = order.iter().filter(|v| old(v)).cloned().collect();
    order.retain(|v| !old(v));
    if !order.iter().any(|v| v.as_str() == Some("system")) {
        order.insert(at, "system".into());
    }
    bar.entry("metrics").or_insert(found.into());
}

impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(mut t) = text.parse::<toml::Table>() else { return Config::default() };
        join_metrics(&mut t);
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            journal: section(&t, "journal"),
            language: section(&t, "language"),
            calm: section(&t, "calm"),
            randomizer: section(&t, "randomizer"),
            pet: section(&t, "pet"),
            services: section(&t, "services"),
        };
        c.repair();
        // An arrangement from before there were such islands.
        let bar = t.get("bar").and_then(|b| b.as_table());
        for (island, offered) in [
            (Island::Startup, "startup_offered"),
            (Island::Av, "av_offered"),
            (Island::Wellness, "wellness_offered"),
            (Island::Events, "events_offered"),
            (Island::Journal, "journal_offered"),
            (Island::Language, "language_offered"),
            (Island::Calm, "calm_offered"),
            (Island::Bookmarks, "bookmarks_offered"),
            (Island::Randomizer, "randomizer_offered"),
            (Island::Pet, "pet_offered"),
            (Island::Cameras, "services_offered"),
            (Island::Twitch, "services_offered"),
            (Island::Youtube, "services_offered"),
            (Island::Vpn, "services_offered"),
            (Island::Docker, "docker_offered"),
        ] {
            if bar.is_some_and(|b| b.contains_key("order") && !b.contains_key(offered)) && !c.bar.order.contains(&island) {
                let at = c.bar.order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
                c.bar.order.insert(at, island);
            }
        }
        c
    }
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        once(&mut self.bar.metrics);
        once(&mut self.bar.av);
        once(&mut self.bar.status);
        if self.bar.av.is_empty() {
            self.bar.order.retain(|i| *i != Island::Av);
        }
        if self.bar.status.is_empty() {
            self.bar.status = StatusPart::ALL.to_vec();
        }
        self.randomizer.repair();
        // Those that are missing go last.
        self.journal.order.extend(Psyche::ALL);
        once(&mut self.journal.order);
        if self.bar.metrics.is_empty() {
            self.bar.order.retain(|i| *i != Island::System);
        }
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        if !self.look.accent.is_empty() && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.language.every = self.language.every.clamp(1, 1440);
        self.calm.minutes = self.calm.minutes.clamp(0, 24 * 60);
        self.calm.volume = if self.calm.volume.is_finite() { self.calm.volume.clamp(0.0, 1.0) } else { 0.45 };
        let s = &mut self.services;
        // Those that are locked are looked at once they are open.
        s.cameras.retain(|c| c.url.starts_with("locked:") || crate::services::may_show(&c.url));
        s.camera = s.camera.min(s.cameras.len().saturating_sub(1));
        let mut seen = std::collections::HashSet::new();
        s.youtube.retain(|c| seen.insert(c.id.clone()));
        s.youtube.truncate(MOST_CHANNELS);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn new_islands_are_offered_once() {
        let mut c = Config::parse("[bar]\norder = [\"cpu\", \"pill\", \"apps\", \"status\"]\n");
        assert_eq!(
            c.bar.order,
            [
                Island::System,
                Island::Startup,
                Island::Av,
                Island::Wellness,
                Island::Events,
                Island::Journal,
                Island::Language,
                Island::Calm,
                Island::Bookmarks,
                Island::Randomizer,
                Island::Pet,
                Island::Cameras,
                Island::Twitch,
                Island::Youtube,
                Island::Vpn,
                Island::Docker,
                Island::Pill,
                Island::Apps,
                Island::Status
            ]
        );
        c.bar.order.retain(|i| {
            !matches!(i, Island::Startup | Island::Av | Island::Wellness | Island::Events | Island::Journal | Island::Language | Island::Calm | Island::Bookmarks | Island::Randomizer | Island::Pet)
                && !i.service()
        });
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c, "taken off, it stays off");
    }
    #[test]
    fn the_islands_of_the_computer_become_one() {
        use Metric::*;
        let c = Config::parse("[bar]\norder = [\"github\", \"network\", \"cpu\", \"pill\", \"cpu\", \"apps\", \"memory\", \"status\"]\nstartup_offered = true\nav_offered = true\nwellness_offered = true\nevents_offered = true\njournal_offered = true\nlanguage_offered = true\ncalm_offered = true\nbookmarks_offered = true\nrandomizer_offered = true\nservices_offered = true\npet_offered = true\ndocker_offered = true\n");
        assert_eq!(c.bar.order, [Island::Github, Island::System, Island::Pill, Island::Apps, Island::Status]);
        assert_eq!(c.bar.metrics, [Network, Cpu, Memory]);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c, "once is enough");
        let c = Config::parse("[bar]\norder = [\"pill\", \"apps\", \"status\"]\nstartup_offered = true\nav_offered = true\nwellness_offered = true\nevents_offered = true\njournal_offered = true\nlanguage_offered = true\ncalm_offered = true\nbookmarks_offered = true\nrandomizer_offered = true\nservices_offered = true\npet_offered = true\ndocker_offered = true\n");
        assert!(!c.bar.order.contains(&Island::System), "whoever had none gets none");
    }
    #[test]
    fn the_system_island_goes_with_its_last_part() {
        let mut b = Bar { metrics: vec![Metric::Disk], ..Bar::default() };
        b.flip_metric(Metric::Cpu);
        assert_eq!(b.metrics, [Metric::Disk, Metric::Cpu]);
        b.flip_metric(Metric::Disk);
        assert!(b.order.contains(&Island::System));
        b.flip_metric(Metric::Cpu);
        assert!(!b.order.contains(&Island::System));
        b.flip(Island::System);
        assert!(b.order.contains(&Island::System) && !b.metrics.is_empty());
        let c = Config::parse("[bar]\norder = [\"system\", \"pill\"]\nmetrics = []\n");
        assert!(!c.bar.order.contains(&Island::System));
    }
    #[test]
    fn parts_and_views_are_kept_and_made_good() {
        let mut c = Config::default();
        c.bar.set_view(Island::System, View::Minimal);
        c.bar.set_view(Island::ScreenTime, View::Expanded);
        c.bar.set_view(Island::Av, View::Standard);
        assert_eq!(c.bar.views.len(), 2, "the usual need not be written down");
        shift(&mut c.bar.av, &Av::Camera, true);
        shift(&mut c.bar.av, &Av::Output, true);
        assert_eq!(c.bar.av, [Av::Output, Av::Camera, Av::Input, Av::Screens]);
        let back = Config::parse(&toml::to_string(&c).unwrap());
        assert_eq!(back.bar, c.bar);
        assert_eq!((back.bar.view(Island::ScreenTime), back.bar.view(Island::Pill)), (View::Expanded, View::Standard));

        let mut c = Config::parse("[bar]\nav = [\"camera\", \"camera\"]\nstatus = []\n[journal]\nmoon = false\norder = [\"moon\", \"word\"]\n");
        c.repair();
        assert_eq!((c.bar.av.as_slice(), c.bar.status.len()), (&[Av::Camera][..], 3));
        assert_eq!(c.journal.order, [Psyche::Moon, Psyche::Word, Psyche::Tarot, Psyche::Sun]);
        assert_eq!(c.journal.parts().collect::<Vec<_>>(), [Psyche::Word, Psyche::Tarot, Psyche::Sun]);
    }
    #[test]
    fn the_clock_keeps_its_last_part_and_other_islands_go_with_theirs() {
        let mut b = Bar { status: vec![StatusPart::Clock], av: vec![Av::Input], order: vec![Island::Av, Island::Status], ..Bar::default() };
        b.flip_status(StatusPart::Clock);
        assert_eq!(b.status, [StatusPart::Clock]);
        b.flip_status(StatusPart::Weather);
        b.flip_status(StatusPart::Clock);
        assert_eq!(b.status, [StatusPart::Weather]);
        b.flip_av(Av::Input);
        assert_eq!(b.order, [Island::Status]);
        b.flip(Island::Av);
        assert_eq!(b.av.len(), 4);
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn services_are_kept_in_order() {
        let mut c = Config::default();
        let ch = Channel { id: "UC1".into(), name: "Ada".into() };
        (c.services.youtube, c.services.camera) = (vec![ch.clone(), ch.clone()], 7);
        c.services.cameras.push(Camera { name: "Bad".into(), url: "http://example.com".into() });
        c.repair();
        assert_eq!((c.services.youtube.len(), c.services.cameras.len(), c.services.camera), (1, 1, 0));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        assert!(!Config::default().bar.order.iter().any(|i| i.service()), "a new arrangement begins without them");
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
    }
}
