//! The clock of the PC. In step 2 the one of core takes its place.

use std::time::Duration;

use raswitcher_core::os::Clock;
use time::{OffsetDateTime, PrimitiveDateTime, UtcOffset};

pub struct PcClock {
    offset: UtcOffset,
    /// Moves today's date forward.
    ahead: time::Duration,
}

impl PcClock {
    pub fn new(days_ahead: i64) -> Self {
        Self {
            // Linux tells the time zone only while the program has a single thread.
            offset: UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC),
            ahead: time::Duration::days(days_ahead),
        }
    }
}

impl Clock for PcClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc() + self.ahead
    }

    fn local_to_utc(&self, local: PrimitiveDateTime) -> OffsetDateTime {
        local.assume_offset(self.offset)
    }

    fn utc_to_local(&self, utc: OffsetDateTime) -> PrimitiveDateTime {
        let local = utc.to_offset(self.offset);
        PrimitiveDateTime::new(local.date(), local.time())
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }
}
