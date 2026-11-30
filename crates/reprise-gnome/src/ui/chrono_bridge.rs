//! The two instants that cross between this crate's chrono code and
//! `reprise-core`, which reads time through jiff.
//!
//! // #1385 run 2 removes this: once the device-sync copy and the date
//! // formatting move to `reprise_core::time`, nothing here is chrono any more.

use chrono::{DateTime, Utc};
use reprise_core::time::Timestamp;

/// A chrono instant as core's. An instant outside core's calendar (before the
/// year -9999 or after 9999) reads as the epoch.
pub(crate) fn core_instant(at: DateTime<Utc>) -> Timestamp {
    let nanos = i32::try_from(at.timestamp_subsec_nanos()).unwrap_or_default();
    Timestamp::new(at.timestamp(), nanos).unwrap_or_default()
}

/// A core instant as chrono's.
pub(crate) fn chrono_instant(at: Timestamp) -> DateTime<Utc> {
    let nanos = u32::try_from(at.subsec_nanosecond()).unwrap_or_default();
    DateTime::from_timestamp(at.as_second(), nanos).unwrap_or_default()
}
