//! Civil time: the calendar behind every timestamp the Overwatch writes or reads. Time here
//! orders evidence and stamps records; it never triggers anything (`CLAUDE.md` §2).

use std::fmt;

use crate::error::Result;
use crate::os::clock;

/// A moment as Windows counts it: 100 ns ticks since 1601-01-01 UTC (a FILETIME).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticks(pub u64);

/// Days from 1601-01-01 to 1970-01-01.
const DAYS_1601_TO_1970: i64 = 134_774;
const TICKS_PER_SECOND: u64 = 10_000_000;
const TICKS_PER_DAY: u64 = 86_400 * TICKS_PER_SECOND;

impl Ticks {
    pub fn now() -> Ticks {
        Ticks(clock::now())
    }

    /// The wall clock here at this moment, under the time-zone rules for its own date.
    pub fn local(self) -> Result<LocalTime> {
        let (year, month, day, hour, minute, second) = clock::local_parts(self.0)?;
        Ok(LocalTime {
            year: i64::from(year),
            month: u32::from(month),
            day: u32::from(day),
            hour: u32::from(hour),
            minute: u32::from(minute),
            second: u32::from(second),
        })
    }

    /// Whole seconds on the UTC count: a clock daylight saving never moves.
    pub fn whole_seconds(self) -> u64 {
        self.0 / TICKS_PER_SECOND
    }

    /// This moment plus whole seconds.
    pub fn after_seconds(self, seconds: u64) -> Ticks {
        Ticks(self.0.saturating_add(seconds.saturating_mul(TICKS_PER_SECOND)))
    }

    /// For a file name: `2026-10-25T19-42-50Z`.
    pub fn compact(self) -> String {
        self.to_string()[..19].replace(':', "-") + "Z"
    }
}

impl From<std::time::SystemTime> for Ticks {
    /// A file time as std reports it. Times before 1970 don't occur for the Overwatch's files.
    fn from(time: std::time::SystemTime) -> Ticks {
        let since = time.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        Ticks(DAYS_1601_TO_1970 as u64 * TICKS_PER_DAY + since.as_secs() * TICKS_PER_SECOND + u64::from(since.subsec_nanos() / 100))
    }
}

impl fmt::Display for Ticks {
    /// ISO 8601 in UTC, with all seven fractional digits.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = civil_from_days((self.0 / TICKS_PER_DAY) as i64 - DAYS_1601_TO_1970);
        let within = self.0 % TICKS_PER_DAY;
        let seconds = within / TICKS_PER_SECOND;
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:07}Z",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60,
            within % TICKS_PER_SECOND
        )
    }
}

/// A wall-clock time to the second, as the server's log stamps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl LocalTime {
    /// Seconds on one continuous count, for differences between two local times. Around a
    /// daylight-saving change local times repeat or skip, so a difference across one is off
    /// by the shift (`docs/evidence/conan-run-identity.md`, *verify*).
    pub fn seconds(&self) -> i64 {
        let days = days_from_civil(self.year, self.month, self.day);
        days * 86_400 + i64::from(self.hour * 3600 + self.minute * 60 + self.second)
    }

    /// `10/25/26 19:27:36`, the form of the server's `Log file open` and `Log file closed`.
    pub fn parse_log_stamp(text: &str) -> Option<LocalTime> {
        let (date, time) = text.trim().split_once(' ')?;
        let mut date = date.split('/').map(str::parse::<u32>);
        let (month, day, year) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
        let mut time = time.split(':').map(str::parse::<u32>);
        let (hour, minute, second) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
        let valid = (1..=12).contains(&month) && (1..=31).contains(&day) && year < 100 && hour < 24 && minute < 60 && second < 60;
        valid.then_some(LocalTime { year: 2000 + i64::from(year), month, day, hour, minute, second })
    }

    /// The same form, for writing a stamp the way the server does (the stand-in uses it).
    pub fn log_stamp(&self) -> String {
        format!("{:02}/{:02}/{:02} {:02}:{:02}:{:02}", self.month, self.day, self.year % 100, self.hour, self.minute, self.second)
    }
}

/// Days since 1970-01-01 → (year, month, day), proleptic Gregorian (Howard Hinnant's
/// `civil_from_days`).
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// (year, month, day) → days since 1970-01-01, the inverse of `civil_from_days`.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = i64::from((month + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIX_EPOCH: u64 = 116_444_736_000_000_000;

    fn at_unix(seconds: u64, fraction: u64) -> String {
        Ticks(UNIX_EPOCH + seconds * TICKS_PER_SECOND + fraction).to_string()
    }

    #[test]
    fn formats_as_utc_with_full_resolution() {
        assert_eq!(at_unix(0, 0), "1970-01-01T00:00:00.0000000Z");
        assert_eq!(at_unix(946_684_800, 0), "2000-01-01T00:00:00.0000000Z");
        // 2000 is a leap year: 31 + 29 days after 1 January is 1 March.
        assert_eq!(at_unix(946_684_800 + 60 * 86_400, 0), "2000-03-01T00:00:00.0000000Z");
        assert_eq!(at_unix(946_684_800 + 86_399, 9_999_999), "2000-01-01T23:59:59.9999999Z");
        assert_eq!(Ticks(0).to_string(), "1601-01-01T00:00:00.0000000Z");
        assert_eq!(Ticks(UNIX_EPOCH).compact(), "1970-01-01T00-00-00Z");
    }

    #[test]
    fn days_round_trip_through_the_calendar() {
        for days in [-719_468, -1, 0, 59, 60, 10_957, 20_386, 2_932_896] {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days, "{year}-{month}-{day}");
        }
    }

    #[test]
    fn log_stamps_parse_and_print_the_server_s_way() {
        let stamp = LocalTime::parse_log_stamp("10/25/26 19:27:36").expect("stamp");
        assert_eq!(stamp, LocalTime { year: 2026, month: 10, day: 25, hour: 19, minute: 27, second: 36 });
        assert_eq!(stamp.log_stamp(), "10/25/26 19:27:36");
        for bad in ["", "10/25/26", "13/01/26 00:00:00", "10/25/26 24:00:00", "a/b/c d:e:f"] {
            assert_eq!(LocalTime::parse_log_stamp(bad), None, "{bad}");
        }
        let next = LocalTime::parse_log_stamp("10/26/26 00:00:01").expect("stamp");
        assert_eq!(next.seconds() - stamp.seconds(), 4 * 3600 + 32 * 60 + 25);
    }

    #[test]
    fn local_time_is_the_wall_clock_for_that_date() {
        // Whatever the zone, local and UTC differ by less than a day and by whole minutes.
        let now = Ticks::now();
        let local = now.local().expect("local").seconds();
        let utc = (now.0 / TICKS_PER_SECOND) as i64 - DAYS_1601_TO_1970 * 86_400;
        let offset = local - utc;
        assert!(offset.abs() < 86_400 && offset % 60 == 0, "offset {offset}");
    }
}
