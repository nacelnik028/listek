use chrono::{NaiveDate, NaiveDateTime};
use listek::dates::*;

fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, min, 0).unwrap()
}

#[test]
fn page_date_is_written_out_in_czech() {
    assert_eq!(page_date(at(2027, 1, 1, 9, 5)), "pátek 1. ledna 2027, 9:05");
    assert_eq!(page_date(at(2026, 9, 30, 14, 0)), "středa 30. září 2026, 14:00");
}

#[test]
fn short_date_gets_coarser_with_age() {
    let now = at(2027, 1, 1, 12, 0);
    assert_eq!(short_date(at(2027, 1, 1, 9, 5), now), "9:05");
    assert_eq!(short_date(at(2026, 12, 31, 23, 59), now), "včera");
    assert_eq!(short_date(at(2026, 12, 28, 8, 0), now), "28. 12. 2026");
    assert_eq!(short_date(at(2027, 1, 1, 8, 0), at(2027, 3, 1, 8, 0)), "1. 1.");
}
