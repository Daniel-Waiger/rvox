//! Time stamps in RFC 3339 form (UTC), without an external crate.

use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since 1970-01-01 00:00:00 UTC (0 when the computer clock is set before 1970).
pub(crate) fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The current time as RFC 3339 text in UTC, for example `2026-12-25T07:00:00Z`.
pub fn now_rfc3339() -> String {
    rfc3339_from_unix(unix_now())
}

/// RFC 3339 text (UTC) of a time given as seconds since 1970-01-01 00:00:00 UTC.
/// Leap seconds are not counted (as in Unix time).
///
/// Formula: `days = seconds / 86400` (whole days; one day has 24 * 60 * 60 seconds),
/// `rest = seconds - days * 86400`, `hour = rest / 3600`, `minute = (rest / 60) % 60`,
/// `second = rest % 60` (`/` drops the fraction, `%` is the remainder). The calendar date
/// of `days` comes from [`date_from_days`].
///
/// Example: 90061 seconds is 1 day and 3661 seconds, so `1970-01-02T01:01:01Z`.
pub fn rfc3339_from_unix(seconds: u64) -> String {
    let days = seconds / 86_400;
    let rest = seconds % 86_400;
    let (year, month, day) = date_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, (rest / 60) % 60, rest % 60)
}

/// Calendar date (year, month 1..=12, day 1..=31) of the day that is `days` days after
/// 1970-01-01.
///
/// The calendar rule: a year has 365 days. A year that divides by 4 has one more day
/// (29 February), except a year that divides by 100, which has not, except a year that
/// divides by 400, which has. So 2024 and 2000 are leap years, 2023 and 2100 are not.
///
/// The trick of the computation: count years as starting on 1 March. Then 29 February is
/// the LAST day of such a year and does not shift the months before it. The pattern of
/// leap years repeats every 400 years = 400 * 365 + 97 = 146097 days (one such block is
/// an "era").
///
/// The formulas, with `/` dropping the fraction:
/// * `z = days + 719468`: days since 1 March of the year 0 instead of 1 January 1970.
/// * `era = z / 146097`, `doe = z % 146097`: which 400-year block, and the day inside it.
/// * `yoe = (doe - doe/1460 + doe/36524 - doe/146096) / 365`: the year inside the block.
///   The three corrections take out the leap days (about one in 1460 days, but none
///   every 36524 days = 100 years, but one again at the end of the block), so that a
///   division by 365 gives the right year.
/// * `doy = doe - (365*yoe + yoe/4 - yoe/100)`: the day inside that year, 0 = 1 March.
/// * `mp = (5*doy + 2) / 153`: the month, 0 = March. From March, five months always have
///   153 days together (31+30+31+30+31), so this straight-line rule finds the month.
/// * `day = doy - (153*mp + 2)/5 + 1`: days since the start of that month, counted from 1.
/// * `month = mp + 3` (March..December) or `mp - 9` (January, February, which belong to
///   the next calendar year, so the year gets +1).
///
/// Example: `days = 0` gives `z = 719468`, era 4, doe 135080, yoe 369, doy 306, mp 10,
/// so day 1 of month 1 of the year `369 + 4*400 + 1 = 1970`.
fn date_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates() {
        assert_eq!(rfc3339_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339_from_unix(90_061), "1970-01-02T01:01:01Z");
        assert_eq!(rfc3339_from_unix(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339_from_unix(951_868_799), "2000-02-29T23:59:59Z");
        assert_eq!(rfc3339_from_unix(951_868_800), "2000-03-01T00:00:00Z");
        assert_eq!(rfc3339_from_unix(1_798_182_000), "2026-12-25T07:00:00Z");
        // 2023 is not a leap year: the day after 28 February is 1 March.
        assert_eq!(rfc3339_from_unix(1_677_628_799), "2023-02-28T23:59:59Z");
        assert_eq!(rfc3339_from_unix(1_677_628_800), "2023-03-01T00:00:00Z");
        // 2100 divides by 100 and not by 400.
        assert_eq!(rfc3339_from_unix(4_107_542_400), "2100-03-01T00:00:00Z");
        assert_eq!(date_from_days(0), (1970, 1, 1));
        // No overflow and no panic for any input.
        assert!(rfc3339_from_unix(u64::MAX).ends_with('Z'));
    }

    #[test]
    fn every_day_follows_the_one_before() {
        let leap = |y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
        let mut last = date_from_days(0);
        for days in 1..150_000 {
            let (y, m, d) = last;
            let len = match m {
                2 => 28 + u64::from(leap(y)),
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            let next = if d < len { (y, m, d + 1) } else if m < 12 { (y, m + 1, 1) } else { (y + 1, 1, 1) };
            last = date_from_days(days);
            assert_eq!(last, next, "day {days}");
        }
    }

    #[test]
    fn now_is_plausible() {
        let now = now_rfc3339();
        assert_eq!(now.len(), 20);
        assert!(now.as_str() > "2020" && now.ends_with('Z'));
    }
}
