//! Repeat rules for events: daily, weekly (chosen weekdays), monthly, yearly.

use crate::date::Date;

#[derive(Clone, PartialEq, Debug)]
pub enum Freq {
    Daily,
    /// Monday-first; all-false means "the weekday of the start date".
    Weekly { days: [bool; 7] },
    Monthly,
    Yearly,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Rule {
    pub freq: Freq,
    /// Inclusive last day of the series.
    pub until: Option<Date>,
}

/// Does the event starting on `start` occur on `day`? O(1): no walking from `start`.
pub fn occurs_on(start: Date, rule: Option<&Rule>, exdates: &[Date], day: Date) -> bool {
    if day < start || exdates.contains(&day) {
        return false;
    }
    let Some(rule) = rule else { return day == start };
    if rule.until.is_some_and(|u| day > u) {
        return false;
    }
    match &rule.freq {
        Freq::Daily => true,
        Freq::Weekly { days } => {
            if days.iter().any(|&on| on) {
                days[day.weekday() as usize]
            } else {
                day.weekday() == start.weekday()
            }
        }
        Freq::Monthly => day.day == start.day,
        Freq::Yearly => day.day == start.day && day.month == start.month,
    }
}

/// Occurrences within `from..=to`, ascending, at most 400.
pub fn occurrences_between(
    start: Date,
    rule: Option<&Rule>,
    exdates: &[Date],
    from: Date,
    to: Date,
) -> Vec<Date> {
    let mut last = to;
    if let Some(u) = rule.and_then(|r| r.until) {
        last = last.min(u);
    }
    let mut out = Vec::new();
    let mut day = from.max(start);
    while day <= last && out.len() < 400 {
        if occurs_on(start, rule, exdates, day) {
            out.push(day);
        }
        day = day.add_days(1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(y: i32, m: u32, day: u32) -> Date { Date::new(y, m, day).unwrap() }
    #[test] fn single() { assert!(occurs_on(d(2026,12,11), None, &[], d(2026,12,11))); assert!(!occurs_on(d(2026,12,11), None, &[], d(2026,12,12))); }
    #[test] fn daily_until_and_exdate() { let r = Rule { freq: Freq::Daily, until: Some(d(2026,12,20)) }; assert!(occurs_on(d(2026,12,11), Some(&r), &[], d(2026,12,20))); assert!(!occurs_on(d(2026,12,11), Some(&r), &[], d(2026,12,21))); assert!(!occurs_on(d(2026,12,11), Some(&r), &[d(2026,12,15)], d(2026,12,15))); assert!(!occurs_on(d(2026,12,11), Some(&r), &[], d(2026,12,10))); }
    #[test] fn weekly_chosen_days() { let mut days = [false; 7]; days[0] = true; days[2] = true; let r = Rule { freq: Freq::Weekly { days }, until: None }; assert_eq!(occurrences_between(d(2026,12,7), Some(&r), &[], d(2026,12,7), d(2026,12,20)), vec![d(2026,12,7), d(2026,12,9), d(2026,12,14), d(2026,12,16)]); }
    #[test] fn weekly_no_days_uses_start_weekday() { let r = Rule { freq: Freq::Weekly { days: [false; 7] }, until: None }; assert!(occurs_on(d(2026,12,11), Some(&r), &[], d(2026,12,18))); }
    #[test] fn monthly_31st_skips_short_months() { let r = Rule { freq: Freq::Monthly, until: None }; assert_eq!(occurrences_between(d(2026,1,31), Some(&r), &[], d(2026,1,1), d(2026,5,31)), vec![d(2026,1,31), d(2026,3,31), d(2026,5,31)]); }
    #[test] fn yearly_feb_29() { let r = Rule { freq: Freq::Yearly, until: None }; assert_eq!(occurrences_between(d(2028,2,29), Some(&r), &[], d(2028,1,1), d(2033,1,1)), vec![d(2028,2,29), d(2032,2,29)]); }
    #[test] fn until_before_start_means_only_nothing() { let r = Rule { freq: Freq::Daily, until: Some(d(2026,1,1)) }; assert!(occurrences_between(d(2026,6,1), Some(&r), &[], d(2025,1,1), d(2027,1,1)).is_empty()); }
    #[test] fn bounded_and_old_dates() { let r = Rule { freq: Freq::Daily, until: None }; assert_eq!(occurrences_between(d(1970,1,1), Some(&r), &[], d(1970,1,1), d(2099,12,31)).len(), 400); }
    #[test] fn from_after_to_is_empty() { assert!(occurrences_between(d(2026,1,1), None, &[], d(2026,2,1), d(2026,1,1)).is_empty()); }
}
