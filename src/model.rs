use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const INBOX_ID: &str = "id-task-tasks";
pub const PROJECT_TYPE_PROJECT: i32 = 1000;
pub const PROJECT_TYPE_FOLDER: i32 = 2000;
pub const PROJECT_TYPE_TAG: i32 = 3000;
pub const PROJECT_TYPE_VIEW_BASE: i32 = 4000;

fn inbox_id() -> String { INBOX_ID.to_string() }
fn is_false(v: &bool) -> bool { !*v }
fn default_project_type() -> i32 { PROJECT_TYPE_PROJECT }

pub fn strip_keys(value: Value, keys: &[&str]) -> Value {
    match value {
        Value::Object(mut map) => {
            for k in keys { map.remove(*k); }
            Value::Object(map)
        }
        other => other,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    #[serde(default)] pub creation_date: i64,
    #[serde(default)] pub name: String,
    #[serde(default)] pub state: i32,
    #[serde(default)] pub estimate_pomo_num: i32,
    #[serde(default)] pub actual_pomo_num: i32,
    #[serde(default)] pub pomodoro_interval: i64,
    #[serde(default = "inbox_id")] pub project_id: String,
    #[serde(default)] pub deadline: i64,
    #[serde(default)] pub is_finished: bool,
    #[serde(default)] pub finished_date: i64,
    #[serde(default)] pub reminder_date: i64,
    #[serde(default)] pub r_cycle: i32,
    #[serde(default)] pub r_first_deadline: i64,
    #[serde(default)] pub r_unit: String,
    #[serde(default)] pub r_value: String,
    #[serde(default)] pub r_id: String,
    #[serde(default)] pub remark: String,
    #[serde(default)] pub order: i64,
    #[serde(default)] pub has_subtask: bool,
    #[serde(default)] pub priority: i32,
    #[serde(default)] pub tags: String,
    // local-only
    #[serde(default, skip_serializing_if = "is_false")] pub is_expanded: bool,
    #[serde(default)] pub r_start_date: i64,
    #[serde(default)] pub r_end_date: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub reminders: Option<Value>,
    #[serde(flatten, default)] pub extra: Map<String, Value>,
}

impl Task {
    pub fn tag_ids(&self) -> Vec<String> {
        self.tags.split(',').map(str::trim).filter(|s| !s.is_empty()).map(|s| s.to_string()).collect()
    }
    pub fn has_tag(&self, id: &str) -> bool { self.tag_ids().iter().any(|t| t == id) }
    pub fn set_tags(&mut self, ids: &[String]) { self.tags = ids.join(","); }
    pub fn toggle_tag(&mut self, id: &str) {
        let mut ids = self.tag_ids();
        if let Some(pos) = ids.iter().position(|t| t == id) { ids.remove(pos); } else { ids.push(id.to_string()); }
        self.set_tags(&ids);
    }
    pub fn wire_value(&self) -> Value {
        let v = serde_json::to_value(self).expect("task serializable");
        strip_keys(v, &["sync","objType","isExpanded","rStartDate","rEndDate","reminders","isDeleted"])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    #[serde(default)] pub creation_date: i64,
    #[serde(default)] pub state: i32,
    #[serde(default)] pub name: String,
    #[serde(default)] pub order: i64,
    #[serde(default)] pub color: String,
    #[serde(default)] pub is_default: bool,
    #[serde(default)] pub parent_id: String,
    #[serde(default)] pub ordering_rule: i32,
    #[serde(rename = "type", default = "default_project_type")] pub project_type: i32,
    #[serde(default)] pub image_name: String,
    #[serde(default, skip_serializing_if = "is_false")] pub expanded: bool,
    #[serde(flatten, default)] pub extra: Map<String, Value>,
}
impl Default for Project {
    fn default() -> Self { Self { id: String::new(), creation_date: 0, state: 0, name: String::new(), order: 0, color: String::new(), is_default: false, parent_id: String::new(), ordering_rule: 0, project_type: PROJECT_TYPE_PROJECT, image_name: String::new(), expanded: false, extra: Map::new() } }
}
impl Project {
    pub fn is_project(&self) -> bool { self.project_type == PROJECT_TYPE_PROJECT }
    pub fn is_folder(&self) -> bool { self.project_type == PROJECT_TYPE_FOLDER }
    pub fn is_tag(&self) -> bool { self.project_type == PROJECT_TYPE_TAG }
    pub fn is_view(&self) -> bool { self.project_type >= PROJECT_TYPE_VIEW_BASE }
    pub fn wire_value(&self) -> Value {
        let v = serde_json::to_value(self).expect("project serializable");
        strip_keys(v, &["sync","objType","orderingRule","expanded","imageName","isDeleted"])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Subtask {
    pub id: String,
    #[serde(default)] pub creation_date: i64,
    #[serde(default)] pub name: String,
    #[serde(default)] pub state: i32,
    #[serde(default)] pub estimated_pomo_num: i32,
    #[serde(default)] pub task_id: String,
    #[serde(default)] pub is_finished: bool,
    #[serde(default)] pub finished_date: i64,
    #[serde(default)] pub order: i64,
    #[serde(flatten, default)] pub extra: Map<String, Value>,
}
impl Subtask {
    pub fn wire_value(&self) -> Value {
        let v = serde_json::to_value(self).expect("subtask serializable");
        strip_keys(v, &["sync","objType","isDeleted"])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    #[serde(default)] pub creation_date: i64,
    #[serde(default)] pub state: i32,
    #[serde(default)] pub end_date: i64,
    #[serde(default)] pub interval: i64,
    #[serde(default)] pub task_id: String,
    #[serde(default)] pub subtask_id: String,
    #[serde(default)] pub project_id: String,
    #[serde(default, skip_serializing_if = "is_false")] pub is_all_day: bool,
    #[serde(flatten, default)] pub extra: Map<String, Value>,
}
impl Schedule {
    pub fn start_date(&self) -> i64 { self.end_date - self.interval.saturating_mul(1000) }
    pub fn wire_value(&self) -> Value {
        let v = serde_json::to_value(self).expect("schedule serializable");
        strip_keys(v, &["sync","objType","isAllDay","isDeleted"])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Pomodoro {
    pub id: String,
    #[serde(default)] pub creation_date: i64,
    #[serde(default)] pub state: i32,
    #[serde(default)] pub end_date: i64,
    #[serde(default)] pub interval: i64,
    #[serde(default)] pub pomodoro_interval: i64,
    #[serde(default)] pub is_manual: bool,
    #[serde(default)] pub subtask_id: String,
    #[serde(default)] pub task_id: String,
    #[serde(flatten, default)] pub extra: Map<String, Value>,
}
impl Pomodoro {
    pub fn wire_value(&self) -> Value {
        let v = serde_json::to_value(self).expect("pomodoro serializable");
        strip_keys(v, &["sync","objType","isDeleted"])
    }
}

#[derive(Clone, Debug, Default)]
pub struct DataSet {
    pub projects: Vec<Project>,
    pub tasks: Vec<Task>,
    pub subtasks: Vec<Subtask>,
    pub schedules: Vec<Schedule>,
    pub pomodoros: Vec<Pomodoro>,
}

impl DataSet {
    pub fn project(&self, id: &str) -> Option<&Project> { self.projects.iter().find(|p| p.id == id) }
    pub fn project_mut(&mut self, id: &str) -> Option<&mut Project> { self.projects.iter_mut().find(|p| p.id == id) }
    pub fn task(&self, id: &str) -> Option<&Task> { self.tasks.iter().find(|t| t.id == id) }
    pub fn task_mut(&mut self, id: &str) -> Option<&mut Task> { self.tasks.iter_mut().find(|t| t.id == id) }
    pub fn subtask(&self, id: &str) -> Option<&Subtask> { self.subtasks.iter().find(|s| s.id == id) }
    pub fn active_projects(&self) -> impl Iterator<Item=&Project> { self.projects.iter().filter(|p| p.state == 0 && p.is_project()) }
    pub fn active_tags(&self) -> impl Iterator<Item=&Project> { self.projects.iter().filter(|p| p.state == 0 && p.is_tag()) }
    pub fn active_folders(&self) -> impl Iterator<Item=&Project> { self.projects.iter().filter(|p| p.state == 0 && p.is_folder()) }
    pub fn active_tasks(&self) -> impl Iterator<Item=&Task> { self.tasks.iter().filter(|t| t.state == 0) }
    pub fn active_subtasks_of(&self, task_id: &str) -> Vec<&Subtask> {
        let mut v: Vec<&Subtask> = self.subtasks.iter().filter(|s| s.state == 0 && s.task_id == task_id).collect();
        v.sort_by_key(|s| s.order);
        v
    }
    pub fn active_schedules(&self) -> impl Iterator<Item=&Schedule> { self.schedules.iter().filter(|s| s.state == 0) }
}

pub fn priority_label(p: i32) -> &'static str {
    match p { 1 => "Basse", 2 => "Moyenne", 3 => "Haute", _ => "Aucune" }
}

pub fn priority_color_rgb(p: i32) -> (u8, u8, u8) {
    match p { 1 => (66, 133, 244), 2 => (242, 153, 0), 3 => (217, 48, 37), _ => (160, 160, 160) }
}
