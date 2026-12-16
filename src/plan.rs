use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DaySlot {
    pub id: String,
    pub name: String,
    pub start: String, // "HH:MM"
    pub end: String,   // "HH:MM"
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Planning {
    pub id: String,
    pub name: String,
    pub start_date: String, // YYYY-MM-DD
    pub end_date: String,   // YYYY-MM-DD
    pub status: String,     // draft|active|archived
    pub notes: String,
    pub slots: Vec<DaySlot>,
    #[serde(default)]
    pub task_ids: Vec<String>,
}

impl Default for Planning {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Nouveau planning".into(),
            start_date: today_string(),
            end_date: today_string(),
            status: "draft".into(),
            notes: String::new(),
            slots: default_slots(),
            task_ids: Vec::new(),
        }
    }
}

pub fn default_slots() -> Vec<DaySlot> {
    vec![
        DaySlot { id: "slot-1".into(), name: "Matin".into(), start: "08:00".into(), end: "10:00".into() },
        DaySlot { id: "slot-2".into(), name: "Matin".into(), start: "10:00".into(), end: "12:00".into() },
        DaySlot { id: "slot-3".into(), name: "Après-midi".into(), start: "14:00".into(), end: "16:00".into() },
        DaySlot { id: "slot-4".into(), name: "Après-midi".into(), start: "16:00".into(), end: "18:00".into() },
    ]
}

pub fn today_string() -> String {
    let now = jiff::Zoned::now();
    now.date().to_string() // YYYY-MM-DD
}

pub fn week_start_string() -> String {
    let now = jiff::Zoned::now().date();
    let weekday = now.weekday().to_monday_one_offset(); // 1=Mon
    let start = now.checked_sub(jiff::SignedDuration::from_hours((weekday as i64 - 1) * 24)).unwrap_or(now);
    start.to_string()
}

pub fn week_end_string() -> String {
    let now = jiff::Zoned::now().date();
    let weekday = now.weekday().to_monday_one_offset();
    let start = now.checked_sub(jiff::SignedDuration::from_hours((weekday as i64 - 1) * 24)).unwrap_or(now);
    let end = start.checked_add(jiff::SignedDuration::from_hours(4 * 24)).unwrap_or(start);
    end.to_string()
}

pub fn next_week_start_string() -> String {
    let now = jiff::Zoned::now().date();
    let weekday = now.weekday().to_monday_one_offset();
    let start = now.checked_sub(jiff::SignedDuration::from_hours((weekday as i64 - 1) * 24)).unwrap_or(now);
    start.checked_add(jiff::SignedDuration::from_hours(7 * 24)).unwrap_or(start).to_string()
}

pub fn next_week_end_string() -> String {
    let now = jiff::Zoned::now().date();
    let weekday = now.weekday().to_monday_one_offset();
    let start = now.checked_sub(jiff::SignedDuration::from_hours((weekday as i64 - 1) * 24)).unwrap_or(now);
    start.checked_add(jiff::SignedDuration::from_hours(11 * 24)).unwrap_or(start).to_string()
}

pub fn parse_hhmm(s: &str) -> Option<(i32, i32)> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if parts.len() != 2 { return None; }
    let h: i32 = parts[0].parse().ok()?;
    let m: i32 = parts[1].parse().ok()?;
    if h < 0 || h > 23 || m < 0 || m > 59 { return None; }
    Some((h, m))
}

pub fn slot_duration_seconds(slot: &DaySlot) -> i64 {
    let (sh, sm) = parse_hhmm(&slot.start).unwrap_or((8,0));
    let (eh, em) = parse_hhmm(&slot.end).unwrap_or((10,0));
    let start = sh as i64 * 3600 + sm as i64 * 60;
    let end = eh as i64 * 3600 + em as i64 * 60;
    (end - start).max(60)
}
