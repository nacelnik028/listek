//! Česká data v záhlaví stránky a v seznamu.

use chrono::{Datelike, Days, NaiveDateTime, Timelike};

const DAYS: [&str; 7] = ["pondělí", "úterý", "středa", "čtvrtek", "pátek", "sobota", "neděle"];
const MONTHS: [&str; 12] = [
    "ledna", "února", "března", "dubna", "května", "června",
    "července", "srpna", "září", "října", "listopadu", "prosince",
];

pub fn page_date(when: NaiveDateTime) -> String {
    format!(
        "{} {}. {} {}, {}",
        DAYS[when.weekday().num_days_from_monday() as usize],
        when.day(),
        MONTHS[when.month0() as usize],
        when.year(),
        time(when),
    )
}

pub fn short_date(when: NaiveDateTime, now: NaiveDateTime) -> String {
    if when.date() == now.date() {
        time(when)
    } else if Some(when.date()) == now.date().checked_sub_days(Days::new(1)) {
        "včera".into()
    } else if when.year() == now.year() {
        format!("{}. {}.", when.day(), when.month())
    } else {
        format!("{}. {}. {}", when.day(), when.month(), when.year())
    }
}

fn time(when: NaiveDateTime) -> String {
    format!("{}:{:02}", when.hour(), when.minute())
}
