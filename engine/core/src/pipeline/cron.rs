//! Five-field cron expressions in local time (Config Spec §5.5; E23-04, owner decisions
//! 2026-12-23).
//!
//! Fields: minute (0–59), hour (0–23), day of the month (1–31), month (1–12 or `jan`–`dec`) and
//! day of the week (0–7, 0 and 7 both Sunday, or `sun`–`sat`). Each is `*` or a comma list of
//! `n`, `a-b`, `*/s`, `a-b/s` or `a/s` (from `a` to the end, every `s`). As in standard cron,
//! when both day fields are restricted (neither starts with `*`) a day matching either counts.
//!
//! **Daylight-saving changes**, as common cron does them: a time skipped when clocks go forward
//! runs once, at the first moment after the gap; a time that happens twice when clocks go back
//! runs only the first time.

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::{AmbiguousOffset, TimeZone};

/// A parsed expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    minutes: u64,
    hours: u32,
    days: u32,
    months: u16,
    weekdays: u8,
    days_restricted: bool,
    weekdays_restricted: bool,
}

const MONTHS: &[&str] = &[
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const WEEKDAYS: &[&str] = &["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// The set of values a field allows, as a bit mask.
fn field(text: &str, min: u32, max: u32, names: &[&str], what: &str) -> Result<u64, String> {
    let bad = |why: &str| Err(format!("the {what} field {text:?} {why}"));
    let value = |s: &str| -> Result<u32, String> {
        if let Some(i) = names.iter().position(|n| n.eq_ignore_ascii_case(s)) {
            return Ok(min + i as u32);
        }
        if s.is_empty() || s.len() > 2 || !s.bytes().all(|c| c.is_ascii_digit()) {
            return Err(format!(
                "the {what} field {text:?} has {s:?}, which isn't a number"
            ));
        }
        s.parse::<u32>()
            .map_err(|_| format!("the {what} field {text:?} has {s:?}, which isn't a number"))
    };
    if text.is_empty() {
        return bad("is empty");
    }
    let mut mask = 0u64;
    for item in text.split(',') {
        let (range, step) = match item.split_once('/') {
            Some((r, s)) => {
                let s = value(s)?;
                if s == 0 {
                    return bad("has a step of 0");
                }
                (r, Some(s))
            }
            None => (item, None),
        };
        let (lo, hi) = if range == "*" {
            (min, max)
        } else if let Some((a, b)) = range.split_once('-') {
            (value(a)?, value(b)?)
        } else {
            let a = value(range)?;
            // `a/s` runs from `a` to the end.
            (a, if step.is_some() { max } else { a })
        };
        if lo < min || hi > max {
            return bad(&format!("is outside {min}–{max}"));
        }
        if lo > hi {
            return bad("has a range that runs backwards");
        }
        let step = step.unwrap_or(1);
        let mut v = lo;
        while v <= hi {
            mask |= 1 << v;
            v += step;
        }
    }
    Ok(mask)
}

impl Cron {
    /// Parses an expression; the error says which field is wrong and why.
    pub fn parse(text: &str) -> Result<Self, String> {
        let parts: Vec<&str> = text.split_whitespace().collect();
        let [mi, h, d, mo, w] = parts.as_slice() else {
            return Err(format!(
                "{text:?} has {} field(s); a schedule has five: minute, hour, day of the month, month, day of the week",
                parts.len()
            ));
        };
        let mut weekdays = field(w, 0, 7, WEEKDAYS, "day of the week")?;
        // 7 is Sunday too.
        if weekdays & (1 << 7) != 0 {
            weekdays = (weekdays | 1) & 0x7f;
        }
        Ok(Self {
            minutes: field(mi, 0, 59, &[], "minute")?,
            hours: field(h, 0, 23, &[], "hour")? as u32,
            days: field(d, 1, 31, &[], "day of the month")? as u32,
            months: field(mo, 1, 12, MONTHS, "month")? as u16,
            weekdays: weekdays as u8,
            days_restricted: !d.starts_with('*'),
            weekdays_restricted: !w.starts_with('*'),
        })
    }

    fn day_matches(&self, date: Date) -> bool {
        if self.months & (1 << date.month()) == 0 {
            return false;
        }
        let dom = self.days & (1 << date.day()) != 0;
        let dow = self.weekdays & (1 << date.weekday().to_sunday_zero_offset()) != 0;
        match (self.days_restricted, self.weekdays_restricted) {
            (true, true) => dom || dow,
            (true, false) => dom,
            (false, true) => dow,
            (false, false) => true,
        }
    }

    /// Whether the civil (wall-clock) minute `dt` matches.
    pub fn matches(&self, dt: DateTime) -> bool {
        self.day_matches(dt.date())
            && self.hours & (1 << dt.hour()) != 0
            && self.minutes & (1 << dt.minute()) != 0
    }

    /// The first scheduled moment after `after` in `tz`, looking up to five years ahead (an
    /// expression such as `0 0 30 2 *` never matches).
    pub fn next_after(&self, after: Timestamp, tz: &TimeZone) -> Option<Timestamp> {
        let start = tz.to_datetime(after);
        // Minutes up to `after`'s own are past (a fold is checked with the moment below).
        let floor = start.with().second(0).subsec_nanosecond(0).build().ok()?;
        let mut date = start.date();
        for _ in 0..(5 * 366) {
            if self.day_matches(date) {
                for h in 0..24i8 {
                    if self.hours & (1 << h) == 0 {
                        continue;
                    }
                    for m in 0..60i8 {
                        if self.minutes & (1 << m) == 0 {
                            continue;
                        }
                        let dt = date.at(h, m, 0, 0);
                        if dt <= floor {
                            continue;
                        }
                        if let Some(ts) = moment(dt, tz)
                            && ts > after
                        {
                            return Some(ts);
                        }
                    }
                }
            }
            date = date.tomorrow().ok()?;
        }
        None
    }
}

/// The moment a matching wall-clock minute runs: itself; the end of a gap it falls in; the
/// first of two in a fold.
fn moment(dt: DateTime, tz: &TimeZone) -> Option<Timestamp> {
    let amb = tz.to_ambiguous_timestamp(dt);
    match amb.offset() {
        AmbiguousOffset::Gap { .. } => {
            // `earlier()` reads it with the offset after the gap, which lands before the change.
            let before_change = amb.earlier().ok()?;
            tz.following(before_change).next().map(|t| t.timestamp())
        }
        _ => amb.earlier().ok(),
    }
}

#[cfg(test)]
mod tests;
