//! Print what the modules see. `cargo run -p smooth-platform --example probe -- wins apps`
use smooth_platform::*;
use std::time::Instant;
fn show<T: std::fmt::Debug>(what: &'static str) -> Post<T> {
    std::sync::Arc::new(move |v| println!("{what}: {v:?}"))
}
fn calm_failed(tx: std::sync::mpsc::Sender<()>) -> Post<()> {
    let tx = std::sync::Mutex::new(tx);
    std::sync::Arc::new(move |_| tx.lock().unwrap().send(()).unwrap())
}
fn wait(ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(ms));
}
fn main() {
    // Started by the task of `task`.
    if std::env::args().nth(1).is_some_and(|a| a == "--count") {
        std::process::exit(40 + std::env::args().nth(2).map_or(0, |r| r.split('|').count() as i32));
    }
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    for a in std::env::args().skip(1) {
        let t = Instant::now();
        println!("== {a}");
        match a.as_str() {
            "sys" => {
                println!("{:?}", util::system_look());
                for m in util::monitors() {
                    println!("{m:?}");
                }
                println!("local-utc {} idle {} name set: {}", util::local_now() - util::now(), util::idle_seconds(), !util::user_name().is_empty());
            }
            "wins" => {
                let l = wins::Lister::default();
                for w in l.list() {
                    println!("{} [{}] {} min={} full={:?}", w.title.chars().take(24).collect::<String>(), w.aumid, w.exe, w.minimized, wins::fullscreen(w.hwnd));
                }
                let t = Instant::now();
                l.list();
                println!("second listing {:?}", t.elapsed());
            }
            "apps" => {
                let v = apps::installed();
                println!("{} apps, {:?}", v.len(), t.elapsed());
                for a in v.iter().step_by((v.len() / 12).max(1)) {
                    println!("{a:?}");
                }
                for a in v.iter().filter(|a| std::env::args().skip(2).any(|n| a.name.to_lowercase().contains(&n.to_lowercase()) || a.target.to_lowercase().contains(&n.to_lowercase()))) {
                    println!("asked for {a:?}");
                }
                println!("games: {:?}", apps::steam().iter().map(|a| &a.name).collect::<Vec<_>>());
                println!("pins: {:#?}", apps::taskbar_pins());
                println!("recent: {}", apps::recent(8).len());
            }
            "icons" => {
                for id in
                    apps::taskbar_pins().into_iter().map(|p| p.id).chain(apps::installed().into_iter().rev().take(std::env::var("ICONS").ok().and_then(|n| n.parse().ok()).unwrap_or(24)).map(|a| a.id))
                {
                    let t = Instant::now();
                    println!("{id}: {:?} {:?}", apps::icon(&id, 64), t.elapsed());
                }
            }
            "audio" => {
                let tx = audio::start(show("sound"));
                let _ = tx.send(audio::Cmd::Watch(true));
                audio::listen(show("levels"));
                wait(700);
                audio::stop_listening();
            }
            // Whether a task passes on its request and gives back a result. Without any rights, and gone afterwards.
            "task" => {
                let name = "Smooth probe";
                errand::register(name, &std::env::current_exe().unwrap(), "--count", false).unwrap();
                for (r, n) in [("x|y|z|w", 44), (r"off|12,34|USB\VID_1&PID_2\8&3&0", 43), ("on|", 42), ("a b", 41)] {
                    let t = std::time::Instant::now();
                    println!("{r}: {:?}, should be {n}, {:?}", errand::run(name, r), t.elapsed());
                }
                errand::forget(name).unwrap();
                println!("afterwards: {:?}; settled: {}", errand::run(name, "x"), errand::settled("Smooth camera"));
                return;
            }
            // Switches one microphone off and on by its name, unless somebody listens to it: `probe allow Steam`.
            "allow" => {
                let name = std::env::args().nth(2).expect("part of a name");
                let look = || audio::inputs_in_detail().into_iter().find(|m| m.1.contains(&name));
                let m = look().expect("no such microphone");
                assert!(m.4.is_empty(), "it is in use");
                println!("off: {}", audio::allow(&m.0, false));
                wait(400);
                println!("still there: {}", look().is_some());
                println!("on: {}", audio::allow(&m.0, true));
                wait(400);
                println!("back: {:?}", look());
                return;
            }
            "listeners" => audio::inputs_in_detail().iter().for_each(|m| println!("{m:?}")),
            // Mutes every microphone for some seconds, unless they are muted or in use, and tells of every change until they are awake.
            "mute" => {
                let (say, hear) = std::sync::mpsc::channel();
                let tx = audio::start(std::sync::Arc::new(move |s: audio::Sound| {
                    let _ = say.send(s.input_muted);
                }));
                let tell = |s| {
                    let (from, long) = (Instant::now(), std::time::Duration::from_secs(s));
                    while let Some(left) = long.checked_sub(from.elapsed()) {
                        if let Ok(m) = hear.recv_timeout(left) {
                            println!("{:>5} ms muted: {m}", from.elapsed().as_millis());
                        }
                    }
                };
                if hear.recv_timeout(std::time::Duration::from_secs(2)) == Ok(false) && audio::listeners().is_empty() {
                    let _ = tx.send(audio::Cmd::MuteInputs(true));
                    tell(6);
                    println!("awake again");
                    let _ = tx.send(audio::Cmd::MuteInputs(false));
                    tell(2);
                } else {
                    println!("muted already or in use, left alone");
                }
            }
            "display" => {
                let tx = display::start(show("display"));
                let _ = tx.send(display::Cmd::Refresh);
                wait(1500);
                println!("would work: {:?}", display::rehearse());
            }
            "media" => {
                let _tx = media::start(show("track"));
                wait(900);
            }
            // A recording to text, with each recogniser: `probe voice file.wav`.
            "voice" => {
                let p = std::path::PathBuf::from(std::env::args().nth(2).expect("a .wav file"));
                println!("{} s, can {}", voice::length(&p), voice::can_transcribe());
                for t in voice::recognisers() {
                    let at = std::time::Instant::now();
                    println!("{:?} in {:?}", voice::with(&t, &p), at.elapsed());
                }
            }
            // Everything but the sound itself: volume zero, and speech only as bytes.
            "calm" => {
                use smooth_core::calm::*;
                let (tx, rx) = std::sync::mpsc::channel();
                let tx = calm_failed(tx);
                let p = calm::start(tx);
                p.send(calm::Cmd::Volume(0.0)).unwrap();
                p.send(calm::Cmd::Play(calm::Source::Made(Maker::new(&Sound::Ocean).unwrap()))).unwrap();
                wait(1500);
                println!("made: failed {}", rx.try_recv().is_ok());
                for f in std::env::args().skip(2) {
                    p.send(calm::Cmd::Play(calm::Source::File(f.clone().into()))).unwrap();
                    wait(2500);
                    println!("{}: failed {}", util::file_stem(&f), rx.try_recv().is_ok());
                }
                println!("voices {:?}", speak::voices());
                for l in ["en", "es"] {
                    let line = speak::Line { text: "Good morning".into(), language: l.into(), slow: true };
                    println!("{l}: {:?}", speak::sound(&line).and_then(|s| s.Size()));
                }
                return;
            }
            // The same recording to Whisper, which is installed first if it is not: `probe whisper file.wav`. Set `SMOOTH_HOME`.
            "whisper" => {
                if !whisper::ready() {
                    println!("installed: {:?}", whisper::install(|_| {}));
                }
                let p = std::path::PathBuf::from(std::env::args().nth(2).expect("a .wav file"));
                println!("{:?}", whisper::transcribe(&p));
                return;
            }
            "mic" => println!("ready without listening: {:?}", voice::ready()),
            "video" => unsafe {
                use windows::Win32::System::Power::*;
                println!("screen held {}, watching {}", media::screen_held(), media::watching());
                SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED);
                println!("held by this program: {}", media::screen_held());
                SetThreadExecutionState(ES_CONTINUOUS);
                println!("let go: {}", media::screen_held());
            },
            "net" => {
                let tx = net::start(show("net"));
                let _ = tx.send(net::Cmd::Scan);
                wait(4000);
            }
            "power" => {
                println!("{:?} {:?}", power::battery(), power::mode());
                println!("{:?}", power::plans());
                let tx = power::brightness(show("screens"));
                let _ = tx.send(power::Cmd::Refresh);
                wait(2500);
            }
            "stats" => {
                let mut s = stats::Sampler::default();
                s.sample();
                s.top(5, false);
                wait(500);
                let t = Instant::now();
                println!("{:?} in {:?}", s.sample(), t.elapsed());
                let t = Instant::now();
                println!("{:#?} in {:?}", s.top(4, false), t.elapsed());
            }
            "clip" => println!(
                "{}",
                match clipboard::read(0) {
                    Some(clipboard::Clip::Text(t)) => format!("text, {} characters", t.chars().count()),
                    Some(clipboard::Clip::Files(f)) => format!("{} files", f.len()),
                    Some(clipboard::Clip::Image(p)) => format!("{p:?}"),
                    Some(clipboard::Clip::Png(b)) => format!("PNG, {} bytes", b.len()),
                    None => "nothing".into(),
                }
            ),
            "notes" => {
                let _tx = notify::start(std::sync::Arc::new(|e| match e {
                    notify::Event::Denied => println!("denied"),
                    notify::Event::All(v, new) => println!("{} notes from {:?}, new {new:?}", v.len(), v.iter().map(|n| &n.app).collect::<Vec<_>>()),
                }));
                wait(2500);
            }
            "files" => {
                for q in ["smooth", "zdj", "pdf"] {
                    let t = Instant::now();
                    let r = files::search(q, 8);
                    println!("{q}: {:?} in {:?}", r.map(|v| v.len()), t.elapsed());
                }
            }
            "tidy" => util::give_back(),
            // Time to look at the process from outside.
            "pause" => wait(4000),
            "tray" => {
                let (tx, rx) = std::sync::mpsc::channel();
                tray::start(std::sync::Arc::new(move |e| {
                    let _ = tx.send(e);
                }));
                wait(3000);
                tray::stop();
                let last = rx.try_iter().filter_map(|e| if let tray::Event::Icons(v) = e { Some(v) } else { None }).last().unwrap_or_default();
                for i in last {
                    let exe = util::process_path(tray::owner_pid(&i)).unwrap_or_default();
                    println!("{} uid={} hidden={} of windows={} picture={}", exe.rsplit('\\').next().unwrap_or(""), i.uid, i.hidden, i.of_windows(), i.image.is_some());
                }
            }
            "wall" => {
                let p = wallpaper::current(100, 100);
                if let wallpaper::Picture::File(f) = &p {
                    println!("{f}");
                }
                let mut x = wallpaper::pixels(&p, 320, 180);
                println!("accent {:?}", smooth_core::color::accent(&x.rgba()).map(|c| c.hex()));
                x.blur(8);
                println!("{} choices", wallpaper::choices(60).len());
            }
            "web" => println!("{:?}", web::get("https://api.open-meteo.com/v1/forecast?latitude=52&longitude=21&current=temperature_2m").map(|t| t.len())),
            // How many, not which.
            "marks" => {
                for (i, s) in bookmarks::all().iter().enumerate() {
                    println!("{i}: {}, {} at the top, {} links", s.browser, s.marks.len(), smooth_core::bookmarks::count(&s.marks));
                }
            }
            // Looks for a GIF, and lets it stand in a corner of the screen for a moment.
            "gifs" => {
                use smooth_core::gifs::{answer, ask, Kind, Source};
                use windows::Win32::Foundation::POINT;
                use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, WindowFromPoint};
                let (code, s) = web::ask(&ask(Source::Commons, Kind::Gifs, "", "newton cradle", 0, false), &[], None).unwrap_or_default();
                let (found, more) = answer(Source::Commons, &s).unwrap_or_default();
                println!("{code}, {} found, more: {more}, in {:?}", found.len(), t.elapsed());
                // The search may be too busy; what comes after it can be tried all the same.
                let known = smooth_core::gifs::own("https://commons.wikimedia.org/wiki/Special:FilePath/Newtons%20cradle.gif");
                let found = if found.is_empty() { known.into_iter().collect() } else { found };
                let mut last = None;
                for g in found.iter().take(4) {
                    let t = Instant::now();
                    let Ok(b) = web::fetch(&g.small, 6 << 20, |_| ()) else { continue };
                    let (size, took) = (b.len(), t.elapsed());
                    let film = image::film(b.clone(), 180, 14).unwrap_or_default();
                    println!("{}: {size} bytes in {took:?}, {} frames, with them {:?}", g.title, film.len(), t.elapsed());
                    if film.len() > 1 {
                        last = Some(b);
                    }
                }
                let (Some(bytes), Some(m)) = (last, util::monitors().into_iter().find(|m| m.primary)) else { return };
                let (x, y) = (m.x + m.w - 260, m.y + 60);
                let who = || unsafe {
                    let mut c = [0u16; 64];
                    let n = GetClassNameW(WindowFromPoint(POINT { x: x + 80, y: y + 40 }), &mut c);
                    String::from_utf16_lossy(&c[..n as usize])
                };
                println!("under the point before: {}", who());
                let f = float::Floats::start(show("float"));
                f.send(float::Cmd::Put(float::Show { id: 1, bytes, x, y, w: 200, fade: 100, loose: false }));
                wait(1500);
                println!("while it is fixed: {}", who());
                f.send(float::Cmd::Loose(1, true));
                wait(700);
                println!("while it is loose: {}", who());
                f.send(float::Cmd::Loose(1, false));
                wait(700);
                println!("fixed again: {}", who());
                f.send(float::Cmd::Remove(1));
                wait(300);
                println!("taken away: {}", who());
            }
            // Only listens, unless it is given the id of a container and an order for it.
            "docker" => {
                use smooth_core::docker::Order::*;
                let a: Vec<String> = std::env::args().skip(2).collect();
                let w = docker::watch(std::sync::Arc::new(|e: smooth_core::docker::Engine| println!("{:?}", e.all().iter().map(|c| (&c.id[..4], c.life, &c.status, c.port)).collect::<Vec<_>>())));
                std::thread::sleep(std::time::Duration::from_secs(2));
                if let [id, orders @ ..] = &a[..] {
                    for o in orders {
                        let what = match o.as_str() {
                            "start" => Start,
                            "stop" | "stop!" => Stop,
                            "restart" => Restart,
                            _ => Resume,
                        };
                        let t = std::time::Instant::now();
                        println!("{o}: {:?} in {:?}", docker::carry_out(id, what, o.ends_with('!')), t.elapsed());
                        std::thread::sleep(std::time::Duration::from_secs(1));
                    }
                }
                drop(w);
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
            // Only listens; it switches nothing.
            "vpn" => {
                println!("its window is there: {}", vpn::running());
                let w = vpn::watch(std::sync::Arc::new(|(s, r)| println!("{s:?} {r:?}")));
                std::thread::sleep(std::time::Duration::from_secs(3));
                drop(w);
            }
            "tube" => {
                use smooth_core::services as s;
                for who in ["@LofiGirl", "@NASA", "@nobody-has-this-name-0000"] {
                    let page = web::get_until(&s::channel_page(who).unwrap(), |b| b.len() > 1 << 20);
                    let Some(c) = page.ok().and_then(|p| s::channel(&p)) else {
                        println!("{who}: not found");
                        continue;
                    };
                    let list = |b| web::get(&s::feed_url(&c.id, b)).map(|x| s::clips(&x)).unwrap_or_default();
                    let mut read = 0;
                    let page = web::get_until(&format!("https://www.youtube.com/channel/{}/live", c.id), |b| {
                        read = b.len();
                        b.len() > 850_000 && b.len() % 4 == 0 && s::live(&String::from_utf8_lossy(b)).is_some()
                    });
                    println!("{c:?}: {} videos, {} broadcasts, {:?} after {read} bytes", list(false).len(), list(true).len(), page.ok().and_then(|p| s::live(&p)));
                }
            }
            "twitch" => println!("{:?}", web::ask("https://id.twitch.tv/oauth2/device", &[("X-Test", "1")], Some("client_id=nobodyatall000000000&scopes=user%3Aread%3Afollows"))),
            // Beside the screens, so that it is in nobody's way.
            "page" => {
                let l = webview::Look {
                    name: "A page".into(),
                    url: "https://example.com/".into(),
                    home: std::env::temp_dir().join("smooth-probe-page"),
                    at: (-9000, 100, 700, 500),
                    dark: true,
                    on_top: false,
                };
                webview::open(
                    l,
                    std::sync::Arc::new(|e| {
                        println!(
                            "{}",
                            match e {
                                webview::Event::Opened => "opened".into(),
                                webview::Event::Closed(s) => format!("closed {s:?}"),
                                webview::Event::Failed => "failed".to_string(),
                            }
                        )
                    }),
                );
                std::thread::sleep(std::time::Duration::from_secs(9));
                webview::close();
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            "privacy" => {
                privacy::watch(show("in use"));
                wait(200);
                println!("cameras: {:?}, last refusal {:?}", camera::state(), camera::latest(86_400_000));
            }
            _ => println!("unknown"),
        }
        println!("   {:?}", t.elapsed());
    }
}
