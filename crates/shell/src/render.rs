//! Draws any view into a file, without touching the screen: `smooth --render home out.png`.
//! Used to look at the interface while working on it, and for the pictures in the docs.
use crate::state::*;
use crate::ui::*;
use crate::{layout, views};
use smooth_compose::{Bitmap, Gfx, Painter};
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Agents, Config, Island, Metric, View};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Sky, Town, Weather};
use smooth_core::i18n::tr;
use smooth_core::ics::Event;
use smooth_core::release::{Note, Release, Version};
use smooth_core::removal::{Entry, Remove};
use smooth_core::stash::{Picture, Sort, StashKind};
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::{Plan, Window};
use smooth_core::{rect, Rect};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;

/// `what out.png [light] [pl] [scale=1.5] [wall=picture.jpg] [accent=#rrggbb]`; with an accent the
/// picture is used as it is, so that several views can be put back into one scene.
pub fn run(args: &[String]) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let has = |f: &str| args.iter().any(|a| a == f);
        let val = |f: &str| args.iter().find_map(|a| a.strip_prefix(f)?.strip_prefix('='));
        smooth_core::i18n::set_polish(has("pl"));
        let gfx = Gfx::new()?;
        let scale: f32 = val("scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let mut st = demo(!has("light"), val("wall"), val("accent").and_then(Color::parse));
        let name = args.first().map_or("bar", |s| s.as_str());
        if name == "layers" {
            let dir = std::path::PathBuf::from(args.get(1).map_or(".", |s| s.as_str()));
            let names: Vec<_> = args[2.min(args.len())..].iter().filter(|a| *a != "light" && *a != "pl" && !a.contains('=')).collect();
            // Sharp enough to be seen from up close.
            crate::icons::SIZE.store(256, std::sync::atomic::Ordering::Relaxed);
            let picture = |f: &str| val(f).and_then(|p| os::image::load(p, 512).ok()).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            let mut icons = std::collections::HashMap::from([("Notes".to_string(), picture("icon"))]);
            icons.insert(format!("{}{}", crate::icons::FACE, val("face").unwrap_or("")), picture("face"));
            let staged = || {
                let mut st = demo(!has("light"), None, val("accent").and_then(Color::parse));
                st.notes[0].face = val("face").map(|f| smooth_core::toast::Face { path: f.into(), round: true });
                if let Some(p) = val("cover").and_then(|p| os::image::load(p, 640).ok()) {
                    let tint = smooth_core::color::accent(&p.rgba());
                    st.cover = Some((Arc::new(p.clone()), Bitmap::new(p.w, p.h, p.bgra), tint));
                }
                st
            };
            return layers(&gfx, staged, icons, &dir, &names, scale);
        }
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            std::process::exit(2);
        };
        let out = args.get(1).cloned().unwrap_or("out.png".into());
        // The first pass finds out which pictures are needed.
        for _ in 0..2 {
            let (w, h, px) = paint(&gfx, &st, &list, scale)?;
            let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
            for k in wanted {
                let i = crate::icons::load(&k).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                st.icons.borrow_mut().insert(k, i);
            }
            os::image::save_png(std::path::Path::new(&out), &Pixels { w, h, bgra: px })?;
        }
        Ok(())
    }
}

fn pick(st: &mut State, name: &str) -> Option<Vec<What>> {
    let page = |s: &str| Page::ALL.into_iter().find(|p| format!("{p:?}").to_lowercase() == s);
    let island = |s: &str| Island::ALL.iter().copied().find(|i| format!("{i:?}").to_lowercase() == s);
    Some(vec![match name {
        "bar" => return Some(vec![]),
        "well-asks" => {
            st.well.checks[0].open = true;
            What::Widget(Island::Wellness)
        }
        "event-open" => {
            st.due_open = Some(0);
            What::Widget(Island::Events)
        }
        "journal-saints" | "journal-none" => {
            st.cfg.general.cards = if name.ends_with("none") { smooth_core::config::Deck::None } else { smooth_core::config::Deck::Saints };
            st.journal.card = crate::journal::card(st);
            What::Widget(Island::Journal)
        }
        "journal-write" => {
            st.field = Some(Field::Journal);
            if let Some(t) = st.drafts.get_mut(&Field::Journal) {
                t.place(20, false);
                t.place(125, true);
            }
            st.journal.recording = Some((std::time::Instant::now() - std::time::Duration::from_secs(12), 0.3));
            What::Widget(Island::Journal)
        }
        "twitch-code" => {
            st.twitch = Twitch { door: Door::Code("ABCDEFGH".into(), "https://www.twitch.tv/activate".into()), ..Default::default() };
            What::Widget(Island::Twitch)
        }
        "twitch-new" => {
            st.twitch = Twitch::default();
            What::Widget(Island::Twitch)
        }
        "vpn-off" => {
            (st.vpn, st.vpn_error) = (Default::default(), "ExpressVPN did not answer".into());
            What::Widget(Island::Vpn)
        }
        "docker-many" | "docker-asleep" | "docker-empty" | "docker-missing" => {
            use smooth_core::docker::Engine;
            match name {
                "docker-asleep" => st.docker.engine = Engine::Asleep,
                "docker-empty" => st.docker.engine = Engine::Ready(vec![]),
                "docker-missing" => st.docker.engine = Engine::Missing,
                _ => {
                    st.docker.error = "driver failed programming external connectivity: Bind for 0.0.0.0:8080 failed: port is already allocated".into();
                    st.docker.sure = Some("b2".into());
                    st.docker.busy.insert("d4".into());
                }
            }
            What::Widget(Island::Docker)
        }
        // pet-<who>[-<what>[-<milliseconds>]]
        n if n.starts_with("pet-") => {
            use smooth_core::pet::{Game, Kind, Need};
            let mut p = n[4..].split('-');
            let who = p.next().unwrap_or("");
            let who = Kind::ALL.into_iter().find(|k| k.name().eq_ignore_ascii_case(who)).unwrap_or_default();
            let what = p.next().unwrap_or("");
            let ago = |ms: u64| Instant::now() - Duration::from_millis(ms);
            let ms: u64 = p.next().and_then(|t| t.parse().ok()).unwrap_or(1000);
            st.pet.home.who = who;
            st.pet.home.coins = 1480;
            st.pet.home.owned = [true; 4];
            st.pet.born = ago(ms);
            st.pet.doing.1 = ago(60_000);
            let later = Instant::now() + Duration::from_millis(4900);
            match what {
                "locked" => st.pet.home.owned = [false; 4],
                // Three days ago, or long enough.
                "stabled" | "rested" => {
                    let days = if what == "rested" { 7 } else { 3 };
                    st.pet.home.stable(who, smooth_platform::util::now() - days * 86400, smooth_core::pet::STAY);
                    st.pet.view = Some(who);
                }
                "sure" => st.pet.sure = true,
                "alone" => Kind::ALL.into_iter().filter(|k| *k != who).for_each(|k| st.pet.home.owned[k as usize] = false),
                "scare" => st.pet.game = Some(Play { game: Game::new(who), began: Instant::now(), pressed: None, scare: Some((ago(ms), true)) }),
                "pen" => st.pet.doing = (Doing::Eat(2), ago(ms)),
                "hand" => (st.pet.paw, st.pet.still) = (Some((205.0, 235.0)), Some(Instant::now())),
                "none" => {
                    st.pet.home.owned = [false; 4];
                    st.cfg.bar.order = vec![Island::Pet, Island::Status, Island::Pill, Island::Apps];
                    return Some(vec![]);
                }
                "eat" => st.pet.doing = (Doing::Eat(1), ago(ms)),
                "sad" => {
                    st.pet.home.pass(1);
                    st.pet.home.pass(20 * 3600);
                    st.pet.says = Some((crate::pet::lines(who, crate::pet::Why::Want(Need::Food))[0].into(), later));
                }
                "rub" => {
                    st.pet.stroked = Some(Instant::now());
                    st.pet.paw = Some((225.0, 215.0));
                    st.pet.pops = vec![(ago(300), Pop::Heart(0.3)), (ago(700), Pop::Heart(0.8))];
                    st.pet.says = Some((crate::pet::lines(who, crate::pet::Why::Rubbed)[0].into(), later));
                }
                "hit" | "miss" | "play" => {
                    let mut g = Game::new(who);
                    let secs = ms as f32 / 1000.0;
                    if what == "hit" && who == Kind::Bird {
                        g.press(secs - secs % 2.0 + 0.84);
                    }
                    let pressed = if what == "play" { None } else { g.press(secs - 0.25).map(|h| (secs - 0.25, h)) };
                    st.pet.game = Some(Play { game: g, began: ago(ms), pressed, scare: None });
                }
                "earn" => st.pet.pops = (0..5).map(|i| (ago(i * 170 + 40), Pop::Coins(1))).collect(),
                "night" => st.now = st.day.at(23 * 60),
                "bar" => {
                    st.pet.lively = Some(ago(ms));
                    st.cfg.bar.order = vec![Island::Pet, Island::Status, Island::Pill, Island::Apps];
                    st.cfg.bar.set_view(Island::Pet, View::Expanded);
                    return Some(vec![]);
                }
                _ => {}
            }
            What::Widget(Island::Pet)
        }
        // `time-<view>`: on the pill too; with a format of one's own if there is one after another dash.
        // The whole bar with a colour of its own and a program that calls; the number is the tint.
        n if n.starts_with("bar-tint-") => {
            st.accent = smooth_core::color::rgb(0xfb7185);
            st.pal = Palette::new(st.pal.dark, st.accent, n[9..].parse::<f32>().unwrap_or(50.0) / 100.0, 0.86);
            st.attention.extend(st.tasks.iter().filter_map(|t| t.windows.first().copied()).next_back());
            st.toast = st.notes.first().map(|n| Toast { note: n.clone(), until: Instant::now() + Duration::from_secs(60), to: To::Sender });
            return Some(vec![]);
        }
        // The whole bar while Smooth says something.
        "bar-word" | "bar-words" => {
            let (title, body) = match name {
                "bar-word" => (tr("Copied"), "4:29 PM"),
                _ => (tr("This window stays where it is"), tr("It runs as administrator, so Windows does not let others move it.")),
            };
            let note = os::notify::Note { id: 0, app: smooth_core::APP.into(), aumid: String::new(), title: title.into(), body: body.into(), at: 0, face: None };
            st.toast = Some(Toast { note, until: Instant::now() + Duration::from_secs(60), to: To::Sender });
            st.code = None;
            return Some(vec![]);
        }
        n if n.starts_with("time-") => {
            let (view, own) = n[5..].split_once('-').unwrap_or((&n[5..], ""));
            let view = match view {
                "minimal" => View::Minimal,
                "standard" => View::Standard,
                _ => View::Expanded,
            };
            st.code = None;
            (st.cfg.general.time_in_pill, st.cfg.general.time_format) = (true, own.into());
            st.cfg.bar.set_view(Island::Status, view);
            st.cfg.bar.order = vec![Island::Status, Island::Pill, Island::Apps];
            return Some(vec![]);
        }
        "gifs-out" | "gifs-none" | "gifs-key" => {
            if name == "gifs-out" {
                let one = |id, title: &str| smooth_core::gifs::Floating { id, gif: smooth_core::gifs::Gif { title: title.into(), ..Default::default() }, w: 240, fade: 75, ..Default::default() };
                st.gifs.out = vec![one(1, "Dancing cat"), one(2, "A very long title of a picture that has no end")];
                st.gifs.moving.insert(2);
            } else {
                st.gifs.found.clear();
            }
            if name == "gifs-key" {
                st.cfg.gifs.source = smooth_core::gifs::Source::Klipy;
            }
            What::Widget(Island::Gifs)
        }
        "marks-folder" => {
            st.marks.path = vec![0];
            What::Widget(Island::Bookmarks)
        }
        "marks-search" => {
            st.drafts.insert(Field::Marks, TextBox::new("re"));
            st.field = Some(Field::Marks);
            What::Widget(Island::Bookmarks)
        }
        "marks-none" => {
            st.marks.all.clear();
            What::Widget(Island::Bookmarks)
        }
        n if n.starts_with("random-") => {
            use smooth_core::chance::{landing, roll, Way};
            let (tab, at) = n[7..].split_once('-').unwrap_or((&n[7..], ""));
            // So many milliseconds after it began, or long ago.
            if let Ok(ms) = at.parse() {
                st.chance.began = Some((Instant::now() - Duration::from_millis(ms), Duration::from_secs(60)));
            }
            let mut x = 7u32;
            let mut next = move || {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                x.rotate_left(16)
            };
            st.chance.seed = 77;
            st.cfg.randomizer.tab = match tab {
                "wheel" | "many" | "empty" => {
                    let names: Vec<String> = match tab {
                        "wheel" => ["Pizza", "Sushi", "Tacos", "Ramen", "Leftovers", "The new place"].map(String::from).to_vec(),
                        "many" => (1..=40).map(|n| format!("Contestant {n}")).collect(),
                        _ => vec![],
                    };
                    if !names.is_empty() && at != "new" {
                        (st.chance.won, st.chance.to) = (Some(2), landing(names.len(), 2, 0.6, 0.0, 6));
                    }
                    st.cfg.randomizer.options = names;
                    st.field = Some(Field::Choice);
                    Way::Wheel
                }
                "dice" | "twelve" | "d20" => {
                    (st.cfg.randomizer.dice, st.cfg.randomizer.sides) = match tab {
                        "dice" => (5, 6),
                        "twelve" => (12, 10),
                        _ => (3, 20),
                    };
                    if at != "new" {
                        st.chance.dice = roll(st.cfg.randomizer.dice, st.cfg.randomizer.sides, &mut next);
                    }
                    Way::Dice
                }
                "coin" => {
                    (st.chance.was, st.chance.coin) = (true, Some(false));
                    Way::Coin
                }
                "tarot" | "saints" | "saints1" | "tarot2" => {
                    use smooth_core::{chance::Reading, config::Deck, ink::Point};
                    if tab.starts_with("saints") {
                        st.cfg.general.cards = Deck::Saints;
                    }
                    match tab {
                        "saints1" => st.cfg.randomizer.cards = 1,
                        "tarot2" => (st.cfg.randomizer.cards, st.cfg.randomizer.reading) = (2, Reading::Prediction),
                        _ => {}
                    }
                    // A spiral and a line below it.
                    let spiral = |i: u32| (i as f32 * 0.16).sin_cos();
                    let ink = &mut st.chance.ink;
                    ink.begin(Point { x: 200.0, y: 130.0, at: 0 });
                    (1..150).for_each(|i| _ = ink.go(Point { x: 200.0 + spiral(i).0 * i as f32 * 0.6, y: 130.0 + spiral(i).1 * i as f32 * 0.6, at: i * 12 }));
                    ink.begin(Point { x: 90.0, y: 260.0, at: 2100 });
                    ink.go(Point { x: 330.0, y: 246.0, at: 2400 });
                    if at != "new" {
                        let (cards, number, of) = crate::journal::pull(st, st.cfg.randomizer.cards as usize, st.chance.ink.traits().seed());
                        (st.chance.cards, st.chance.order) = (cards, (number, of));
                    }
                    Way::Tarot
                }
                "long" | "password" => {
                    if tab == "long" {
                        st.cfg.randomizer.password.length = 64;
                    }
                    st.chance.password = st.cfg.randomizer.password.make(&mut next);
                    Way::Password
                }
                _ => return None,
            };
            What::Widget(Island::Randomizer)
        }
        "islands-parts" => {
            st.cfg.bar.order = vec![Island::System, Island::Status, Island::Pill, Island::Apps];
            What::Settings(Page::Islands)
        }
        "expanded-1" | "expanded-2" | "expanded-3" | "expanded-4" => {
            let few: &[Island] = match name.as_bytes()[9] {
                b'1' => &[Island::System, Island::Status],
                b'2' => &[Island::Av, Island::Events, Island::Journal],
                b'3' => &[Island::Wellness, Island::Language, Island::Calm],
                _ => &[Island::Github, Island::ScreenTime, Island::Twitch, Island::Youtube, Island::Vpn, Island::Ai],
            };
            st.tasks.clear();
            Island::ALL.iter().for_each(|i| st.cfg.bar.set_view(*i, View::Expanded));
            st.cfg.bar.order = [few, &[Island::Pill, Island::Apps]].concat();
            return Some(vec![]);
        }
        "bar-left" | "bar-right" => {
            st.cfg.bar.order = vec![Island::System, Island::Status, Island::Pill, Island::Apps];
            st.cfg.bar.align = if name == "bar-left" { smooth_core::config::Side::Left } else { smooth_core::config::Side::Right };
            return Some(vec![]);
        }
        // `look-standard-2`: some islands at a time, all in the same view.
        n if n.starts_with("look-") => {
            let (view, few) = n[5..].split_once('-')?;
            let view = match view {
                "minimal" => View::Minimal,
                "standard" => View::Standard,
                _ => View::Expanded,
            };
            let few: &[Island] = match few {
                "1" => &[Island::System, Island::Status],
                "2" => &[Island::Av, Island::Wellness],
                "3" => &[Island::Events, Island::Journal],
                "4" => &[Island::Language, Island::Calm, Island::Ai],
                "5" => &[Island::Twitch, Island::Youtube, Island::Gifs, Island::Randomizer],
                "6" => &[Island::Vpn, Island::Docker, Island::Cameras, Island::Pet],
                _ => &[Island::Github, Island::ScreenTime, Island::Bookmarks, Island::Startup],
            };
            st.tasks.clear();
            Island::ALL.iter().for_each(|i| st.cfg.bar.set_view(*i, view));
            st.cfg.bar.order = [few, &[Island::Pill, Island::Apps]].concat();
            if few.len() == 2 && few[0] == Island::Events {
                let id = st.cfg.bar.add_container("Fun".into());
                [Island::Pet, Island::Randomizer, Island::Calm].iter().for_each(|i| st.cfg.bar.stow(id, *i));
                st.cfg.bar.container_mut(id)?.open = false;
                st.cfg.bar.set_view(Island::Container(id), view);
            }
            return Some(vec![]);
        }
        "bar-minimal" => {
            Island::ALL.iter().for_each(|i| st.cfg.bar.set_view(*i, View::Minimal));
            return Some(vec![]);
        }
        "bar-expanded" => {
            Island::ALL.iter().for_each(|i| st.cfg.bar.set_view(*i, View::Expanded));
            st.cfg.bar.order.retain(|i| matches!(i, Island::Status | Island::Pill | Island::Apps | Island::System | Island::Av | Island::Events | Island::Journal));
            return Some(vec![]);
        }
        "bar-box" | "bar-box-shut" | "bar-box-full" | "settings-box" => {
            let b = &mut st.cfg.bar;
            b.order = vec![Island::System, Island::Status, Island::Pill, Island::Apps];
            let id = b.add_container("Fun".into());
            [Island::Pet, Island::Randomizer, Island::Calm].iter().for_each(|i| b.stow(id, *i));
            let two = b.add_container(String::new());
            let many = name == "bar-box-full";
            Island::ALL
                .iter()
                .filter(|i| i.loose() && if many { !matches!(i, Island::Pet | Island::Randomizer | Island::Calm) } else { matches!(i, Island::Twitch | Island::Docker) })
                .for_each(|i| b.stow(two, *i));
            b.container_mut(two).unwrap().open = many;
            b.container_mut(id).unwrap().open = name != "bar-box-shut" && !many;
            if name == "settings-box" {
                st.box_edit = Some(id);
                st.drafts.insert(crate::state::Field::Box(id), smooth_core::edit::TextBox::new("Fun"));
                return Some(vec![What::Settings(Page::Islands)]);
            }
            return Some(vec![]);
        }
        "bar-services" => {
            st.cfg.bar.order = vec![Island::Cameras, Island::Twitch, Island::Youtube, Island::Vpn, Island::Docker, Island::Status, Island::Pill, Island::Apps];
            return Some(vec![]);
        }
        "language-voice" => {
            st.cfg.language.learn = "ja".into();
            st.tongue.voices = vec!["ja-JP".into()];
            What::Widget(Island::Language)
        }
        "language-new" => {
            st.cfg.language.learn.clear();
            What::Widget(Island::Language)
        }
        "calm-own" => {
            st.calm.files = ["Humpback whales.mp3", "Tibetan bells.flac", "Night in the forest.wav"].map(String::from).to_vec();
            st.calm.on = Some(smooth_core::calm::Sound::Tone(528));
            st.calm.until = Some(std::time::Instant::now() + std::time::Duration::from_secs(8 * 60 - 5));
            What::Widget(Island::Calm)
        }
        "bar-practice" => {
            st.cfg.bar.order = vec![Island::Language, Island::Calm, Island::Status, Island::Pill, Island::Apps];
            st.tongue.voices = vec!["es-ES".into()];
            return Some(vec![]);
        }
        // An arrangement that has been offered every new island.
        "bar-all" => {
            st.cfg.bar.order = smooth_core::config::Config::parse("[bar]\norder = [\"system\", \"pill\", \"apps\", \"status\"]\n").bar.order;
            return Some(vec![]);
        }
        "bar-usual" => {
            st.cfg.bar.order = smooth_core::config::Bar::default().order;
            return Some(vec![]);
        }
        "bar-asks" => {
            st.well.checks[0].open = true;
            return Some(vec![]);
        }
        "bar-fold" => {
            st.cfg.bar.fold_pins = true;
            st.tasks.retain(|t| !t.pinned || !t.windows.is_empty());
            return Some(vec![]);
        }
        "bar-shut" => {
            (st.sound.input_off, st.camera) = (true, os::camera::Camera::Off);
            return Some(vec![]);
        }
        "home" => What::Home,
        "month" => {
            st.month = true;
            st.tab = Tab::Todo;
            What::Home
        }
        "notes" => {
            st.tab = Tab::Notes;
            What::Home
        }
        "start" => What::Start,
        "search" => {
            st.drafts.insert(Field::Search, TextBox::new("no"));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, "no");
            What::Start
        }
        "code" => What::Code,
        "update" | "updating" | "updated" | "stuck" => {
            st.update = new_version(name != "updated");
            match name {
                "updating" => st.update.stage = Stage::Fetching(0.46),
                "stuck" => st.update.stage = Stage::Failed(tr("What arrived is not what was published").into()),
                _ => {}
            }
            What::Update
        }
        "clips" | "clips-pictures" | "clips-search" | "clips-empty" | "shot" | "pill-shot" => {
            copy(st);
            if name.ends_with("pictures") {
                st.sort = Sort::Pictures;
            }
            if name.ends_with("search") {
                st.drafts.insert(Field::Clips, TextBox::new("the"));
            }
            if name.ends_with("empty") {
                st.stash = Default::default();
            }
            st.field = Some(Field::Clips);
            st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
            st.selected = st.newest();
            match name {
                "shot" => What::Shot,
                "pill-shot" => {
                    (st.track, st.code) = (None, None);
                    What::Island(Island::Pill)
                }
                _ => What::Clips,
            }
        }
        "about" => {
            st.update = new_version(true);
            What::Settings(Page::About)
        }
        "newer" => {
            st.update = new_version(true);
            What::Home
        }
        "switcher" => What::Switcher,
        "windows" => What::Windows("Notes".into()),
        "carried" => What::Carried(61),
        "quick" => What::Quick(Quick::Main),
        "wifi" => What::Quick(Quick::Wifi),
        "bluetooth" => What::Quick(Quick::Bluetooth),
        "sound" => What::Quick(Quick::Sound),
        "power" => What::Quick(Quick::Power),
        "weather" => What::Weather,
        "menu" => What::Menu(Menu::App("Notes".into())),
        "menu-start" => What::Menu(Menu::StartApp("Notes".into())),
        "menu-uninstall" => What::Menu(Menu::Uninstall("Notes".into())),
        "menu-program" => {
            own_programs(st);
            What::Menu(Menu::Program(r"C:\Windows\notepad.exe".into()))
        }
        "tip" => What::Tip("Visual Studio Code".into()),
        "welcome0" => What::Welcome(0),
        "welcome1" => What::Welcome(1),
        "welcome2" => What::Welcome(2),
        _ => match name.split_once('-') {
            Some(("settings", p)) => What::Settings(page(p)?),
            Some(("system", m)) => {
                own_programs(st);
                st.cfg.bar.metrics = Metric::ALL.to_vec();
                What::System(Metric::ALL.into_iter().find(|x| format!("{x:?}").to_lowercase() == m)?)
            }
            Some(("av", p)) => {
                match p {
                    "blocked" => {
                        st.sound.inputs.clear();
                        (st.sound.input_off, st.camera) = (true, os::camera::Camera::Off);
                    }
                    "screens" => st.display.trial = Some("1".into()),
                    _ => {}
                }
                What::Av(Av::ALL.into_iter().find(|x| format!("{x:?}").to_lowercase() == p).unwrap_or(Av::Input))
            }
            Some(("widget", i)) => {
                own_programs(st);
                What::Widget(island(i)?)
            }
            Some(("pill", mode)) => {
                if mode != "music" {
                    st.track = None;
                }
                let soon = Instant::now() + Duration::from_secs(60);
                match mode {
                    "toast" => st.toast = st.notes.first().map(|n| Toast { note: n.clone(), until: soon, to: To::Sender }),
                    "agent" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Question)]),
                    "agents" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Working), agent("Release notes", Phase::Working)]),
                    "code" => {}
                    "volume" => st.volume_until = Some(soon),
                    "timer" => st.timer = Some(Timer { total: 1500, ends: Instant::now() + Duration::from_secs(1112), paused: None, focus: true }),
                    _ => {}
                }
                st.cfg.alerts.agents = Agents::All;
                if mode != "code" {
                    st.code = None;
                }
                if mode == "next" {
                    st.events[0].start = st.now + 720;
                }
                What::Island(Island::Pill)
            }
            _ => return None,
        },
    }])
}

/// Somebody has been copying for a while; the pictures are the ones Windows comes with.
fn copy(st: &mut State) {
    let utc = os::util::now();
    let mut put = |k, ago, p| {
        st.stash.push(k, utc - ago, p);
    };
    let mut at = 86400 * 3;
    for (i, name) in [
        "Screen\\img105",
        "Wallpaper\\ThemeB\\img25",
        "Wallpaper\\ThemeC\\img30",
        "Screen\\img104",
        "Wallpaper\\ThemeD\\img33",
        "Wallpaper\\ThemeA\\img21",
        "Wallpaper\\Windows\\img19",
        "Screen\\img101",
    ]
    .into_iter()
    .enumerate()
    {
        let path = format!("C:\\Windows\\Web\\{name}.jpg");
        if let Ok(Pixels { w, h, .. }) = os::image::load(&path, 4096) {
            let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
            put(StashKind::Image(path), at, Some(Picture { w, h, bytes, shot: i % 2 == 1 }));
            at /= 3;
        }
    }
    put(StashKind::Text("#2f7cf6".into()), 400, None);
    put(
        StashKind::Text("The harbour office opens at eight. Bring the blue folder and both sets of keys, and ask for the tide table at the desk.\n\nThe boat leaves from the second pier.".into()),
        200,
        None,
    );
    put(StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), r"C:\Windows\win.ini".into()]), 120, None);
    put(StashKind::Text("https://www.rust-lang.org/learn".into()), 50, None);
    if let Some(i) = st.stash.items.iter().find(|i| i.shot()) {
        st.shot = Some(Shot { id: i.id, until: Instant::now() + Duration::from_secs(60), away: false });
    }
}

/// The parts of views, each in a file of its own and without the glass, for putting them together elsewhere.
/// `layers.json` says where everything goes. A view can have a value: `pill-volume:0.4`, `search:timer 10`.
fn layers(gfx: &Rc<Gfx>, demo: impl Fn() -> State, mut icons: std::collections::HashMap<String, Option<Rc<Bitmap>>>, dir: &std::path::Path, names: &[&String], scale: f32) -> Result<()> {
    let _ = std::fs::create_dir_all(dir);
    let sh = &gfx.shared;
    let four = |r: Rect| serde_json::json!([r.x, r.y, r.w, r.h]);
    let hex = |c: Color| serde_json::json!([c.r, c.g, c.b, c.a]);
    let mut all = serde_json::Map::new();
    for (n, full) in names.iter().enumerate() {
        let (name, value) = full.split_once(':').unwrap_or((full, ""));
        let mut st = demo();
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            continue;
        };
        let number = value.parse::<f32>().ok();
        match (name, number) {
            ("pill-volume", Some(v)) => st.sound.volume = v,
            ("pill-timer", Some(v)) => st.timer = Some(Timer { total: 600, ends: Instant::now(), paused: None, focus: false }).map(|t| Timer { ends: t.ends + Duration::from_secs_f32(v), ..t }),
            ("switcher", Some(v)) => {
                st.selected = v as usize;
                st.switch.truncate(6);
            }
            ("search", _) if !value.is_empty() => {
                st.drafts.insert(Field::Search, TextBox::new(value));
                st.results = crate::search::results(&st, value);
                st.selected = 0;
            }
            _ => {}
        }
        let mut ctx = Ctx { apps: 10, metrics: 4, expanded: 0, inside: 0, tight: false, monitor: 1, w: 1920.0, h: 1080.0 };
        let whole = list.is_empty();
        let parts: Vec<(What, Rect)> = if whole {
            layout::islands(&st, sh, &mut ctx, None).into_iter().map(|(i, r)| (What::Island(i), r)).collect()
        } else {
            let s = views::size(&st, sh, ctx, &list[0]);
            vec![(list[0].clone(), rect(0.0, 0.0, s.0, s.1))]
        };
        for (what, r) in parts {
            let key = match &what {
                What::Island(i) if whole => format!("{full}/{}", format!("{i:?}").to_lowercase()),
                _ => full.to_string(),
            };
            let file = |k: &str| format!("{n}{}{k}.png", if whole { key.rsplit('/').next().unwrap_or("") } else { "" });
            let mut out = Out::default();
            // Twice: the first time finds out which pictures are needed.
            for _ in 0..2 {
                st.icons.borrow_mut().extend(icons.clone());
                let (w, h) = ((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale, |p| {
                    p.inner(rect(0.0, 0.0, r.w, r.h), |p| {
                        let mut ui = Ui::new(p, &st, ctx);
                        views::draw(&mut ui, &what);
                        out = ui.out;
                    });
                    if let Some((a, h)) = out.body {
                        p.clip(a);
                        p.inner(rect(a.x, a.y, a.w, h), |p| views::body(&mut Ui::new(p, &st, ctx), &what));
                        p.unclip();
                    }
                })?;
                os::image::save_png(&dir.join(file("")), &Pixels { w, h, bgra })?;
                for k in st.wanted.borrow_mut().drain() {
                    icons.entry(k.clone()).or_insert_with(|| crate::icons::load(&k).map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                }
            }
            let mut sprites = vec![];
            for (i, s) in out.sprites.iter().enumerate() {
                let (w, h) = ((s.r.w * scale * 1.5).ceil() as u32, (s.r.h * scale * 1.5).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale * 1.5, |p| draw_sprite(p, &st.pal, &s.draw, p.area()))?;
                let name = file(&format!("-{i}"));
                os::image::save_png(&dir.join(&name), &Pixels { w, h, bgra })?;
                sprites.push(serde_json::json!({ "key": s.key, "at": four(s.r), "file": name }));
            }
            let view = serde_json::json!({
                "file": file(""), "at": four(r), "radius": views::radius(&what, r.h), "sprites": sprites,
                "ring": out.ring.map(|(r, q)| serde_json::json!([r.x, r.y, r.w, r.h, q])),
                "wave": out.wave.map(|(r, c)| serde_json::json!({ "at": four(r), "colour": hex(c) })),
                "caret": out.caret.map(four),
                "windows": out.thumbs.iter().map(|(h, r)| serde_json::json!({ "id": h, "at": four(*r) })).collect::<Vec<_>>(),
                "spots": out.spots.iter().map(|s| serde_json::json!({ "name": s.label, "at": four(s.r) })).collect::<Vec<_>>(),
            });
            all.insert(key, view);
        }
        let p = &st.pal;
        all.insert("palette".into(), serde_json::json!({ "accent": hex(p.accent), "text": hex(p.text), "dim": hex(p.dim), "rim": hex(p.rim), "top": hex(p.tint.0), "bottom": hex(p.tint.1) }));
    }
    let _ = std::fs::write(dir.join("layers.json"), serde_json::Value::Object(all).to_string());
    Ok(())
}

fn new_version(newer: bool) -> Update {
    let own = Version::own();
    let item = |t: &str| Note::Item(t.into());
    let notes = vec![
        Note::Head("New".into()),
        item("Smooth updates itself: the pill tells when there is a new version, one click brings it."),
        item("Windows can be moved to another screen by dragging their preview."),
        Note::Head("Better".into()),
        item("Alt+Tab lays windows out wider than tall."),
        item("Notifications show the picture of whoever wrote."),
    ];
    let version = if newer { Version(own.0, own.1 + 1, 0) } else { own };
    let release = Release { version, notes, url: String::new(), api: String::new(), size: 1, sum: String::new(), page: String::new() };
    Update { release: Some(release), stage: Stage::Rest, looked: Some(Date::new(2026, 5, 14).at(16 * 60)) }
}

fn agent(title: &str, phase: Phase) -> Agent {
    Agent { id: title.into(), title: title.into(), project: "Notes".into(), run: String::new(), phase }
}

fn glass(p: &mut Painter, st: &State, r: Rect, radius: f32, w: &What) {
    let tint = views::tint(st, w);
    for i in (1..=14).rev() {
        let g = i as f32 * 1.6;
        p.fill(rect(r.x - g, r.y - g + 5.0, r.w + 2.0 * g, r.h + 2.0 * g), radius + g, Color::BLACK.alpha(if st.pal.dark { 0.018 } else { 0.007 }));
    }
    p.fill_gradient(r, radius, &[(0.0, tint.0), (1.0, tint.1)], false);
    p.stroke(r, radius, 1.0, st.pal.rim);
}

/// One view the way the compositor would show it.
pub fn view(p: &mut Painter, st: &State, ctx: Ctx, w: &What, r: Rect) -> Out {
    let mut out = Out::default();
    p.inner(r, |p| {
        let mut ui = Ui::new(p, st, ctx);
        views::draw(&mut ui, w);
        out = ui.out;
        if let Some((r, q)) = out.ring {
            p.stroke(r, q, 2.0, st.pal.accent);
        }
        for s in &out.sprites {
            draw_sprite(p, &st.pal, &s.draw, s.r);
        }
        if let Some(w) = &out.wheel {
            // Somewhere on its way, if it turns.
            let angle = w.spin.map_or(w.angle, |s| s.2 + (w.angle - s.2) * 0.4);
            p.turned(w.r, angle, (1.0, 1.0), |p| views::random::wheel(p, &st.pal, w));
        }
        if let Some((r, c)) = out.wave {
            for i in 0..5 {
                let h = r.h * [0.45, 0.8, 1.0, 0.6, 0.3][i];
                p.fill(rect(r.x + i as f32 * 5.6, r.cy() - h / 2.0, 3.4, h), 1.7, c);
            }
        }
        if let Some((r, t, s)) = &out.marquee {
            p.text(t, *r, *s);
        }
        if let Some(r) = out.caret {
            p.fill(r, 0.8, st.pal.accent);
        }
        for (_, r) in &out.thumbs {
            p.fill_gradient(*r, 9.0, &[(0.0, rgb(0x2b3350)), (1.0, rgb(0x10131f))], false);
        }
        if let Some((r, h)) = out.body {
            p.clip(r);
            p.inner(rect(r.x, r.y, r.w, h), |p| {
                let mut ui = Ui::new(p, st, ctx);
                views::body(&mut ui, w);
                let o = ui.out;
                if let Some((r, q)) = o.ring {
                    p.stroke(r, q, 2.0, st.pal.accent);
                }
                if let Some(c) = o.caret {
                    p.fill(c, 0.8, st.pal.accent);
                }
            });
            p.unclip();
        }
    });
    out
}
fn paint(gfx: &Rc<Gfx>, st: &State, list: &[What], scale: f32) -> Result<(u32, u32, Vec<u8>)> {
    let sh = &gfx.shared;
    let mut ctx = Ctx { apps: 10, metrics: 4, expanded: 0, inside: 0, tight: false, monitor: 1, w: 1920.0, h: 1080.0 };
    let (w, h) = match list.first() {
        None => (1920.0, 130.0),
        Some(x) => {
            let s = views::size(st, sh, ctx, x);
            (s.0 + 80.0, s.1 + 80.0)
        }
    };
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let px = gfx.offscreen(pw, ph, scale, |p| {
        match &st.wallpaper {
            Some(b) => p.image(b, p.area(), 0.0, 1.0),
            None => p.fill_gradient(p.area(), 0.0, &[(0.0, rgb(0x3a4a7a)), (1.0, rgb(0xb0688c))], true),
        }
        match list.first() {
            None => {
                let all = layout::islands(st, sh, &mut ctx, None);
                for (i, r) in all {
                    let r = r.offset(0.0, h - ctx.h);
                    let what = What::Island(i);
                    glass(p, st, r, views::radius(&what, r.h), &what);
                    view(p, st, ctx, &what, r);
                }
            }
            Some(x) => {
                let r = rect(40.0, 40.0, w - 80.0, h - 80.0);
                glass(p, st, r, views::radius(x, r.h), x);
                view(p, st, ctx, x, r);
            }
        }
    })?;
    Ok((pw, ph, px))
}

/// A made-up day, so that every view has something to show.
pub fn demo(dark: bool, wall: Option<&str>, accent: Option<Color>) -> State {
    let mut cfg = Config::default();
    cfg.general.name = "Ada".into();
    cfg.bar.order = vec![
        Island::Wallpaper,
        Island::Github,
        Island::System,
        Island::Av,
        Island::Wellness,
        Island::Events,
        Island::Journal,
        Island::Language,
        Island::Calm,
        Island::Bookmarks,
        Island::Gifs,
        Island::Randomizer,
        Island::Pet,
        Island::Cameras,
        Island::Twitch,
        Island::Youtube,
        Island::Vpn,
        Island::Docker,
        Island::Startup,
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Ai,
    ];
    cfg.weather.town = Some(Town { name: "Kraków".into(), region: "Małopolskie, Polska".into(), lat: 50.0, lon: 20.0 });
    cfg.feeds.github = "ada".into();
    cfg.alerts.hours = true;
    cfg.bar.hidden_apps = vec!["Hidden".into()];
    let mut st = State::new(cfg, os::util::SystemLook { dark, transparency: true, animations: true, h24: true, polish: false });
    let day = Date::new(2026, 5, 14);
    (st.now, st.day) = (day.at(16 * 60 + 29), day);
    st.user = "Ada Nowak".into();
    let picture = match wall {
        Some(f) => os::image::load(f, if accent.is_some() { 4096 } else { 480 }).ok(),
        None => None,
    };
    if let (None, Some(a)) = (&picture, accent) {
        st.accent = a;
        st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
    }
    if let Some(mut p) = picture {
        match accent {
            Some(a) => {
                st.accent = a;
                st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
            }
            None => {
                st.accent = smooth_core::color::accent(&p.rgba()).unwrap_or(st.accent);
                p.blur(9);
            }
        }
        st.wallpaper = Some(Bitmap::new(p.w, p.h, p.bgra));
    }
    st.pal = Palette::new(dark, st.accent, st.cfg.look.tint, st.cfg.look.least());
    let app = |id: &str, name: &str, t: &str| os::apps::App { id: id.into(), name: name.into(), target: t.into(), ..Default::default() };
    st.apps = vec![
        app("Microsoft.Windows.Explorer", "Explorer", ""),
        app("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Notepad", ""),
        app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Calculator", ""),
        app("Microsoft.Paint_8wekyb3d8bbwe!App", "Paint", ""),
        app("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal", ""),
        app("MSEdge", "Microsoft Edge", ""),
        app("Notes", "Notes", ""),
        app("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", "Settings", ""),
    ];
    let notes = &mut st.apps[6];
    (notes.target, notes.remove) = (r"C:\Program Files\Notes\notes.exe".into(), Remove::Entry(Entry { name: "Notes".into(), ..Default::default() }));
    let ids: Vec<String> = st.apps.iter().map(|a| a.id.clone()).collect();
    st.taskbar_pins = ids[..5].to_vec();
    st.tasks = ids
        .iter()
        .enumerate()
        .map(|(i, id)| Task { id: id.clone(), windows: if i % 2 == 0 { (0..1 + i as isize / 3).map(|k| (i * 10) as isize + k + 1).collect() } else { vec![] }, pinned: i < 5 })
        .collect();
    st.tasks.sort_by_key(|t| t.pinned);
    st.cfg.bar.fold_pins = false;
    for t in &st.tasks {
        for w in &t.windows {
            st.owner.insert(*w, t.id.clone());
            let title = match w {
                1 => "Pictures",
                21 => "Calculator",
                41 => "cargo build",
                42 => "~/projects",
                61 => "Packing list",
                62 => "Recipes",
                _ => "Ideas for the garden",
            };
            st.wins.push(os::wins::Win { hwnd: *w, title: title.into(), aumid: t.id.clone(), exe: String::new(), pid: 1, minimized: w % 4 == 3, monitor: 1 });
        }
    }
    st.active = 21;
    st.attention.insert(61);
    st.switch = st.wins.iter().map(|w| w.hwnd).collect();
    st.selected = 1;
    let mut cover = vec![];
    for y in 0..96u32 {
        for x in 0..96u32 {
            let d = ((x as f32 - 60.0).hypot(y as f32 - 38.0) / 26.0).min(1.0);
            cover.extend_from_slice(&[(150.0 - 70.0 * d) as u8, (120.0 + 60.0 * (1.0 - d)) as u8, (240.0 - 60.0 * d - y as f32 * 0.6) as u8, 255]);
        }
    }
    let cover = Arc::new(Pixels { w: 96, h: 96, bgra: cover });
    let tint = smooth_core::color::accent(&cover.rgba());
    st.cover = Some((cover.clone(), Bitmap::new(96, 96, cover.bgra.clone()), tint));
    st.track = Some(os::media::Track {
        app: "MSEdge".into(),
        title: "Northern Lights".into(),
        artist: "The Quiet Hours".into(),
        cover: Some(cover),
        playing: true,
        position: 83.0,
        duration: 214.0,
        at: Instant::now(),
        can_next: true,
        can_prev: true,
        can_seek: true,
        sources: 2,
    });
    let dev = |id: &str, name: &str, h| os::audio::Device { id: id.into(), name: name.into(), headphones: h };
    let format = |rate, bits| os::audio::Format { rate, bits, channels: 2 };
    let ses = |exe: &str, volume, muted| os::audio::Session { exe: exe.into(), volume, muted, playing: true };
    st.sound = os::audio::Sound {
        volume: 0.62,
        muted: false,
        device: "a".into(),
        devices: vec![dev("a", "Headphones", true), dev("b", "Desk speakers", false)],
        inputs: vec![dev("m", "Desk microphone", false), dev("n", "Headset", true)],
        input: "m".into(),
        input_volume: 0.8,
        input_muted: false,
        input_off: false,
        format: Some(format(48_000, 24)),
        formats: [44_100, 48_000, 96_000, 192_000].into_iter().flat_map(|r| [format(r, 16), format(r, 24)]).collect(),
        refused: false,
        sessions: vec![ses(r"C:\Windows\explorer.exe", 0.8, false), ses(r"C:\Windows\notepad.exe", 0.4, true), ses("", 0.5, false)],
    };
    st.camera = os::camera::Camera::On;
    st.in_use.microphone = vec![r"C:\Windows\notepad.exe".into()];
    let screen = |id: &str, name: &str, w, h, rates: &[u32]| os::display::Output { id: id.into(), name: name.into(), w, h, rate: rates[0], rates: rates.to_vec() };
    st.display = os::display::Display {
        outputs: vec![screen("1", "Main screen", 2560, 1440, &[144, 120, 60]), screen("2", "Side screen", 1920, 1080, &[60, 50])],
        connected: 2,
        layout: Some(os::display::Layout::Extend),
        ..Default::default()
    };
    let wifi = |s: &str, signal, secure, known, connected| os::net::Wifi { ssid: s.into(), signal, secure, known, connected, profile: String::new() };
    let bt = |n: &str, connected, battery| os::net::Bluetooth { name: n.into(), connected, battery };
    st.net = os::net::Net {
        online: true,
        name: "Lighthouse".into(),
        wireless: true,
        bars: 3,
        wifi: Some(true),
        bluetooth: Some(true),
        networks: vec![wifi("Lighthouse", 90, true, true, true), wifi("Harbour Guest", 70, false, false, false), wifi("Library", 40, true, false, false)],
        blocked: false,
        failed: Some("Harbour Guest".into()),
        devices: vec![bt("Headphones", true, Some(80)), bt("Keyboard", false, None)],
    };
    st.wifi_ask = Some("Library".into());
    st.battery = Some(os::power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: Some(312) });
    st.screens = vec![os::power::Screen { monitor: 1, level: 0.7 }];
    st.mode = Some(os::power::Mode::Balanced);
    st.plans = vec![os::power::Plan { id: 1, name: "Balanced".into(), active: true }, os::power::Plan { id: 2, name: "High performance".into(), active: false }];
    const GB: u64 = 1 << 30;
    let disk = |letter, label: &str, free, total| os::stats::Disk { letter, label: label.into(), free: free * GB, total: total * GB };
    st.stats = os::stats::Stats { cpu: 0.41, mem_used: 27 * GB, mem_total: 32 * GB, disks: vec![disk('C', "", 296, 953), disk('D', "Games", 120, 1862)], down: 1.4e6, up: 9.2e4 };
    st.cpu = (0..60).map(|i| 0.25 + 0.2 * (i as f32 * 0.35).sin().abs() + if i % 13 == 0 { 0.25 } else { 0.0 }).collect();
    st.traffic = (0..60).map(|i| (6e5 + 5e5 * (i as f32 * 0.3).sin(), 1e5 + 8e4 * (i as f32 * 0.5).cos())).collect();
    st.top = [("explorer", 0.12, 900), ("notepad", 0.06, 420), ("regedit", 0.02, 300), ("write", 0.01, 210), ("hh", 0.01, 120), ("splwow64", 0.0, 80)]
        .iter()
        .map(|p| os::stats::Process { exe: format!(r"C:\Windows\{}.exe", p.0), cpu: p.1, memory: p.2 << 20 })
        .collect();
    let utc = os::util::now();
    let note =
        |id, app: &str, aumid: &str, title: &str, body: &str, ago| os::notify::Note { id, app: app.into(), aumid: aumid.into(), title: title.into(), body: body.into(), at: utc - ago, face: None };
    st.notes = vec![
        note(1, "Mail", "MSEdge", "Olek Kowal", "Are we still on for tomorrow? I can bring the prints.", 240),
        note(2, "Calendar", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Design review", "Starts in 15 minutes in the small room", 3000),
    ];
    st.code = Some(Code { digits: "482913".into(), from: "Messages".into(), copied: false, until: Instant::now() + Duration::from_secs(60) });
    for (t, k) in [
        (500, StashKind::Text("https://www.rust-lang.org/learn".into())),
        (90, StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), "b".into()])),
        (40, StashKind::Text("Meet at the north entrance, 13:00".into())),
        (5, StashKind::Code { code: "482913".into(), from: "Messages".into() }),
    ] {
        st.stash.push(k, utc - t, None);
    }
    st.stash.items[1].pinned = true;
    st.todos = [("Send the invoice", false), ("Water the plants", false), ("Book train tickets", true)].iter().map(|t| Todo { text: t.0.into(), done: t.1, day }).collect();
    let ev = |t: &str, place: &str, d: i64, m: i64, len: i64| Event { title: t.into(), place: place.into(), start: day.add(d).at(m), end: day.add(d).at(m + len), all_day: false };
    st.events = vec![ev("Design review", "Small room", 0, 990, 45), ev("Dinner with Ola", "", 0, 1140, 90), ev("Dentist", "", 2, 600, 30), ev("Release day", "", 4, 540, 60)];
    st.own = vec![OwnEvent { title: "Call the bank".into(), start: day.at(17 * 60 + 30) }];
    st.dues = ["Oil change in 3 months", "Check-up 14 June 15:00 every year", "Water filter every 6 weeks", "Library books today once", "Old newsletter"]
        .iter()
        .filter_map(|t| smooth_core::due::parse(t, day, st.due_new))
        .collect();
    st.dues[4].on = false;
    st.cfg.language.learn = "es".into();
    let stream = |login: &str, name: &str, game: &str, title: &str, viewers| smooth_core::services::Stream {
        id: login.into(),
        login: login.into(),
        name: name.into(),
        title: title.into(),
        game: game.into(),
        viewers,
        since: 0,
    };
    st.twitch.door = Door::In("ada".into());
    st.twitch.live = vec![stream("quiethours", "QuietHours", "Music", "Piano until midnight", 1840), stream("rookend", "RookEnd", "Chess", "Endgames for everyone", 312)];
    let saved = r#"{"roots":{"bookmark_bar":{"children":[
        {"name":"Recipes","children":[{"name":"Rye bread","url":"https://bread.example/rye"},{"name":"Pierogi","url":"https://www.dinner.example/p"}]},
        {"name":"Work","children":[{"name":"Board","url":"https://board.example/"}]},
        {"name":"The Rust Programming Language","url":"https://www.rust-lang.org/"},
        {"name":"Timetable of the trains","url":"https://trains.example/today"}]},
        "other":{"children":[{"name":"Read this later","url":"https://essays.example/1"}]}}}"#;
    let source = |browser: &str, profile: &str| smooth_core::bookmarks::Source { browser: browser.into(), profile: profile.into(), marks: smooth_core::bookmarks::chromium(saved).unwrap_or_default() };
    st.marks = Marks { all: vec![source("Brave", ""), source("Chrome", "Ada"), source("Chrome", "Work"), source("Firefox", "")], path: vec![], ready: true };
    st.gifs.more = true;
    for (i, (title, w, h)) in
        [("Dancing cat", 220, 160), ("Yes", 220, 220), ("Rain on a window", 220, 124), ("Applause", 160, 220), ("Slow clap", 220, 150), ("Sunrise", 220, 130), ("Hello", 200, 200)]
            .into_iter()
            .enumerate()
    {
        let small = format!("demo:{i}");
        let bgra = (0..h * w).flat_map(|p| [(60 + i * 25) as u8, (p % w * 200 / w) as u8, (p / w * 220 / h) as u8, 255]).collect();
        st.gifs.pics.insert(small.clone(), vec![(Bitmap::new(w as u32, h as u32, bgra), 100)]);
        st.gifs.found.push(smooth_core::gifs::Gif { title: title.into(), credit: "Ada, CC BY 4.0".into(), small, w: w as f32, h: h as f32, ..Default::default() });
    }
    let channel = |id: &str, name: &str| smooth_core::services::Channel { id: id.into(), name: name.into() };
    st.cfg.services.youtube = vec![channel("UC1", "Workshop by the Sea"), channel("UC2", "Slow Trains")];
    let clip = |id: &str, title: &str, channel: &str, ago: i64| smooth_core::services::Clip { id: id.into(), title: title.into(), channel: channel.into(), at: os::util::now() - ago, short: false };
    let known = |clips, live| smooth_core::services::Known { clips, live, ..Default::default() };
    st.tube
        .known
        .insert("UC1".into(), known(vec![clip("a", "Restoring an old boat, part 4", "Workshop by the Sea", 2400), clip("b", "Sharpening without fear", "Workshop by the Sea", 3 * 86400)], None));
    st.tube.known.insert("UC2".into(), known(vec![clip("c", "Over the mountains at dawn", "Slow Trains", 30000)], Some(("d".into(), "Night train to the north".into()))));
    st.tube.looked = os::util::now() - 5000;
    st.tube_new = st.tube.looked;
    st.vpn = (smooth_core::services::Vpn::On, "USA New Jersey 1".into());
    let docked = r#"[{"Id":"a1","Names":["/shop-web-1"],"State":"running","Status":"Up 3 hours (healthy)","Ports":[{"PrivatePort":80,"PublicPort":8080,"Type":"tcp"}],
        "Labels":{"com.docker.compose.project":"shop","com.docker.compose.service":"web","com.docker.compose.container-number":"1"}},
        {"Id":"b2","Names":["/shop-db-1"],"State":"running","Status":"Up 3 hours","Labels":{"com.docker.compose.project":"shop","com.docker.compose.service":"db","com.docker.compose.container-number":"1"}},
        {"Id":"c3","Names":["/notes"],"Image":"notes-server:2","State":"paused","Status":"Up 2 days (Paused)"},
        {"Id":"d4","Names":["/an-old-experiment-with-a-rather-long-name"],"Image":"python:3.14","State":"exited","Status":"Exited (0) 5 weeks ago"}]"#;
    st.docker.engine = smooth_core::docker::Engine::Ready(smooth_core::docker::containers(docked).unwrap_or_default());
    st.journal.day = day;
    st.journal.entry = smooth_core::journal::Entry::parse("# \n\nA long walk by the river before work. The first swallows are back, and the water was so still that they flew twice.\n\nCall Ola about the summer.\n\n## [x](2026-05-14_143208.wav)\n\nremember to ask about the tent and the big map");
    st.journal.seen = Some(String::new());
    st.journal.card = crate::journal::card(&st);
    st.journal.daily = st.journal.card.clone();
    st.drafts.insert(Field::Journal, TextBox::new(&st.journal.entry.text));
    st.drafts.insert(Field::Voice(0), TextBox::new(&st.journal.entry.voices[0].text));
    st.well.add("Stretch every 30 min");
    for (c, m) in st.well.checks.iter_mut().zip([31, 48, 22, 70, 12]) {
        c.gone = m * 60;
    }
    (st.well.glasses, st.well.watched) = (3, 95 * 60);
    st.weather = Some(Weather {
        temp: 17.0,
        feels: 15.4,
        wind: 14.0,
        humidity: 62.0,
        sky: Sky::Partly,
        day: true,
        hours: (0..24).map(|i| (((16 + i) % 24) as u8, 17.0 - i as f32 * 0.4, if i % 5 == 3 { Sky::Rain } else { Sky::Partly }, i as f32 * 7.0 % 60.0)).collect(),
        days: (0..7).map(|i| (day.add(i), 6.0 + i as f32, 15.0 + (i % 3) as f32 * 2.0, [Sky::Partly, Sky::Rain, Sky::Clear][i as usize % 3])).collect(),
    });
    let win = |label: &str, used, left, length| Window { label: label.into(), used, resets_at: utc + left, length };
    let plan = |id: &str, name: &str, maker: &str, windows, ago| Plan { id: id.into(), name: name.into(), maker: maker.into(), windows, seen: utc - ago, spare: 0 };
    st.accounts = vec![
        plan("claude", "Claude", "Claude", vec![win("", 58.0, 7200, 18000), win("", 34.0, 4 * 86400, 7 * 86400)], 0),
        plan("codex", "Codex", "Codex", vec![win("", 81.0, 9000, 18000), win("", 61.0, 2 * 86400, 7 * 86400)], 4000),
    ];
    st.found = crate::jobs::Found { t3: Some(2), own: vec![] };
    st.github = (0..200).map(|i| (day.add(i - 199), [0, 2, 1, 3, 4, 0, 1][(i * i) as usize % 7], (i * i) as u32 % 7 * 2)).map(|(d, l, n)| (d, l, if l == 0 { 0 } else { n.max(1) })).collect();
    for d in 0..7 {
        for (i, a) in ids.iter().enumerate().take(5) {
            st.screen.add(day.add(-d), a, 900 * (5 - i as i64) + d * 700);
        }
    }
    st.recent = vec![("notepad.exe".into(), r"C:\Windows\notepad.exe".into()), ("win.ini".into(), r"C:\Windows\win.ini".into())];
    st.wallpapers = os::wallpaper::choices(12);
    st.towns = vec![];
    st
}

/// The made-up programs that take the most have a window, or they would pass for parts of Windows.
fn own_programs(st: &mut State) {
    let Some(w) = st.wins.first().cloned() else { return };
    let of = |p: &os::stats::Process| os::wins::Win { hwnd: 0, exe: p.exe.clone(), ..w.clone() };
    let new: Vec<_> = st.top.iter().map(of).collect();
    st.wins.extend(new);
}
