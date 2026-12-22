//! The time, and the time zone that Windows uses.

use std::time::Duration;

use ::windows::Win32::Foundation::SYSTEMTIME;
use ::windows::Win32::System::Time::{
    SystemTimeToTzSpecificLocalTimeEx, TzSpecificLocalTimeToSystemTimeEx,
};
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

use super::Windows;
use crate::os::Clock;

impl Clock for Windows {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }

    fn local_to_utc(&self, local: PrimitiveDateTime) -> OffsetDateTime {
        let mut utc = SYSTEMTIME::default();
        // SAFETY: the function reads one time and writes another one. Without a time zone it takes
        // the one that is set, with the rules of that year.
        let done = unsafe { TzSpecificLocalTimeToSystemTimeEx(None, &to_windows(local), &mut utc) };
        let utc = done.ok().and_then(|()| from_windows(&utc));
        shifted(local, utc).assume_utc()
    }

    fn utc_to_local(&self, utc: OffsetDateTime) -> PrimitiveDateTime {
        let utc = utc.to_offset(UtcOffset::UTC);
        let utc = PrimitiveDateTime::new(utc.date(), utc.time());
        let mut local = SYSTEMTIME::default();
        // SAFETY: as above.
        let done = unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &to_windows(utc), &mut local) };
        shifted(utc, done.ok().and_then(|()| from_windows(&local)))
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// Windows cuts the time to milliseconds, so the rest comes from the original. If Windows does not
/// know the time, for example in the year 1500, it stays as it is.
fn shifted(
    original: PrimitiveDateTime,
    by_windows: Option<PrimitiveDateTime>,
) -> PrimitiveDateTime {
    let Some(new) = by_windows else {
        return original;
    };
    let rest = original.nanosecond() % 1_000_000;
    new + Duration::from_nanos(rest.into())
}

fn to_windows(time: PrimitiveDateTime) -> SYSTEMTIME {
    SYSTEMTIME {
        wYear: time.year().try_into().unwrap_or(0),
        wMonth: u8::from(time.month()).into(),
        wDayOfWeek: time.weekday().number_days_from_sunday().into(),
        wDay: time.day().into(),
        wHour: time.hour().into(),
        wMinute: time.minute().into(),
        wSecond: time.second().into(),
        wMilliseconds: time.millisecond(),
    }
}

fn from_windows(time: &SYSTEMTIME) -> Option<PrimitiveDateTime> {
    let byte = |number: u16| u8::try_from(number).ok();
    let month = Month::try_from(byte(time.wMonth)?).ok()?;
    let date = Date::from_calendar_date(time.wYear.into(), month, byte(time.wDay)?).ok()?;
    let [hour, minute, second] = [time.wHour, time.wMinute, time.wSecond].map(byte);
    let time = Time::from_hms_milli(hour?, minute?, second?, time.wMilliseconds).ok()?;
    Some(PrimitiveDateTime::new(date, time))
}
