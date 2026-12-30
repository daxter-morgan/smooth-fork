//! Everything the interface can show, and everything it can ask for.
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Phase};
use smooth_core::calm::Sound;
use smooth_core::chance::Way;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, Config, Island, Metric, View};
use smooth_core::date::Date;
use smooth_core::due::{Due, Every, Unit};
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::ics::Event;
use smooth_core::journal::Entry;
use smooth_core::notice::{Notice, Rule};
use smooth_core::release::{Release, Version};
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::Plan;
use smooth_core::wellness::Wellness;
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    /// The panel of the system island, at one of its parts.
    System(Metric),
    /// The panel of the audio and video island, at one of its parts.
    Av(Av),
    Weather,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    Settings(Page),
    Welcome(u8),
}

pub use smooth_core::config::Av;

/// What to do with a check of the wellness island.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Done,
    Flip,
    /// Less often, or more often.
    Step(bool),
    /// Earlier among them, or later.
    Move(bool),
    Delete,
}
/// What to do with the journal. Numbers are those of voice notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Diary {
    Day(Date),
    /// Begin or end a voice note.
    Record,
    Play(usize),
    /// Try again to turn it into text.
    Write(usize),
    Delete(usize),
    Folder,
    /// Open the folder with the cards.
    Deck,
    /// Fetch Whisper, or remove it.
    Whisper(bool),
}
/// What to do on the meditation island.
#[derive(Clone, Debug, PartialEq)]
pub enum Calming {
    Play(Sound),
    /// Stop, or play the last one again.
    Toggle,
    Minutes(i64),
    Folder,
}
/// And on the language island.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lesson {
    Learn(&'static str),
    Step(i64),
    /// Read it aloud, slowly or not.
    Say(bool),
}
#[derive(Default)]
pub struct Calm {
    pub on: Option<Sound>,
    pub until: Option<Instant>,
    /// Those in the folder.
    pub files: Vec<String>,
    pub failed: bool,
}
#[derive(Default)]
pub struct Tongue {
    /// Languages Windows has a voice for.
    pub voices: Vec<String>,
    /// How many sentences the user has gone on by hand.
    pub step: i64,
    /// The turn it was a minute ago.
    pub last: Option<i64>,
}
/// What to do on the randomizer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Random {
    Show(Way),
    Spin,
    /// Put what was typed on the wheel.
    Add,
    Remove(usize),
    Clear,
    Dice(i8),
    Sides(u8),
    Roll,
    Toss,
    Pull,
    /// How many cards at once.
    Cards(u8),
    Reading(smooth_core::chance::Reading),
    /// An empty canvas again.
    Wipe,
    /// Another password.
    New,
    Copy,
    Flip(Part),
}
/// What a password may be made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Capitals,
    Digits,
    Symbols,
    Clear,
}
#[derive(Default)]
pub struct Chance {
    /// Since when something moves, and for how long it will.
    pub began: Option<(Instant, Duration)>,
    /// For what flickers by on the way.
    pub seed: u32,
    /// The wheel turns, or has turned, from here to there, in degrees.
    pub from: f32,
    pub to: f32,
    /// Known before the wheel stops. Whoever shows it has to wait for that.
    pub won: Option<usize>,
    pub dice: Vec<u8>,
    /// Heads. And whether it was before.
    pub coin: Option<bool>,
    pub was: bool,
    pub cards: Vec<Card>,
    /// The drawing that chooses them, and when it was begun.
    pub ink: smooth_core::ink::Ink,
    pub inked: Option<Instant>,
    /// Which of all possible orders of cards it was.
    pub order: (u64, u64),
    /// Only here, and only while the panel is open.
    pub password: String,
    pub copied: bool,
}
impl Chance {
    /// How long it has been moving. Everything is over after a very long time.
    pub fn secs(&self) -> f32 {
        self.began.map_or(1e3, |b| b.0.elapsed().as_secs_f32())
    }
    pub fn forget(&mut self) {
        self.password.clear();
        self.copied = false;
        self.wipe();
    }
    pub fn wipe(&mut self) {
        self.cards.clear();
        (self.ink, self.inked) = (Default::default(), None);
    }
}
/// What to do with a container of islands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxDo {
    /// Open or shut it.
    Toggle(u16),
    /// If not all of them fit: go on with this one.
    Page(u16, usize),
    New,
    /// In the settings: choose what is in it, or be done with that.
    Edit(u16),
    Remove(u16),
}
/// What to do with the pet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PetDo {
    /// Go to it, or look at its shadow if it has not been bought.
    Choose(smooth_core::pet::Kind),
    Buy(smooth_core::pet::Kind),
    /// Into the stable. The first click only asks.
    Stable(smooth_core::pet::Kind),
    /// Out of it again.
    Fetch(smooth_core::pet::Kind),
    Earn,
    /// The dish in this place of its menu.
    Feed(usize),
    Play,
    /// In a game: now!
    Press,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Idle,
    Eat(usize),
    /// Shakes its head.
    Shake,
    Joy,
}
/// What flies up: coins that were earned, or a heart, from this far across the pet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pop {
    Coins(u64),
    Heart(f32),
}
pub struct Play {
    pub game: smooth_core::pet::Game,
    pub began: Instant,
    /// The last click, in seconds since then, and whether it was right.
    pub pressed: Option<(f32, bool)>,
    /// When the pony frightens somebody, and whether it has begun.
    pub scare: Option<(Instant, bool)>,
}
/// The pet as it is now. Only `home` is kept.
pub struct Pet {
    pub home: smooth_core::pet::Home,
    /// One that is not out and is being looked at.
    pub view: Option<smooth_core::pet::Kind>,
    /// Whether the stable has been clicked once.
    pub sure: bool,
    /// Its clock: everything that moves by itself goes by it.
    pub born: Instant,
    pub doing: (Doing, Instant),
    pub game: Option<Play>,
    pub pops: Vec<(Instant, Pop)>,
    /// What it says, and until when.
    pub says: Option<(String, Instant)>,
    /// Since when it has been moving on the bar.
    pub lively: Option<Instant>,
    /// Where the hand is that rubs it, when it last moved, and how far it went since the last heart.
    pub hand: Option<f32>,
    /// Where the pointer is on the panel while it is over the pet; a hand is painted there.
    pub paw: Option<(f32, f32)>,
    /// It does not stroll away from under a hand: since when it has been waiting, and for how long before that.
    pub still: Option<Instant>,
    pub waited: std::time::Duration,
    pub stroked: Option<Instant>,
    pub far: f32,
    /// When it last spoke, and for how many seconds it keeps quiet if nothing is wrong.
    pub spoke: Instant,
    pub patience: u64,
    /// Whether it has said anything since the start.
    pub greeted: bool,
    /// The next line, when all of them are tried one after the other.
    pub line: usize,
    /// Whether the fright has been tried.
    pub scared: bool,
}
impl Default for Pet {
    fn default() -> Self {
        let now = Instant::now();
        Pet {
            home: Default::default(),
            view: None,
            sure: false,
            born: now,
            doing: (Doing::Idle, now),
            game: None,
            pops: vec![],
            says: None,
            lively: None,
            hand: None,
            paw: None,
            still: None,
            waited: Default::default(),
            stroked: None,
            far: 0.0,
            spoke: now,
            patience: 180,
            greeted: false,
            line: 0,
            scared: false,
        }
    }
}
impl Pet {
    /// Since when it has been frightening somebody, in seconds.
    pub fn frightens(&self) -> Option<f32> {
        self.game.as_ref()?.scare.filter(|s| s.1).map(|s| s.0.elapsed().as_secs_f32())
    }
    /// The eyes of the pony after the phone or the pen.
    pub fn red_eyes(&self) -> bool {
        self.home.who == smooth_core::pet::Kind::Pony && matches!(self.doing.0, Doing::Eat(1 | 2)) && self.doing.1.elapsed().as_secs_f32() < 12.0
    }
    /// The one the panel is about.
    pub fn shown(&self) -> smooth_core::pet::Kind {
        self.view.unwrap_or(self.home.who)
    }
    /// Seconds of its stroll. They stand still under a hand.
    pub fn strolled(&self) -> f32 {
        self.still.unwrap_or_else(Instant::now).saturating_duration_since(self.born).saturating_sub(self.waited).as_secs_f32()
    }
}
/// How to move among the bookmarks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marking {
    Into(usize),
    Back,
}
#[derive(Default)]
pub struct Marks {
    pub all: Vec<smooth_core::bookmarks::Source>,
    /// The browser, then the folders in it. Empty is the list of browsers.
    pub path: Vec<usize>,
    /// They have been looked for.
    pub ready: bool,
}
/// What to do with GIFs: those that were found by their place, those on the screen by their number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GifDo {
    Source(smooth_core::gifs::Source),
    Kind(smooth_core::gifs::Kind),
    /// The next page, or the one before.
    Page(bool),
    Copy(usize),
    Link(usize),
    Show(usize),
    /// Let it be moved, or fix it.
    Move(u32),
    Fade(u32),
    Hide(u32),
}
/// The frames of a preview, each with its time in milliseconds.
pub type Film = Vec<(Rc<Bitmap>, u32)>;
#[derive(Default)]
pub struct Gifs {
    pub keys: smooth_core::gifs::Keys,
    pub found: Vec<smooth_core::gifs::Gif>,
    /// By address. An empty one could not be fetched.
    pub pics: std::collections::HashMap<String, Film>,
    pub page: u32,
    pub more: bool,
    pub busy: bool,
    /// What went wrong, in the words of the service if it had any.
    pub error: Option<String>,
    /// The number of the search, and what it was for.
    pub turn: u64,
    pub asked: Option<String>,
    /// Since when the previews move.
    pub began: Option<Instant>,
    /// The one that is being fetched to be copied or shown.
    pub getting: Option<usize>,
    /// Those that stand on the screen, those of them that are there already, and those that can be moved.
    pub out: Vec<smooth_core::gifs::Floating>,
    pub up: HashSet<u32>,
    pub moving: HashSet<u32>,
    pub tries: u32,
}
/// What to do with a service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Serve {
    /// Connect with Twitch, or leave it.
    Join,
    Leave,
    /// Switch the VPN on or off.
    Vpn,
    VpnWindow,
    /// Show this camera, or close it.
    Camera(usize),
    /// Start or stop the container with this key.
    Dock(u64, smooth_core::docker::Order),
    /// Start Docker Desktop, or show its window.
    DockerWindow,
}
/// Docker and its containers.
#[derive(Default)]
pub struct Docker {
    pub engine: smooth_core::docker::Engine,
    /// Those that are being started or stopped.
    pub busy: std::collections::HashSet<String>,
    /// What went wrong last.
    pub error: String,
    /// Stopping this one deletes it. It takes a second click.
    pub sure: Option<String>,
    /// Since when it has been starting.
    pub waking: Option<std::time::Instant>,
}
/// How far one has come with an account.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Door {
    #[default]
    Out,
    Knocking,
    /// The code to be confirmed, and where.
    Code(String, String),
    /// By this name.
    In(String),
    /// Why not.
    Shut(String),
}
#[derive(Default)]
pub struct Twitch {
    pub door: Door,
    pub live: Vec<smooth_core::services::Stream>,
    /// There was no answer the last time.
    pub silent: bool,
}
/// What to do with something that comes round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DueDo {
    Done,
    Flip,
    Delete,
    /// Show how it is set up, or hide that.
    Open,
    Repeat(Option<Every>),
    Shift(i64),
    Ahead(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Wifi,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    StartApp(String),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    Power,
    Stash(u64),
    /// A program that may have nothing but its icon in the notification area.
    Tray(u32),
    /// A program by its file, from the lists of what takes the most.
    Program(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    Islands,
    Home,
    Search,
    Alerts,
    Keys,
    Ai,
    Feeds,
    Services,
    Privacy,
    About,
}
impl Page {
    pub const ALL: [Page; 13] =
        [Page::General, Page::Look, Page::Bar, Page::Islands, Page::Home, Page::Search, Page::Alerts, Page::Keys, Page::Ai, Page::Feeds, Page::Services, Page::Privacy, Page::About];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    Filter,
    /// The search in what was copied.
    Clips,
    /// A new check of the wellness island.
    Check,
    /// Something new that comes round.
    Due,
    /// The page of the journal, and what was said in one of its voice notes.
    Journal,
    Voice(usize),
    /// Where the journal is kept.
    Folder,
    /// Where the cards are.
    Deck,
    /// How the time is written.
    Format,
    /// The search in the bookmarks.
    Marks,
    /// The search for GIFs, and the key of a service that finds them.
    Gif,
    GifKey(smooth_core::gifs::Source),
    /// Something for the wheel.
    Choice,
    /// The id of a program at Twitch.
    TwitchId,
    /// A channel on YouTube.
    Channel,
    CameraPage,
    /// The name of a container.
    Box(u16),
}
impl Field {
    /// Has room for more than one line.
    pub fn page(self) -> bool {
        matches!(self, Field::Journal | Field::Voice(_))
    }
}

/// Whether voice notes can be written down by Whisper.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Ear {
    #[default]
    Missing,
    /// How much of it is here, 0–1.
    Fetching(f32),
    Failed,
    Ready,
}
/// The day of the journal that is open.
#[derive(Default)]
pub struct Journal {
    pub day: Date,
    pub entry: Entry,
    /// Its file as it was read or written last.
    pub seen: Option<String>,
    pub unsaved: bool,
    /// It cannot be read, so it is not to be written either.
    pub shut: bool,
    pub error: Option<String>,
    /// Since when, and how loud it is.
    pub recording: Option<(Instant, f32)>,
    /// Recordings that are being written down.
    pub busy: Vec<String>,
    /// Those nothing came of, and why.
    pub silent: Vec<(String, String)>,
    pub playing: Option<(String, Instant)>,
    pub ear: Ear,
    /// The card of this day, if there is one.
    pub card: Option<Card>,
    /// The one of today, for the bar, and the day that was.
    pub daily: Option<Card>,
    pub daily_on: Option<Date>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// Its picture, for `State::icon`.
    pub key: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    /// How loud the microphone is.
    Input,
    /// Of the calming sounds.
    Calm,
    /// Of the password.
    Length,
    /// The hand on the pet.
    Rub,
    /// The pen on the canvas that chooses the cards.
    Ink,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    /// How loud messages are.
    Chime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    Launch(String),
    Admin(String),
    NewWindow(String),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    /// Close the windows of a program, given by its file.
    QuitProgram(String),
    /// End all processes of it.
    EndProgram(String),
    Window(isize),
    CloseWindow(isize),
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    Tab(Tab),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    NotesClear,
    CopyCode,
    /// Copy the time as this view shows it.
    CopyTime(View),
    Day(Date),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    Bluetooth(bool),
    Connect(String, bool),
    Disconnect,
    Output(String),
    Input(String),
    MuteInputs(bool),
    /// Switch the microphones off for every program, or on again.
    BlockInputs(bool),
    Format(os::audio::Format),
    /// Show the pinned apps, or only those that are open.
    FoldPins,
    /// Show and play what a message is like.
    TryAlert,
    Box(BoxDo),
    /// Turn the cameras on or off.
    Camera(bool),
    Layout(os::display::Layout),
    Rate(String, u32),
    KeepRate(bool),
    Check(usize, Do),
    /// Whether the user stands now.
    Stand(bool),
    Due(usize, DueDo),
    Journal(Diary),
    Calm(Calming),
    Lesson(Lesson),
    Serve(Serve),
    Marks(Marking),
    Gif(GifDo),
    Random(Random),
    Pet(PetDo),
    /// How often the next new one is to come.
    DueNew(Every),
    Mute,
    MuteApp(String, bool),
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    Autostart(bool),
    ClaudeSetup,
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    /// Show the log and the reports of crashes.
    Logs,
    Quit,
    RestartExplorer,
}
impl Act {
    /// What it is called in the report of a crash; not what it is done with.
    pub fn name(&self) -> &'static str {
        match self {
            Act::None => "None",
            Act::Open(..) => "Open",
            Act::Toggle(..) => "Toggle",
            Act::Close => "Close",
            Act::App(..) => "App",
            Act::Windows(..) => "Windows",
            Act::Launch(..) => "Launch",
            Act::Admin(..) => "Admin",
            Act::NewWindow(..) => "NewWindow",
            Act::Pin(..) => "Pin",
            Act::Unpin(..) => "Unpin",
            Act::StartPin(..) => "StartPin",
            Act::Uninstall(..) => "Uninstall",
            Act::HideApp(..) => "HideApp",
            Act::ChooseIcon(..) => "ChooseIcon",
            Act::ResetIcon(..) => "ResetIcon",
            Act::CloseApp(..) => "CloseApp",
            Act::EndTask(..) => "EndTask",
            Act::EndProcess(..) => "EndProcess",
            Act::QuitProgram(..) => "QuitProgram",
            Act::EndProgram(..) => "EndProgram",
            Act::Window(..) => "Window",
            Act::CloseWindow(..) => "CloseWindow",
            Act::Media(..) => "Media",
            Act::Timer(..) => "Timer",
            Act::Focus => "Focus",
            Act::TimerPause => "TimerPause",
            Act::TimerStop => "TimerStop",
            Act::Tab(..) => "Tab",
            Act::Paste(..) => "Paste",
            Act::StashCopy(..) => "StashCopy",
            Act::StashPin(..) => "StashPin",
            Act::StashDelete(..) => "StashDelete",
            Act::StashClear => "StashClear",
            Act::Sort(..) => "Sort",
            Act::Edit(..) => "Edit",
            Act::TodoDone(..) => "TodoDone",
            Act::TodoDelete(..) => "TodoDelete",
            Act::NoteOpen(..) => "NoteOpen",
            Act::Agent(..) => "Agent",
            Act::NoteDismiss(..) => "NoteDismiss",
            Act::NotesClear => "NotesClear",
            Act::CopyCode => "CopyCode",
            Act::CopyTime(..) => "CopyTime",
            Act::Day(..) => "Day",
            Act::Month => "Month",
            Act::EventDelete(..) => "EventDelete",
            Act::Field(..) => "Field",
            Act::Submit(..) => "Submit",
            Act::Slide(..) => "Slide",
            Act::Result(..) => "Result",
            Act::Session(..) => "Session",
            Act::Wifi(..) => "Wifi",
            Act::Bluetooth(..) => "Bluetooth",
            Act::Connect(..) => "Connect",
            Act::Disconnect => "Disconnect",
            Act::Output(..) => "Output",
            Act::Input(..) => "Input",
            Act::MuteInputs(..) => "MuteInputs",
            Act::BlockInputs(..) => "BlockInputs",
            Act::Format(..) => "Format",
            Act::FoldPins => "FoldPins",
            Act::TryAlert => "TryAlert",
            Act::Box(..) => "Box",
            Act::Camera(..) => "Camera",
            Act::Layout(..) => "Layout",
            Act::Rate(..) => "Rate",
            Act::KeepRate(..) => "KeepRate",
            Act::Check(..) => "Check",
            Act::Stand(..) => "Stand",
            Act::Due(..) => "Due",
            Act::DueNew(..) => "DueNew",
            Act::Journal(..) => "Journal",
            Act::Calm(..) => "Calm",
            Act::Lesson(..) => "Lesson",
            Act::Serve(..) => "Serve",
            Act::Marks(..) => "Marks",
            Act::Gif(..) => "Gif",
            Act::Random(..) => "Random",
            Act::Pet(..) => "Pet",
            Act::Mute => "Mute",
            Act::MuteApp(..) => "MuteApp",
            Act::Mode(..) => "Mode",
            Act::Plan(..) => "Plan",
            Act::Tray(..) => "Tray",
            Act::TrayMenu(..) => "TrayMenu",
            Act::Wallpaper(..) => "Wallpaper",
            Act::ScreenDay(..) => "ScreenDay",
            Act::Url(..) => "Url",
            Act::Reveal(..) => "Reveal",
            Act::Copy(..) => "Copy",
            Act::Town(..) => "Town",
            Act::Set(..) => "Set",
            Act::Autostart(..) => "Autostart",
            Act::ClaudeSetup => "ClaudeSetup",
            Act::LookForUpdate => "LookForUpdate",
            Act::Update => "Update",
            Act::ColorPicker => "ColorPicker",
            Act::Logs => "Logs",
            Act::Quit => "Quit",
            Act::RestartExplorer => "RestartExplorer",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
impl Toast {
    /// A word of Smooth itself, such as "Copied". It needs no card.
    pub fn is_word(&self) -> bool {
        self.note.aumid.is_empty() && self.note.app == smooth_core::APP
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    Update,
    Island(Island),
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    /// A message of another program.
    Toast,
    /// A few words of our own, in the place of what was there.
    Word,
    Shot,
    Code,
    Timer,
    Media,
    Next(usize),
    Idle,
}

pub struct State {
    pub cfg: Config,
    /// Started with `--try`: keys and taskbar stay with Windows.
    pub trial: bool,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,
    pub camera: os::camera::Camera,
    /// Windows is asking whether they may be switched.
    pub camera_asked: bool,
    pub display: os::display::Display,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    pub toast: Option<Toast>,
    /// Programs that have sent something at some time.
    pub senders: Vec<String>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    pub tray: Vec<os::tray::Icon>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub dues: Vec<Due>,
    pub due_new: Every,
    /// Which of them shows how it is set up.
    pub due_open: Option<usize>,
    pub well: Wellness,
    pub journal: Journal,
    pub calm: Calm,
    pub tongue: Tongue,
    pub marks: Marks,
    pub gifs: Gifs,
    pub chance: Chance,
    pub pet: Pet,
    /// The first island that a container shows, if it cannot show all, and the one whose content is being chosen.
    pub boxes: std::collections::HashMap<u16, usize>,
    pub box_edit: Option<u16>,
    pub twitch: Twitch,
    pub tube: smooth_core::services::Tube,
    pub tube_silent: bool,
    /// What came after this moment is marked as new, until the panel is opened again.
    pub tube_new: i64,
    /// How the VPN is, and by way of where.
    pub vpn: (smooth_core::services::Vpn, String),
    /// What it was asked to become.
    pub vpn_busy: Option<bool>,
    pub vpn_error: String,
    pub docker: Docker,
    /// The camera that is shown.
    pub camera_on: Option<usize>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    pub monitor: isize,
    pub claude_ready: bool,
    pub autostart: bool,
}

impl State {
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint, cfg.look.least()),
            cfg,
            trial: false,
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            net: Default::default(),
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            camera: Default::default(),
            camera_asked: false,
            display: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            notes: vec![],
            notes_denied: false,
            toast: None,
            senders: vec![],
            code: None,
            shot: None,
            volume_until: None,
            tray: vec![],
            weather: None,
            towns: vec![],
            events: vec![],
            own: vec![],
            dues: vec![],
            due_new: Every::new(1, Unit::Month),
            due_open: None,
            well: Wellness::default(),
            journal: Journal::default(),
            calm: Calm::default(),
            tongue: Tongue::default(),
            marks: Marks::default(),
            gifs: Gifs::default(),
            chance: Chance::default(),
            pet: Pet::default(),
            boxes: Default::default(),
            box_edit: None,
            twitch: Twitch::default(),
            tube: Default::default(),
            tube_silent: false,
            tube_new: 0,
            vpn: Default::default(),
            vpn_busy: None,
            vpn_error: String::new(),
            docker: Docker::default(),
            camera_on: None,
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            recent: vec![],
            timer: None,
            tab: Tab::Stash,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            monitor: 0,
            claude_ready: false,
            autostart: false,
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use smooth_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    /// The time as the bar shows it, for this view. A format of one's own is the same in all of them.
    pub fn time(&self, v: View) -> String {
        let f = self.cfg.general.time_format.trim();
        let own = if f.is_empty() { String::new() } else { self.written(f) };
        if own.is_empty() {
            format!("{} {}", self.date(v), self.clock(smooth_core::date::minutes(self.now))).trim().into()
        } else {
            own
        }
    }
    /// The date next to the time if nobody has chosen a format.
    pub fn date(&self, v: View) -> String {
        let d = Date::of(self.now);
        match v {
            View::Minimal => String::new(),
            View::Standard => format!("{} {}", smooth_core::i18n::weekday_short(d.weekday()), d.d),
            View::Expanded => smooth_core::i18n::long_date(d),
        }
    }
    /// This moment in a format of Microsoft's.
    pub fn written(&self, f: &str) -> String {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_millis());
        // Rounded: the two clocks are not read at the same moment.
        let ahead = ((self.now - os::util::now()) as f64 / 900.0).round() as i64 * 15;
        smooth_core::when::write(f, smooth_core::when::When { secs: self.now, ms, ahead }, smooth_core::i18n::polish(), self.h24())
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    /// The sentence of the moment, if a language was chosen.
    pub fn phrase(&self) -> Option<smooth_core::tongue::Phrase> {
        use smooth_core::tongue::{phrase, turn};
        let l = &self.cfg.language;
        phrase(&l.learn, turn(self.now, l.every) + self.tongue.step)
    }
    pub fn channel_name(&self, id: &str) -> &str {
        self.cfg.services.youtube.iter().find(|c| c.id == id).map_or("YouTube", |c| c.name.as_str())
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    /// The windows of a program, given by its file.
    pub fn windows_of_program<'a>(&'a self, exe: &'a str) -> impl Iterator<Item = &'a os::wins::Win> {
        self.wins.iter().filter(move |w| w.exe.eq_ignore_ascii_case(exe))
    }
    pub fn may_end(&self, exe: &str) -> bool {
        let own = std::env::current_exe().unwrap_or_default();
        let windows = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
        smooth_core::tasks::may_end(exe, &own.to_string_lossy(), &windows, self.windows_of_program(exe).next().is_some())
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the user wants quiet: by the switch, by the clock, or while concentrating.
    pub fn quiet(&self) -> bool {
        self.cfg.alerts.quiet((self.now.rem_euclid(86_400) / 60) as u16) || self.timer.as_ref().is_some_and(|t| t.focus && t.paused.is_none())
    }
    /// Put a message on the pill if its rule allows it. Says what of it may be seen and heard.
    pub fn tell(&mut self, n: Notice, t: Toast) -> Rule {
        let mut r = self.cfg.alerts.rule(n).now(self.quiet());
        if n == Notice::Programs {
            r.pop &= !self.cfg.alerts.muted.contains(&t.note.aumid);
            r.sound &= !self.cfg.alerts.silent.contains(&t.note.aumid);
        }
        if r.pop {
            self.toast = Some(t);
        }
        r
    }
    /// A message without its words, if the user does not want others to read them.
    pub fn discreet(&self, mut n: os::notify::Note) -> os::notify::Note {
        if !self.cfg.alerts.words {
            n.title = if n.app.is_empty() { self.app_name(&n.aumid) } else { n.app.clone() };
            (n.body, n.face) = (smooth_core::i18n::tr("New notification").into(), None);
        }
        n
    }
    /// Take away what is still there when the user wants quiet.
    pub fn be_quiet(&mut self) {
        self.toast = None;
        self.code = None;
    }
    /// Whether it is a word of the VPN that nobody wants to see.
    pub fn hushed(&self, sender: &str) -> bool {
        self.hush_vpn() && smooth_core::services::from_vpn(sender)
    }
    pub fn hush_vpn(&self) -> bool {
        self.cfg.services.vpn_hush && self.cfg.bar.has(Island::Vpn)
    }
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if shot.is_some() && shot > toast {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() {
            if self.toast.as_ref().is_some_and(Toast::is_word) {
                Pill::Word
            } else {
                Pill::Toast
            }
        } else {
            self.calm_pill()
        }
    }
    /// What the pill shows once the volume, a message or a screenshot has gone.
    pub fn calm_pill(&self) -> Pill {
        let now = Instant::now();
        if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if self.timer.is_some() {
            Pill::Timer
        } else if self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some(i) = self.next_event() {
            Pill::Next(i)
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if self.track.is_some() {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        self.cfg.alerts.glow && t.windows.iter().any(|w| self.attention.contains(w))
            || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// An event starting within the hour.
    fn next_event(&self) -> Option<usize> {
        self.events.iter().position(|e| !e.all_day && e.start >= self.now - 300 && e.start <= self.now + 3600)
    }
    /// Events of one day, own ones included, in order: start, end, title, place, index of an own event.
    pub fn agenda(&self, day: Date) -> Vec<(i64, i64, String, String, Option<usize>)> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None))
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i))));
        v.extend(self.dues.iter().filter(|d| d.on_day(day)).map(|d| {
            let (from, to) = d.times(day);
            (from, to, d.title.clone(), d.repeat.map_or(String::new(), |r| r.words()), None)
        }));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_comes_round_is_in_the_calendar() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false });
        let d = Date::new(2026, 12, 24);
        st.dues = vec![smooth_core::due::parse("Oil change in 3 months", d, st.due_new).unwrap()];
        for months in [3, 6, 9] {
            let v = st.agenda(d.add_months(months));
            assert_eq!((v.len(), v[0].2.as_str(), v[0].3.as_str()), (1, "Oil change", "every 3 months"));
        }
        assert!(st.agenda(d.add_months(4)).is_empty());
        st.dues[0].flip(d);
        assert!(st.agenda(d.add_months(3)).is_empty(), "switched off");
    }
    #[test]
    fn quiet_means_nothing_on_the_pill() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false });
        let note = os::notify::Note { id: 1, app: "Mail".into(), aumid: "Mail".into(), title: "Hi".into(), body: String::new(), at: 0, face: None };
        let toast = || Toast { note: note.clone(), until: Instant::now() + Duration::from_secs(60), to: To::Sender };
        assert!(st.tell(Notice::Programs, toast()).pop && matches!(st.pill(), Pill::Toast));
        // It goes at once, and nothing new comes.
        st.cfg.alerts.do_not_disturb = true;
        st.be_quiet();
        assert!(!matches!(st.pill(), Pill::Toast));
        assert!(!st.tell(Notice::Programs, toast()).pop && !matches!(st.pill(), Pill::Toast));
        // Unless the user made an exception.
        st.cfg.alerts.change(Notice::Events, |r| (r.always, r.sound) = (true, true));
        let r = st.tell(Notice::Events, toast());
        assert!(r.pop && r.sound && matches!(st.pill(), Pill::Toast));
        // One sender can be kept away while the others show.
        st.cfg.alerts.do_not_disturb = false;
        st.be_quiet();
        st.cfg.alerts.muted.push("Mail".into());
        assert!(!st.tell(Notice::Programs, toast()).pop && st.tell(Notice::Codes, toast()).pop);
        // By the clock.
        (st.cfg.alerts.hours, st.now) = (true, 23 * 3600);
        assert!(st.quiet());
        st.now = 12 * 3600;
        assert!(!st.quiet());
    }
    #[test]
    fn the_vpn_is_not_heard_while_its_island_is_there() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false });
        let who = "ExpressVPN.Desktop.Window";
        assert!(!st.hushed(who), "without the island it may speak");
        let id = st.cfg.bar.add_container("Technical".into());
        st.cfg.bar.stow(id, Island::Vpn);
        assert!(st.hushed(who) && !st.hushed("Discord"), "in a container it counts as well");
        st.cfg.services.vpn_hush = false;
        assert!(!st.hushed(who));
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
}
