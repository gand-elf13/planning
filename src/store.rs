use std::path::Path;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use crate::model::{DataSet, Project, Task, Subtask, Schedule, Pomodoro};
use crate::plan::Planning;
use crate::paths::atomic_write;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "record", rename_all = "snake_case")]
pub enum Record {
    Project(Project),
    Task(Task),
    Subtask(Subtask),
    Schedule(Schedule),
    Pomodoro(Pomodoro),
}

pub fn load_dataset(path: &Path) -> (DataSet, Vec<String>) {
    let mut ds = DataSet::default();
    let mut warnings = Vec::new();
    let Ok(text) = std::fs::read_to_string(path) else { return (ds, warnings); };
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        match serde_json::from_str::<Value>(line) {
            Ok(v) => {
                let rec = v.get("record").and_then(|r| r.as_str()).unwrap_or("");
                match rec {
                    "project" => match serde_json::from_value::<Project>(v) { Ok(p) => upsert_project(&mut ds, p), Err(e) => warnings.push(format!("line {}: project: {e}", i+1)) },
                    "task" => match serde_json::from_value::<Task>(v) { Ok(t) => upsert_task(&mut ds, t), Err(e) => warnings.push(format!("line {}: task: {e}", i+1)) },
                    "subtask" => match serde_json::from_value::<Subtask>(v) { Ok(s) => upsert_subtask(&mut ds, s), Err(e) => warnings.push(format!("line {}: subtask: {e}", i+1)) },
                    "schedule" => match serde_json::from_value::<Schedule>(v) { Ok(s) => upsert_schedule(&mut ds, s), Err(e) => warnings.push(format!("line {}: schedule: {e}", i+1)) },
                    "pomodoro" => match serde_json::from_value::<Pomodoro>(v) { Ok(p) => upsert_pomodoro(&mut ds, p), Err(e) => warnings.push(format!("line {}: pomodoro: {e}", i+1)) },
                    _ => warnings.push(format!("line {}: unknown record", i+1)),
                }
            }
            Err(e) => warnings.push(format!("line {}: invalid json: {e}", i+1)),
        }
    }
    (ds, warnings)
}

fn upsert_project(ds: &mut DataSet, p: Project) { if let Some(x) = ds.projects.iter_mut().find(|x| x.id == p.id) { *x = p; } else { ds.projects.push(p); } }
fn upsert_task(ds: &mut DataSet, t: Task) { if let Some(x) = ds.tasks.iter_mut().find(|x| x.id == t.id) { *x = t; } else { ds.tasks.push(t); } }
fn upsert_subtask(ds: &mut DataSet, s: Subtask) { if let Some(x) = ds.subtasks.iter_mut().find(|x| x.id == s.id) { *x = s; } else { ds.subtasks.push(s); } }
fn upsert_schedule(ds: &mut DataSet, s: Schedule) { if let Some(x) = ds.schedules.iter_mut().find(|x| x.id == s.id) { *x = s; } else { ds.schedules.push(s); } }
fn upsert_pomodoro(ds: &mut DataSet, p: Pomodoro) { if let Some(x) = ds.pomodoros.iter_mut().find(|x| x.id == p.id) { *x = p; } else { ds.pomodoros.push(p); } }

pub fn save_dataset(path: &Path, ds: &DataSet) -> std::io::Result<()> {
    let mut out = String::new();
    out.push_str("# planning data - one JSON object per line\n");
    for p in &ds.projects {
        let mut v = serde_json::to_value(p).unwrap();
        if let Value::Object(ref mut m) = v { m.insert("record".into(), Value::String("project".into())); }
        out.push_str(&serde_json::to_string(&v).unwrap());
        out.push('\n');
    }
    for t in &ds.tasks {
        let mut v = serde_json::to_value(t).unwrap();
        if let Value::Object(ref mut m) = v { m.insert("record".into(), Value::String("task".into())); }
        out.push_str(&serde_json::to_string(&v).unwrap());
        out.push('\n');
    }
    for s in &ds.subtasks {
        let mut v = serde_json::to_value(s).unwrap();
        if let Value::Object(ref mut m) = v { m.insert("record".into(), Value::String("subtask".into())); }
        out.push_str(&serde_json::to_string(&v).unwrap());
        out.push('\n');
    }
    for s in &ds.schedules {
        let mut v = serde_json::to_value(s).unwrap();
        if let Value::Object(ref mut m) = v { m.insert("record".into(), Value::String("schedule".into())); }
        out.push_str(&serde_json::to_string(&v).unwrap());
        out.push('\n');
    }
    for p in &ds.pomodoros {
        let mut v = serde_json::to_value(p).unwrap();
        if let Value::Object(ref mut m) = v { m.insert("record".into(), Value::String("pomodoro".into())); }
        out.push_str(&serde_json::to_string(&v).unwrap());
        out.push('\n');
    }
    atomic_write(path, out.as_bytes())
}

pub fn load_plans(path: &Path) -> Vec<Planning> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new(); };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_plans(path: &Path, plans: &[Planning]) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(plans).unwrap();
    atomic_write(path, text.as_bytes())
}

// --- base snapshot for sync (same format as dataset) ---
pub fn load_base(path: &Path) -> DataSet {
    load_dataset(path).0
}
pub fn save_base(path: &Path, ds: &DataSet) -> std::io::Result<()> {
    save_dataset(path, ds)
}
