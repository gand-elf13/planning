use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::Zoned;

pub fn local_tz() -> TimeZone {
    TimeZone::system()
}

pub fn now_millis() -> i64 {
    Zoned::now().timestamp().as_millisecond() as i64
}

pub fn parse_date(s: &str) -> Option<Date> {
    s.parse().ok()
}

pub fn date_to_millis_end_of_day(date: Date) -> i64 {
    let time = Time::new(23, 59, 59, 999_000_000).ok().unwrap();
    let dt = date.to_datetime(time);
    let tz = local_tz();
    match dt.to_zoned(tz) {
        Ok(z) => z.timestamp().as_millisecond() as i64,
        Err(_) => 0,
    }
}

pub fn date_time_to_millis(date: Date, hour: i32, minute: i32) -> Option<i64> {
    let time = Time::new(hour as i8, minute as i8, 0, 0).ok()?;
    let dt = date.to_datetime(time);
    let tz = local_tz();
    dt.to_zoned(tz).ok().map(|z| z.timestamp().as_millisecond() as i64)
}

pub fn millis_to_local_date(millis: i64) -> Option<Date> {
    let ts = jiff::Timestamp::from_millisecond(millis).ok()?;
    let z = ts.to_zoned(local_tz());
    Some(z.date())
}

pub fn millis_to_local_hhmm(millis: i64) -> String {
    let ts = match jiff::Timestamp::from_millisecond(millis) { Ok(t) => t, Err(_) => return "".into() };
    let z = ts.to_zoned(local_tz());
    format!("{:02}:{:02}", z.hour(), z.minute())
}

pub fn millis_to_local_date_string(millis: i64) -> String {
    millis_to_local_date(millis).map(|d| d.to_string()).unwrap_or_default()
}

pub fn days_in_range(start: &str, end: &str) -> Vec<Date> {
    let Some(s) = parse_date(start) else { return vec![]; };
    let Some(e) = parse_date(end) else { return vec![]; };
    let mut out = Vec::new();
    let mut cur = s;
    let mut guard = 0;
    while cur <= e && guard < 400 {
        out.push(cur);
        cur = match cur.checked_add(jiff::Span::new().days(1)) { Ok(d) => d, Err(_) => break };
        guard += 1;
    }
    out
}

pub fn format_date_human(date: Date) -> String {
    let wd = match date.weekday() {
        jiff::civil::Weekday::Monday => "Lun",
        jiff::civil::Weekday::Tuesday => "Mar",
        jiff::civil::Weekday::Wednesday => "Mer",
        jiff::civil::Weekday::Thursday => "Jeu",
        jiff::civil::Weekday::Friday => "Ven",
        jiff::civil::Weekday::Saturday => "Sam",
        jiff::civil::Weekday::Sunday => "Dim",
    };
    format!("{} {} {}", wd, date.day(), month_fr(date.month()))
}

pub fn month_fr(m: i8) -> &'static str {
    match m {
        1=>"janv.",2=>"févr.",3=>"mars",4=>"avr.",5=>"mai",6=>"juin",
        7=>"juil.",8=>"août",9=>"sept.",10=>"oct.",11=>"nov.",12=>"déc.",_=>""
    }
}
