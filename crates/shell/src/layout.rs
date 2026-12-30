//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island, Side};
use smooth_core::layout::{fit_apps, grow, row, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
/// So many islands an open container shows before others have to leave the bar.
const FEW: usize = 3;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::H + MARGIN * 2.0 - 4.0;

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in what of `ctx` depends on the room there is.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let order = &st.cfg.bar.order;
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let wide = bar::expanded(st);
    (ctx.metrics, ctx.expanded, ctx.tight) = (st.cfg.bar.metrics.len(), wide.len(), false);
    ctx.inside = st.cfg.bar.containers.iter().filter(|c| c.open).map(|c| c.items.len()).max().unwrap_or(0);
    let mut items: Vec<_> = order.iter().map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
    let holder = |i: Island| st.cfg.bar.holder(i).map_or(i, |c| Island::Container(c.id));
    let holds_system = |i: Island| i == Island::System || matches!(i, Island::Container(_)) && holder(Island::System) == i;
    // The apps take what the others leave.
    let n = st.tasks.len();
    let line = bar::divide(st);
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let (least, room) = (10.0 + bar::SLOT + line, ctx.w - MARGIN * 2.0 - others);
        ctx.apps = fit_apps(n, bar::SLOT, least, room);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Names go first, but not of those that are to show everything.
        if !ctx.tight {
            ctx.tight = true;
            items.iter_mut().filter(|i| i.kind != Island::Apps).for_each(|i| i.w = bar::size(st, sh, *ctx, i.kind).0);
            continue;
        }
        // Then their details, one island after the other.
        if ctx.expanded > 0 {
            ctx.expanded -= 1;
            let less = holder(wide[ctx.expanded]);
            let w = bar::size(st, sh, *ctx, less).0;
            items.iter_mut().filter(|i| i.kind == less && i.kind != Island::Apps).for_each(|i| i.w = w);
            // That may have made room for the names again.
            let loose = Ctx { tight: false, ..*ctx };
            let named: Vec<_> = items.iter().map(|i| if i.kind == Island::Apps { 0.0 } else { bar::size(st, sh, loose, i.kind).0 }).collect();
            let others: f32 = items.iter().zip(&named).filter(|x| x.0.kind != Island::Apps).map(|x| x.1 + GAP).sum();
            let room = ctx.w - MARGIN * 2.0 - others;
            if room >= least && fit_apps(n, bar::SLOT, least, room) >= n.min(4) {
                ctx.tight = false;
                items.iter_mut().zip(named).for_each(|(i, w)| i.w = w);
            }
            continue;
        }
        // Containers show a few islands at a time, and the others stay on the bar as long as there are three.
        let boxed = |i: Island| matches!(i, Island::Container(_));
        let alone = items.iter().all(|i| i.kind.fixed() || boxed(i.kind));
        if ctx.inside > if alone { 1 } else { FEW } {
            ctx.inside -= 1;
            items.iter_mut().filter(|i| boxed(i.kind)).for_each(|i| i.w = bar::size(st, sh, *ctx, i.kind).0);
            continue;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first. Containers go
        // last, or nobody could shut them again.
        let far = |i: &Item<Island>| (!boxed(i.kind), order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid));
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        // The system island gets shorter first.
        if holds_system(out) && ctx.metrics > 1 {
            ctx.metrics -= 1;
            let w = bar::size(st, sh, *ctx, out).0;
            items.iter_mut().filter(|i| i.kind == out).for_each(|i| i.w = w);
            continue;
        }
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    // Words on the pill may use what is free, but nobody has to go for them.
    if let Some(w) = bar::word_width(st, sh) {
        let free = ctx.w - MARGIN * 2.0 - items.iter().map(|i| i.w + GAP).sum::<f32>() + GAP;
        for i in items.iter_mut().filter(|i| i.kind == Island::Pill) {
            i.w = w.min(i.w + free.max(0.0)).max(i.w).floor();
        }
    }
    let mut placed = row(&items, ctx.w, GAP, MARGIN, st.cfg.bar.align.share());
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        let with = |hold| grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
        // At a side of the screen there is room only away from it. If there is not enough, the pill and the apps matter most.
        let aside = Some(st.cfg.bar.align).filter(|a| *a != Side::Center).map(|a| with(a.share())).filter(|v| v.len() == placed.len());
        placed = aside.unwrap_or_else(|| with(hold));
    }
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let place = |p: Placed<Island>| {
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ => bar::H,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { ctx.h - MARGIN - h } else { MARGIN }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - MARGIN - bar::H;
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom) - gap - s.1 } else { from.bottom().max(MARGIN + bar::H) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    if if bottom { y > ctx.h - STRIP } else { y < STRIP } {
        return above(st, ctx, rect(x, if bottom { ctx.h - STRIP } else { STRIP }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false };
        (Ctx { apps: 0, metrics: 4, expanded: 0, inside: 0, tight: false, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn the_bar_stands_where_it_is_told() {
        let sh = shared();
        for (side, w) in [Side::Left, Side::Center, Side::Right].into_iter().flat_map(|s| [(s, 1920.0), (s, 1080.0)]) {
            let (mut ctx, mut st) = screen(w, 1080.0);
            st.cfg.bar.align = side;
            let rest = islands(&st, &sh, &mut ctx, None);
            let (first, last) = (rest[0].1.x, w - rest[rest.len() - 1].1.right());
            match side {
                Side::Left => assert!(first == MARGIN && last > first, "{first} {last}"),
                Side::Center => assert!((first - last).abs() <= 1.0, "{first} {last}"),
                Side::Right => assert!((last - MARGIN).abs() <= 1.0 && first > last, "{first} {last}"),
            }
            for i in [Island::Status, Island::Pill] {
                let v = islands(&st, &sh, &mut ctx, Some((i, (456.0, 700.0))));
                assert!(v.iter().all(|x| x.1.x >= 0.0 && x.1.right() <= w), "{side:?} {i:?} {v:?}");
                assert!([i, Island::Pill].iter().all(|k| v.iter().any(|x| x.0 == *k)), "{side:?} {i:?} {v:?}");
            }
        }
    }
    #[test]
    fn words_of_smooth_cover_no_island() {
        use crate::state::{To, Toast};
        let sh = shared();
        let later = std::time::Instant::now() + std::time::Duration::from_secs(600);
        for w in [2560.0, 1920.0, 1366.0, 1080.0, 800.0] {
            for body in ["", "4:29 PM", "It runs as administrator, so Windows does not let others move it."] {
                let (mut ctx, mut st) = screen(w, 1080.0);
                st.cfg.bar.order = Island::ALL.to_vec();
                let was = islands(&st, &sh, &mut ctx, None);
                let note = smooth_platform::notify::Note { id: 0, app: smooth_core::APP.into(), aumid: String::new(), title: "Copied".into(), body: body.into(), at: 0, face: None };
                st.toast = Some(Toast { note, until: later, to: To::Sender });
                let is = islands(&st, &sh, &mut ctx, None);
                assert!(was.iter().map(|x| x.0).eq(is.iter().map(|x| x.0)), "someone had to go on {w}");
                assert!(is.windows(2).all(|p| p[0].1.right() <= p[1].1.x), "{is:?} on {w}");
                assert!(is.iter().all(|x| x.1.h == bar::H && x.1.x >= 0.0 && x.1.right() <= w), "{is:?} on {w}");
            }
        }
    }
    #[test]
    fn start_opens_above_its_button() {
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (1280.0, 600.0)] {
            for edge in [Edge::Bottom, Edge::Top] {
                let (ctx, mut st) = screen(w, h);
                st.cfg.bar.edge = edge;
                let y = if edge == Edge::Bottom { h - MARGIN - bar::H / 2.0 } else { MARGIN + bar::H / 2.0 } - 16.0;
                for x in [20.0, w / 2.0, w - 60.0] {
                    let from = rect(x, y, 36.0, 32.0);
                    let r = above(&st, ctx, from, crate::views::size(&st, &shared(), ctx, &crate::state::What::Start), 10.0);
                    assert!(r.x <= from.x && r.right() >= from.right(), "{r:?} over {from:?}");
                    assert!(r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                    assert!(if edge == Edge::Bottom { r.bottom() <= from.y } else { r.y >= from.bottom() }, "{r:?} covers {from:?}");
                }
            }
        }
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = Island::ALL.to_vec();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn an_open_container_never_leaves_and_shows_what_fits() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = vec![Island::Github, Island::Status, Island::Pill, Island::Apps];
        let id = st.cfg.bar.add_container("Everything".into());
        let who = Island::Container(id);
        let all: Vec<_> = Island::ALL.iter().copied().filter(|i| i.loose() && *i != Island::Github).collect();
        all.iter().for_each(|i| st.cfg.bar.stow(id, *i));
        let look = |st: &State, w: f32| {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(st, &sh, &mut ctx, None);
            assert!(v.iter().all(|x| x.1.x >= 0.0 && x.1.right() <= w), "{v:?} on {w}");
            (v.iter().find(|x| x.0 == who).map(|x| x.1.w), ctx.inside, v.iter().any(|x| x.0 == Island::Github))
        };
        let (mut seen, mut wide) = (vec![], 0.0f32);
        for w in [1080.0, 1366.0, 1920.0, 2560.0, 8000.0] {
            let (there, n, _) = look(&st, w);
            assert!(there.is_some() && n >= 1, "on {w}");
            seen.push(n);
            wide = there.unwrap();
        }
        assert!(seen.is_sorted() && *seen.last().unwrap() == all.len(), "{seen:?}");
        assert!(look(&st, 1920.0).2, "the others stay too");
        st.cfg.bar.container_mut(id).unwrap().open = false;
        let shut = look(&st, 1920.0);
        assert!(shut.0.unwrap() < 200.0 && wide > 1500.0 && shut.2, "{shut:?}");
    }
    #[test]
    fn details_go_one_island_after_the_other() {
        use smooth_core::config::View;
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = vec![Island::System, Island::Av, Island::Status, Island::Pill, Island::Apps];
        let width = |st: &State, w: f32, i: Island| {
            let mut ctx = screen(w, 900.0).0;
            islands(st, &sh, &mut ctx, None).iter().find(|x| x.0 == i).map_or(0.0, |x| x.1.w)
        };
        let usual = [Island::System, Island::Status].map(|i| width(&st, 3000.0, i));
        for i in [Island::System, Island::Av, Island::Status] {
            st.cfg.bar.set_view(i, View::Expanded);
        }
        let full = [Island::System, Island::Status].map(|i| width(&st, 3000.0, i));
        assert!(full[0] > usual[0] && full[1] > usual[1]);
        // Somewhere in between the far one has given way and the near one has not.
        assert!((800..3000).step_by(20).any(|w| width(&st, w as f32, Island::System) == usual[0] && width(&st, w as f32, Island::Status) == full[1]));
        for i in [Island::System, Island::Status] {
            st.cfg.bar.set_view(i, View::Minimal);
            assert!(width(&st, 3000.0, i) < usual[usize::from(i == Island::Status)]);
        }
    }
    #[test]
    fn every_view_makes_a_difference() {
        use smooth_core::config::{Deck, View};
        // Without COM of its own it borrows that of another test, and crashes once that one is over.
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let sh = shared();
        // With plenty to show, without anything at all, and without the cards.
        let mut plain = screen(0.0, 0.0).1;
        plain.cfg.general.cards = Deck::None;
        plain.cfg.journal.word = false;
        for (name, mut st) in [("full", crate::render::demo(true, None, None)), ("empty", screen(0.0, 0.0).1), ("plain", plain)] {
            let id = st.cfg.bar.add_container("Things".into());
            st.cfg.bar.stow(id, Island::Calm);
            st.cfg.bar.container_mut(id).unwrap().open = false;
            for i in Island::ALL.iter().copied().filter(|i| *i != Island::Calm).chain([Island::Container(id), Island::Calm]) {
                if i == Island::Calm {
                    st.cfg.bar.drop_container(id);
                }
                st.cfg.bar.order = vec![i, Island::Pill, Island::Apps];
                let widths: Vec<f32> = bar::views(i)
                    .iter()
                    .map(|v| {
                        st.cfg.bar.views.clear();
                        st.cfg.bar.set_view(i, *v);
                        let mut ctx = screen(6000.0, 900.0).0;
                        ctx.expanded = usize::from(*v == View::Expanded);
                        bar::size(&st, &sh, ctx, i).0
                    })
                    .collect();
                assert!(widths.windows(2).all(|w| w[1] >= w[0] + 12.0), "{name}: {i:?} {widths:?}");
            }
        }
    }
    #[test]
    fn the_system_island_gets_shorter_before_it_goes() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.metrics = smooth_core::config::Metric::ALL.to_vec();
        let mut seen = vec![];
        for w in (600..2000).step_by(20) {
            let mut ctx = screen(w as f32, 900.0).0;
            let there = islands(&st, &sh, &mut ctx, None).iter().any(|i| i.0 == Island::System);
            seen.push(if there { ctx.metrics } else { 0 });
        }
        assert!(seen.is_sorted() && (0..=4).all(|n| seen.contains(&n)), "{seen:?}");
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
