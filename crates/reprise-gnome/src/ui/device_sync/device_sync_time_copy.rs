use super::device_sync_strings::{
    formatted, text, DAYS_AGO, HOURS_AGO, JUST_NOW, MINUTES_AGO, VERIFIED_AGO,
};
use reprise_core::time::{minutes_between, Timestamp};

pub fn relative_time(now: Timestamp, then: Timestamp) -> String {
    let minutes = minutes_between(then, now).max(0);
    if minutes < 1 {
        text(JUST_NOW)
    } else if minutes < 60 {
        formatted(MINUTES_AGO, &[("minutes", &minutes.to_string())])
    } else if minutes < 24 * 60 {
        formatted(HOURS_AGO, &[("hours", &(minutes / 60).to_string())])
    } else {
        formatted(DAYS_AGO, &[("days", &(minutes / (24 * 60)).to_string())])
    }
}

pub fn verified_ago(now: Timestamp, verified_at: Timestamp) -> String {
    let time = relative_time(now, verified_at);
    formatted(VERIFIED_AGO, &[("time", &time)])
}
