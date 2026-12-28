//! What the sign-in window is on every system. `linux-signin` has this file too.

use std::time::Duration;

pub const START: &str = "https://accounts.google.com/ServiceLogin?service=youtube&prompt=select_account&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3D%252F";

/// What the window's process ends with, when it isn't 0.
pub const REFUSED: i32 = 3;
pub const LATE: i32 = 4;
/// How long youtube.com's page gets to renew the session: when there is nothing to renew, it doesn't say so.
pub const SETTLE: Duration = Duration::from_secs(12);
/// How long it gets to open, unseen.
pub const OPENS: Duration = Duration::from_secs(40);
