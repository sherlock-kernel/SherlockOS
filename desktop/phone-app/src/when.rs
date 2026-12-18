//! When a message came, as a list of conversations says it: the time today, « Hier », the
//! weekday this week, the date before; and a call's duration.

use sherlock_ui::phone::app as t;

/// A moment broken down in local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Civil {
    /// Days since 1970-01-01, local.
    pub day: i64,
    pub month: u8,
    pub date: u8,
    /// 1 (Monday) to 7.
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
}

/// `epoch` shifted by `offset` seconds east of UTC, broken down.
pub fn civil(epoch: i64, offset: i64) -> Civil {
    let local = epoch + offset;
    let day = local.div_euclid(86_400);
    let seconds = local.rem_euclid(86_400);
    // Howard Hinnant's `civil_from_days`.
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let date = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    // 1970-01-01 was a Thursday.
    let weekday = (day + 3).rem_euclid(7) + 1;
    Civil {
        day,
        month: u8::try_from(month).unwrap_or(1),
        date: u8::try_from(date).unwrap_or(1),
        weekday: u8::try_from(weekday).unwrap_or(1),
        hour: u8::try_from(seconds / 3600).unwrap_or(0),
        minute: u8::try_from(seconds / 60 % 60).unwrap_or(0),
    }
}

/// The local zone's offset at `epoch`, in seconds east of UTC.
pub fn local_offset(epoch: i64) -> i64 {
    appearance_config::local(epoch).map_or(0, |tm| tm.tm_gmtoff)
}

/// When `time` was, seen at `now`, both broken down in the same zone.
pub fn label(time: Civil, now: Civil) -> String {
    match now.day - time.day {
        0 => sherlock_ui::strings::clock(time.hour, time.minute),
        1 => t::YESTERDAY.get().to_owned(),
        2..=6 => sherlock_ui::t!("phone-app-weekday", weekday = time.weekday),
        _ => {
            let month = sherlock_ui::t!("common-month-short", month = time.month);
            sherlock_ui::t!("phone-app-date", date = time.date, month = month)
        }
    }
}

/// The time of a message in its conversation: the time of day, with the date when it is not
/// today's.
pub fn stamp(time: Civil, now: Civil) -> String {
    let clock = sherlock_ui::strings::clock(time.hour, time.minute);
    if now.day == time.day {
        clock
    } else {
        sherlock_ui::t!("phone-app-stamp", day = label(time, now), time = clock)
    }
}

/// A call's duration: « 4:05 », « 1:02:03 ».
pub fn duration(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_broken_down_in_its_zone() {
        // 2026-12-18 13:45:00 UTC, a Friday.
        let at = civil(1_797_601_500, 0);
        assert_eq!((at.month, at.date, at.weekday), (12, 18, 5));
        assert_eq!((at.hour, at.minute), (13, 45));
        let paris = civil(1_797_601_500, 3600);
        assert_eq!((paris.hour, paris.minute), (14, 45));
        let night = civil(1_797_637_000, 3600);
        assert_eq!((night.date, night.weekday, night.hour), (19, 6, 0));
        assert_eq!(civil(0, 0).weekday, 4, "1970-01-01 was a Thursday");
        assert_eq!(civil(951_782_400, 0).date, 29, "2000-02-29");
    }

    #[test]
    fn a_message_says_today_yesterday_its_weekday_or_its_date() {
        sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
        let now = civil(1_797_601_500, 0);
        assert_eq!(label(civil(1_797_601_500 - 3600, 0), now), "12:45");
        assert_eq!(label(civil(1_797_601_500 - 86_400, 0), now), "Hier");
        assert_eq!(label(civil(1_797_601_500 - 3 * 86_400, 0), now), "mar.");
        assert_eq!(
            label(civil(1_797_601_500 - 30 * 86_400, 0), now),
            "18\u{a0}nov."
        );
        assert_eq!(stamp(civil(1_797_601_500 - 86_400, 0), now), "Hier, 13:45");
        sherlock_ui::i18n::set_thread_language(None);
    }

    #[test]
    fn a_duration_counts_minutes_then_hours() {
        assert_eq!(duration(0), "0:00");
        assert_eq!(duration(83), "1:23");
        assert_eq!(duration(3723), "1:02:03");
    }
}
