//! What the islands are called, what each is for, and which of them a new user starts with.
use crate::config::{Bar, Config, Island};
use crate::i18n::tr;

/// How the installer hands a choice to the program: after `--install`, followed by `to_word`.
pub const OPTION: &str = "--islands";
/// The islands of somebody who has not chosen any.
pub const STARTERS: [Island; 6] = [Island::System, Island::Av, Island::Wellness, Island::Journal, Island::Calm, Island::Randomizer];

pub fn name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::System => tr("System monitor"),
        Island::Av => tr("Audio and video"),
        Island::Wellness => tr("Wellness"),
        Island::Events => tr("Events"),
        Island::Journal => tr("Journal"),
        Island::Language => tr("Language"),
        Island::Calm => tr("Meditation"),
        Island::Bookmarks => tr("Bookmarks"),
        Island::Gifs => tr("GIFs"),
        Island::Randomizer => tr("Randomizer"),
        Island::Pet => tr("Pet"),
        Island::Cameras => tr("Cameras"),
        Island::Twitch => "Twitch",
        Island::Youtube => "YouTube",
        Island::Vpn => "ExpressVPN",
        Island::Docker => "Docker",
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::Startup => tr("Startup apps"),
        Island::Container(_) => tr("Container"),
    }
}
/// What it is for, in one line.
pub fn about(i: Island) -> &'static str {
    match i {
        Island::Status => tr("The weather, quick settings, the date and the time"),
        Island::Pill => tr("Music, search, notes and timers in the middle of the bar"),
        Island::Apps => tr("Open and pinned programs"),
        Island::System => tr("Load of the processor, memory, disks and network"),
        Island::Av => tr("Speakers, microphone, camera and screens, with off switches"),
        Island::Wellness => tr("Sitting time, screen time, and reminders to drink water"),
        Island::Events => tr("Reminders for what comes round, such as an oil change"),
        Island::Journal => tr("A page for every day, written or spoken"),
        Island::Language => tr("A sentence in the language you are learning, read aloud"),
        Island::Calm => tr("Calming sounds: noise, waves, rain and tones"),
        Island::Bookmarks => tr("The bookmarks of all your browsers in one place"),
        Island::Gifs => tr("Finds GIFs and pictures to copy or to keep on the screen"),
        Island::Randomizer => tr("A wheel, dice, a coin, cards and passwords"),
        Island::Pet => tr("A pet to feed, rub and play with"),
        Island::Cameras => tr("The web pages of your Ring or Blink cameras"),
        Island::Twitch => tr("Which channels you follow are live (needs a Twitch sign-in)"),
        Island::Youtube => tr("New videos and live streams of channels you choose"),
        Island::Vpn => tr("Switches ExpressVPN on and off, if it is installed"),
        Island::Docker => tr("Starts and stops the containers of Docker Desktop"),
        Island::Ai => tr("How much of your AI plans is left"),
        Island::Github => tr("Your activity on GitHub"),
        Island::ScreenTime => tr("How long you used which program today"),
        Island::Wallpaper => tr("Changes the wallpaper"),
        Island::Startup => tr("A link to the programs that start with Windows"),
        Island::Container(_) => tr("Keeps other islands behind one name"),
    }
}

/// Those that can be chosen: the starters first, then the rest.
pub fn choices() -> Vec<Island> {
    let rest = Island::ALL.iter().copied().filter(|i| i.loose() && !STARTERS.contains(i));
    STARTERS.into_iter().chain(rest).collect()
}
/// A choice in one word, to hand from the installer to the program, and back again. What is unknown is left out.
pub fn to_word(v: &[Island]) -> String {
    v.iter().map(|i| String::from(*i)).collect::<Vec<_>>().join(",")
}
pub fn from_word(s: &str) -> Vec<Island> {
    s.split(',').filter_map(|n| Island::try_from(n.trim().to_string()).ok()).filter(|i| i.loose()).collect()
}
/// The bar with these, before what is always there.
pub fn order(chosen: &[Island]) -> Vec<Island> {
    let mut v: Vec<Island> = choices().into_iter().filter(|i| chosen.contains(i)).collect();
    v.extend([Island::Status, Island::Pill, Island::Apps]);
    v
}
/// The first settings of somebody who chose these.
pub fn first(chosen: &[Island]) -> Config {
    Config { bar: Bar { order: order(chosen), ..Bar::default() }, ..Config::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn without_a_choice_there_are_the_starters() {
        let c = Config::parse("");
        assert_eq!(c.bar.order, order(&STARTERS));
        assert_eq!(Island::ALL.iter().filter(|i| i.loose() && c.bar.has(**i)).count(), STARTERS.len());
        // Who has arranged the bar before keeps what is there.
        let old = "[bar]\norder = [\"pet\", \"ai\", \"status\", \"pill\", \"apps\"]\n";
        assert!(Config::parse(old).bar.has(Island::Pet) && Config::parse(old).bar.has(Island::Ai));
    }
    #[test]
    fn a_choice_arrives_as_it_was_made() {
        for v in [vec![], vec![Island::Pet], choices()] {
            assert_eq!(from_word(&to_word(&v)), v);
            let c = first(&v);
            // Read back, nothing that was not chosen is offered again.
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert!(choices().iter().all(|i| c.bar.has(*i) == v.contains(i)));
        }
        assert_eq!(from_word("pet, nonsense,pill,container-3,,av"), [Island::Pet, Island::Av]);
    }
    #[test]
    fn everything_can_be_chosen_once_and_says_what_it_is() {
        let v = choices();
        assert_eq!(v.len(), Island::ALL.iter().filter(|i| i.loose()).count());
        assert!(v.iter().all(|i| !about(*i).is_empty() && about(*i).chars().count() <= 62));
    }
}
