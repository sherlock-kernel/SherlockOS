//! Recurrence rules (RFC 5545, 3.3.10) for the calendars of lot IC-11: `FREQ` daily, weekly,
//! monthly and yearly, `INTERVAL`, `COUNT`, `UNTIL`, `BYDAY` (with its ordinal in a month or a
//! year), `BYMONTHDAY` (negative from the end), `BYMONTH`, `BYSETPOS` and `WKST`: what Apple's
//! Calendar, Google and Outlook write. `BYHOUR`, `BYMINUTE`, `BYWEEKNO` and `BYYEARDAY` are not
//! read: such a rule gives its first occurrence only. Times are wall-clock seconds since
//! 1970-01-01 in the event's own zone (« naive »): the caller turns each into an instant.

/// Seconds in a day.
pub const DAY: i64 = 86_400;
/// The most periods walked for one rule, and occurrences given: a rule cannot keep the service
/// busy.
const MAX_PERIODS: usize = 200_000;
const MAX_OCCURRENCES: usize = 5_000;

/// Days since 1970-01-01 of a date of the proleptic Gregorian calendar.
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let (month, day) = (i64::from(month), i64::from(day));
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
}

/// The year, month and day of a count of days since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * of_year + 2) / 153;
    let day = of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month as u32, day as u32)
}

/// Day of the week of a count of days, from 1 (Monday) to 7 (Sunday).
pub fn weekday(days: i64) -> u32 {
    // 1970-01-01 was a Thursday.
    ((days + 3).rem_euclid(7) + 1) as u32
}

fn month_days(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

/// A rule, as read from `RRULE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub freq: Freq,
    pub interval: i64,
    pub count: Option<usize>,
    /// The last moment, naive in the event's zone (the caller converts a UTC `UNTIL`).
    pub until: Option<Until>,
    /// `(ordinal, weekday)`: `-1SU` is `(-1, 7)`; no ordinal is 0.
    pub by_day: Vec<(i32, u32)>,
    pub by_month_day: Vec<i32>,
    pub by_month: Vec<u32>,
    pub by_set_pos: Vec<i32>,
    /// The first day of the week, 1 (Monday) to 7.
    pub week_start: u32,
    /// The rule names a part this reader does not follow.
    pub unsupported: bool,
}

/// `UNTIL`, as written: a date, a time in UTC, or a wall-clock time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    Date(i64),
    Utc(i64),
    Naive(i64),
}

fn weekday_of(code: &str) -> Option<u32> {
    Some(match code {
        "MO" => 1,
        "TU" => 2,
        "WE" => 3,
        "TH" => 4,
        "FR" => 5,
        "SA" => 6,
        "SU" => 7,
        _ => return None,
    })
}

impl Rule {
    /// Reads an `RRULE`'s value; `None` when it has no known `FREQ`. `until` reads its
    /// `UNTIL` (a date or a date-time, as the caller parses them).
    pub fn parse(value: &str, until: impl Fn(&str) -> Option<Until>) -> Option<Self> {
        let mut rule = Self {
            freq: Freq::Daily,
            interval: 1,
            count: None,
            until: None,
            by_day: Vec::new(),
            by_month_day: Vec::new(),
            by_month: Vec::new(),
            by_set_pos: Vec::new(),
            week_start: 1,
            unsupported: false,
        };
        let mut freq = None;
        let numbers = |v: &str, range: std::ops::RangeInclusive<i32>| -> Vec<i32> {
            v.split(',')
                .filter_map(|n| n.trim().parse::<i32>().ok())
                .filter(|n| *n != 0 && range.contains(&n.abs()))
                .take(64)
                .collect()
        };
        for part in value.split(';') {
            let Some((key, v)) = part.split_once('=') else {
                continue;
            };
            match key.trim().to_ascii_uppercase().as_str() {
                "FREQ" => {
                    freq = Some(match v.trim().to_ascii_uppercase().as_str() {
                        "DAILY" => Freq::Daily,
                        "WEEKLY" => Freq::Weekly,
                        "MONTHLY" => Freq::Monthly,
                        "YEARLY" => Freq::Yearly,
                        // Hourly and finer: not in a calendar of people.
                        _ => return None,
                    });
                }
                "INTERVAL" => rule.interval = v.trim().parse::<i64>().ok()?.clamp(1, 10_000),
                "COUNT" => rule.count = Some(v.trim().parse::<usize>().ok()?.min(MAX_OCCURRENCES)),
                "UNTIL" => rule.until = until(v.trim()),
                "BYDAY" => {
                    for day in v.split(',').map(str::trim).take(64) {
                        let split = day.len().saturating_sub(2);
                        let (ordinal, code) = day.split_at(split);
                        let Some(weekday) = weekday_of(&code.to_ascii_uppercase()) else {
                            continue;
                        };
                        let ordinal = match ordinal.trim_start_matches('+') {
                            "" => 0,
                            n => match n.parse::<i32>() {
                                Ok(n) if n != 0 && n.abs() <= 53 => n,
                                _ => continue,
                            },
                        };
                        rule.by_day.push((ordinal, weekday));
                    }
                }
                "BYMONTHDAY" => rule.by_month_day = numbers(v, 1..=31),
                "BYMONTH" => {
                    rule.by_month = numbers(v, 1..=12)
                        .into_iter()
                        .filter(|m| *m > 0)
                        .map(|m| m as u32)
                        .collect();
                }
                "BYSETPOS" => rule.by_set_pos = numbers(v, 1..=366),
                "WKST" => rule.week_start = weekday_of(&v.trim().to_ascii_uppercase()).unwrap_or(1),
                "BYHOUR" | "BYMINUTE" | "BYSECOND" | "BYWEEKNO" | "BYYEARDAY" => {
                    rule.unsupported = true;
                }
                _ => {}
            }
        }
        rule.freq = freq?;
        Some(rule)
    }

    /// The occurrences' starts, naive, from `start` (always the first) while they begin before
    /// `before`; `until` already naive (`Until::Naive` or a date's end).
    pub fn expand(&self, start: i64, until: Option<i64>, before: i64) -> Vec<i64> {
        let mut found = vec![start];
        if self.unsupported {
            return found;
        }
        let first_day = start.div_euclid(DAY);
        let time = start.rem_euclid(DAY);
        let (year, month, _) = civil_from_days(first_day);
        let limit = |at: i64| until.is_some_and(|u| at > u) || at >= before;
        let mut taken = 1usize;
        'periods: for period in 0..MAX_PERIODS as i64 {
            let step = period.saturating_mul(self.interval);
            let mut days = match self.freq {
                Freq::Daily => self.daily(first_day + step),
                Freq::Weekly => {
                    let week =
                        first_day - i64::from((weekday(first_day) + 7 - self.week_start) % 7);
                    self.weekly(week + step * 7, first_day)
                }
                Freq::Monthly => {
                    let index = year * 12 + i64::from(month - 1) + step;
                    self.monthly(
                        index.div_euclid(12),
                        (index.rem_euclid(12) + 1) as u32,
                        first_day,
                    )
                }
                Freq::Yearly => self.yearly(year + step, first_day),
            };
            days.sort_unstable();
            days.dedup();
            let days = self.set_positions(days);
            let Some(&last) = days.last() else {
                // A period without a day (the 31st in a short month) still counts; well past
                // the window, nothing more can come.
                let length = match self.freq {
                    Freq::Daily => 1,
                    Freq::Weekly => 7,
                    Freq::Monthly => 28,
                    Freq::Yearly => 365,
                };
                if (first_day + step.saturating_mul(length)).saturating_mul(DAY)
                    > before.saturating_add(800 * DAY)
                {
                    break;
                }
                continue;
            };
            if last * DAY + time < start {
                continue;
            }
            for day in days {
                let at = day * DAY + time;
                if at <= start {
                    continue;
                }
                if limit(at) || self.count.is_some_and(|c| taken >= c) {
                    break 'periods;
                }
                found.push(at);
                taken += 1;
                if found.len() >= MAX_OCCURRENCES {
                    break 'periods;
                }
            }
        }
        found
    }

    fn month_ok(&self, day: i64) -> bool {
        self.by_month.is_empty() || self.by_month.contains(&civil_from_days(day).1)
    }

    fn month_day_ok(&self, day: i64) -> bool {
        if self.by_month_day.is_empty() {
            return true;
        }
        let (year, month, d) = civil_from_days(day);
        let length = month_days(year, month) as i32;
        self.by_month_day.iter().any(|&n| {
            let wanted = if n > 0 { n } else { length + 1 + n };
            wanted == d as i32
        })
    }

    fn weekday_ok(&self, day: i64) -> bool {
        self.by_day.is_empty() || self.by_day.iter().any(|&(_, w)| w == weekday(day))
    }

    fn daily(&self, day: i64) -> Vec<i64> {
        let ok = self.month_ok(day) && self.month_day_ok(day) && self.weekday_ok(day);
        if ok { vec![day] } else { Vec::new() }
    }

    fn weekly(&self, week: i64, first_day: i64) -> Vec<i64> {
        (week..week + 7)
            .filter(|&day| {
                self.month_ok(day)
                    && if self.by_day.is_empty() {
                        weekday(day) == weekday(first_day)
                    } else {
                        self.weekday_ok(day)
                    }
            })
            .collect()
    }

    /// The days of `days` that match `by_day`, its ordinals counted in `days`.
    fn by_day_in(&self, days: std::ops::Range<i64>) -> Vec<i64> {
        let mut out = Vec::new();
        for &(ordinal, wanted) in &self.by_day {
            let matching: Vec<i64> = days.clone().filter(|&d| weekday(d) == wanted).collect();
            match ordinal {
                0 => out.extend(matching),
                n if n > 0 => out.extend(matching.get(n as usize - 1)),
                n => out.extend(
                    matching
                        .len()
                        .checked_sub(n.unsigned_abs() as usize)
                        .and_then(|i| matching.get(i)),
                ),
            }
        }
        out
    }

    fn monthly(&self, year: i64, month: u32, first_day: i64) -> Vec<i64> {
        if !self.by_month.is_empty() && !self.by_month.contains(&month) {
            return Vec::new();
        }
        let start = days_from_civil(year, month, 1);
        let end = start + i64::from(month_days(year, month));
        if self.by_day.is_empty() && self.by_month_day.is_empty() {
            let day = civil_from_days(first_day).2;
            return (day <= month_days(year, month))
                .then(|| days_from_civil(year, month, day))
                .into_iter()
                .collect();
        }
        let mut days: Vec<i64> = if self.by_day.is_empty() {
            (start..end).collect()
        } else {
            self.by_day_in(start..end)
        };
        days.retain(|&d| self.month_day_ok(d));
        days
    }

    fn yearly(&self, year: i64, first_day: i64) -> Vec<i64> {
        let (_, start_month, start_day) = civil_from_days(first_day);
        let months: Vec<u32> = if self.by_month.is_empty() {
            vec![start_month]
        } else {
            self.by_month.clone()
        };
        if self.by_day.is_empty() && self.by_month_day.is_empty() {
            return months
                .into_iter()
                .filter(|&m| start_day <= month_days(year, m))
                .map(|m| days_from_civil(year, m, start_day))
                .collect();
        }
        if !self.by_day.is_empty() && self.by_month.is_empty() && self.by_month_day.is_empty() {
            // `BYDAY=20MO`: the ordinal counts in the year.
            return self.by_day_in(days_from_civil(year, 1, 1)..days_from_civil(year + 1, 1, 1));
        }
        let mut days = Vec::new();
        for month in months {
            let start = days_from_civil(year, month, 1);
            let end = start + i64::from(month_days(year, month));
            let mut these: Vec<i64> = if self.by_day.is_empty() {
                (start..end).collect()
            } else {
                self.by_day_in(start..end)
            };
            these.retain(|&d| self.month_day_ok(d));
            days.extend(these);
        }
        days
    }

    fn set_positions(&self, days: Vec<i64>) -> Vec<i64> {
        if self.by_set_pos.is_empty() {
            return days;
        }
        let mut kept: Vec<i64> = self
            .by_set_pos
            .iter()
            .filter_map(|&n| {
                let index = if n > 0 {
                    usize::try_from(n - 1).ok()?
                } else {
                    days.len().checked_sub(n.unsigned_abs() as usize)?
                };
                days.get(index).copied()
            })
            .collect();
        kept.sort_unstable();
        kept.dedup();
        kept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: i64, month: u32, day: u32, hour: i64) -> i64 {
        days_from_civil(year, month, day) * DAY + hour * 3600
    }

    fn dates(found: &[i64]) -> Vec<(i64, u32, u32)> {
        found
            .iter()
            .map(|t| civil_from_days(t.div_euclid(DAY)))
            .collect()
    }

    fn rule(text: &str) -> Rule {
        Rule::parse(text, |v| {
            let digits: String = v.chars().take(8).collect();
            let (y, m, d) = (&digits[..4], &digits[4..6], &digits[6..8]);
            Some(Until::Naive(
                days_from_civil(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?) * DAY + DAY - 1,
            ))
        })
        .unwrap()
    }

    fn naive_until(rule: &Rule) -> Option<i64> {
        match rule.until {
            Some(Until::Naive(t) | Until::Utc(t)) => Some(t),
            Some(Until::Date(d)) => Some(d * DAY + DAY - 1),
            None => None,
        }
    }

    fn expand(text: &str, start: i64, before: i64) -> Vec<(i64, u32, u32)> {
        let rule = rule(text);
        dates(&rule.expand(start, naive_until(&rule), before))
    }

    #[test]
    fn the_calendar_s_arithmetic() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(
            civil_from_days(days_from_civil(2026, 12, 18)),
            (2026, 12, 18)
        );
        assert_eq!(weekday(days_from_civil(2026, 12, 18)), 5);
        assert_eq!(weekday(days_from_civil(1970, 1, 1)), 4);
        assert_eq!(civil_from_days(days_from_civil(2028, 2, 29)), (2028, 2, 29));
    }

    #[test]
    fn daily_weekly_with_days_and_interval() {
        let start = at(2026, 12, 1, 9);
        let end = at(2027, 1, 1, 0);
        assert_eq!(expand("FREQ=DAILY;COUNT=3", start, end).len(), 3);
        assert_eq!(
            expand("FREQ=DAILY;INTERVAL=10", start, end),
            [
                (2026, 12, 1),
                (2026, 12, 11),
                (2026, 12, 21),
                (2026, 12, 31)
            ]
        );
        // Tuesday 1 December: Tuesdays and Thursdays, every other week.
        assert_eq!(
            expand("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH", start, end),
            [
                (2026, 12, 1),
                (2026, 12, 3),
                (2026, 12, 15),
                (2026, 12, 17),
                (2026, 12, 29),
                (2026, 12, 31)
            ]
        );
        // Without BYDAY: the start's weekday.
        assert_eq!(
            expand("FREQ=WEEKLY;UNTIL=20261215", start, end),
            [(2026, 12, 1), (2026, 12, 8), (2026, 12, 15)]
        );
        // The working days.
        assert_eq!(
            expand("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;COUNT=6", start, end).last(),
            Some(&(2026, 12, 8))
        );
    }

    #[test]
    fn monthly_by_day_and_by_month_day() {
        let start = at(2026, 1, 31, 18);
        let end = at(2027, 1, 1, 0);
        // The 31st: months without one are skipped.
        assert_eq!(expand("FREQ=MONTHLY", start, end).len(), 7);
        // The last day of each month.
        let last = expand("FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=3", start, end);
        assert_eq!(last, [(2026, 1, 31), (2026, 2, 28), (2026, 3, 31)]);
        // The second Tuesday, and the last Friday.
        let tuesday = expand("FREQ=MONTHLY;BYDAY=2TU;COUNT=3", at(2026, 1, 13, 9), end);
        assert_eq!(tuesday, [(2026, 1, 13), (2026, 2, 10), (2026, 3, 10)]);
        let friday = expand("FREQ=MONTHLY;BYDAY=-1FR;COUNT=2", at(2026, 1, 30, 9), end);
        assert_eq!(friday, [(2026, 1, 30), (2026, 2, 27)]);
        // The last working day: BYSETPOS.
        let working = expand(
            "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=3",
            at(2026, 1, 30, 9),
            end,
        );
        assert_eq!(working, [(2026, 1, 30), (2026, 2, 27), (2026, 3, 31)]);
    }

    #[test]
    fn yearly_birthdays_and_rules_of_a_zone() {
        let birthday = expand(
            "FREQ=YEARLY",
            days_from_civil(2000, 2, 29) * DAY,
            at(2030, 1, 1, 0),
        );
        assert_eq!(
            birthday,
            [
                (2000, 2, 29),
                (2004, 2, 29),
                (2008, 2, 29),
                (2012, 2, 29),
                (2016, 2, 29),
                (2020, 2, 29),
                (2024, 2, 29),
                (2028, 2, 29)
            ]
        );
        // Europe's summer time: the last Sunday of March.
        let summer = expand(
            "FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU",
            at(1996, 3, 31, 2),
            at(2028, 1, 1, 0),
        );
        assert_eq!(summer.last(), Some(&(2027, 3, 28)));
        assert!(summer.contains(&(2026, 3, 29)));
        // The fourth Thursday of November.
        let thanks = expand(
            "FREQ=YEARLY;BYMONTH=11;BYDAY=4TH;COUNT=2",
            at(2026, 11, 26, 0),
            at(2030, 1, 1, 0),
        );
        assert_eq!(thanks, [(2026, 11, 26), (2027, 11, 25)]);
    }

    #[test]
    fn bad_and_unknown_rules() {
        assert!(Rule::parse("FREQ=SECONDLY", |_| None).is_none());
        assert!(Rule::parse("INTERVAL=2", |_| None).is_none());
        // A part not followed: the first occurrence only.
        assert_eq!(
            expand(
                "FREQ=DAILY;BYHOUR=9,17",
                at(2026, 1, 1, 0),
                at(2027, 1, 1, 0)
            )
            .len(),
            1
        );
        // Huge counts and intervals are bounded; a far start does not run forever.
        let many = rule("FREQ=DAILY;COUNT=99999999").expand(0, None, i64::MAX / 4);
        assert_eq!(many.len(), MAX_OCCURRENCES);
        assert!(
            rule("FREQ=MONTHLY;BYMONTHDAY=31;BYMONTH=2")
                .expand(0, None, at(2030, 1, 1, 0))
                .len()
                == 1
        );
    }
}
