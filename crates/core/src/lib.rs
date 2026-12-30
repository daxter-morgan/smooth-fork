//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod bookmarks;
pub mod calc;
pub mod calm;
pub mod chance;
pub mod codes;
pub mod config;
pub mod date;
pub mod docker;
pub mod due;
pub mod edit;
pub mod feeds;
pub mod gif;
pub mod gifs;
pub mod i18n;
pub mod ics;
pub mod ink;
pub mod islands;
pub mod journal;
pub mod layout;
pub mod notice;
pub mod pet;
pub mod psyche;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod search;
pub mod services;
pub mod stash;
pub mod store;
pub mod tasks;
pub mod toast;
pub mod tongue;
pub mod usage;
pub mod wellness;
pub mod when;

pub use smooth_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Smooth";
