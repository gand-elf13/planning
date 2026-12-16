use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use crate::model::{DataSet, Project, Task, Subtask, Schedule, Pomodoro};
use crate::paths::{Paths, atomic_write};
use crate::store;
use crate::timeutil::now_millis;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Identity {
    pub server: String,
    pub acct: String,
    pub name: String,
    pub pid: String,
    pub uid: String,
    #[serde(rename = "jsessionId", default)]
    pub jsession_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Meta {
    pub server: String,
    pub uid: String,
    #[serde(rename = "clientId", default)]
    pub client_id: String,
    pub timestamp: i64,
    #[serde(rename = "lastSync", default)]
    pub last_sync: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Conflict {
    pub kind: String,
    pub id: String,
    pub field: String,
    pub local: String,
    pub remote: String,
    pub at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct SyncReport {
    pub pulled: usize,
    pub pushed: usize,
    pub conflicts: usize,
    pub warnings: Vec<String>,
    pub message: String,
}

#[derive(Debug)]
pub enum SyncError {
    NotLoggedIn,
    Http(String),
    BadResponse(String),
    LoginRequired(String),
    Io(std::io::Error),
    Json(String),
}
impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SyncError::NotLoggedIn => write!(f, "non connecté"),
            SyncError::Http(s) => write!(f, "erreur réseau: {s}"),
            SyncError::BadResponse(s) => write!(f, "réponse invalide: {s}"),
            SyncError::LoginRequired(s) => write!(f, "connexion requise: {s}"),
            SyncError::Io(e) => write!(f, "erreur fichier: {e}"),
            SyncError::Json(s) => write!(f, "erreur json: {s}"),
        }
    }
}
impl From<std::io::Error> for SyncError { fn from(e: std::io::Error) -> Self { SyncError::Io(e) } }

fn server_base(server: &str) -> String {
    let mut s = server.trim().to_string();
    if !s.ends_with('/') { s.push('/'); }
    s
}

fn curl_command() -> Command {
    #[cfg(windows)]
    { Command::new("curl.exe") }
    #[cfg(not(windows))]
    { Command::new("curl") }
}

fn curl_post(server: &str, path: &str, form: &[(&str, String)], cookie_path: &Path) -> Result<String, SyncError> {
    let url = format!("{}{}", server_base(server), path);
    let mut body = String::new();
    for (i,(k,v)) in form.iter().enumerate() {
        if i>0 { body.push('&'); }
        body.push_str(&urlencode(k));
        body.push('=');
        body.push_str(&urlencode(v));
    }
    let tmp_body = cookie_path.with_extension("body.tmp");
    std::fs::write(&tmp_body, &body)?;
    let out = curl_command()
        .arg("-sS")
        .arg("--max-time").arg("60")
        .arg("-X").arg("POST")
        .arg(&url)
        .arg("-H").arg("Content-Type: application/x-www-form-urlencoded; charset=UTF-8")
        .arg("-c").arg(cookie_path)
        .arg("-b").arg(cookie_path)
        .arg("--data-binary").arg(format!("@{}", tmp_body.display()))
        .output().map_err(|e| SyncError::Http(format!("impossible de lancer curl: {e}")))?;
    let _ = std::fs::remove_file(&tmp_body);
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(SyncError::Http(if err.is_empty() { format!("curl exit {}", out.status) } else { err }));
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    // remove cookie file after use
    let _ = std::fs::remove_file(cookie_path);
    Ok(text)
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn load_identity(paths: &Paths, server: &str) -> Result<Option<Identity>, SyncError> {
    let path = &paths.sync_session_file;
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(None); };
    let v: Value = serde_json::from_str(&text).map_err(|e| SyncError::Json(e.to_string()))?;
    let list = v.get("identities").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let key = server_key(server);
    for item in list {
        if let Ok(id) = serde_json::from_value::<Identity>(item) {
            if server_key(&id.server) == key { return Ok(Some(id)); }
        }
    }
    Ok(None)
}

pub fn save_identity(paths: &Paths, identity: &Identity) -> Result<(), SyncError> {
    let path = &paths.sync_session_file;
    let mut list: Vec<Identity> = if let Ok(text) = std::fs::read_to_string(path) {
        let v: Value = serde_json::from_str(&text).unwrap_or(json!({}));
        v.get("identities").and_then(|x| x.as_array()).cloned().unwrap_or_default()
            .into_iter().filter_map(|x| serde_json::from_value::<Identity>(x).ok()).collect()
    } else { Vec::new() };
    let key = server_key(&identity.server);
    list.retain(|x| server_key(&x.server) != key);
    list.push(identity.clone());
    let obj = json!({"identities": list});
    atomic_write(path, serde_json::to_string_pretty(&obj).unwrap().as_bytes())?;
    Ok(())
}

pub fn clear_identity(paths: &Paths, server: &str) -> Result<(), SyncError> {
    let path = &paths.sync_session_file;
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()); };
    let v: Value = serde_json::from_str(&text).unwrap_or(json!({}));
    let mut list: Vec<Identity> = v.get("identities").and_then(|x| x.as_array()).cloned().unwrap_or_default()
        .into_iter().filter_map(|x| serde_json::from_value::<Identity>(x).ok()).collect();
    let key = server_key(server);
    list.retain(|x| server_key(&x.server) != key);
    let obj = json!({"identities": list});
    atomic_write(path, serde_json::to_string_pretty(&obj).unwrap().as_bytes())?;
    Ok(())
}

fn server_key(server: &str) -> String {
    server.trim().trim_end_matches('/').to_lowercase()
}

pub fn load_meta(paths: &Paths) -> Meta {
    std::fs::read_to_string(&paths.sync_meta_file).ok()
        .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
pub fn save_meta(paths: &Paths, meta: &Meta) -> Result<(), SyncError> {
    atomic_write(&paths.sync_meta_file, serde_json::to_string_pretty(meta).unwrap().as_bytes())?;
    Ok(())
}

pub fn load_conflicts(paths: &Paths) -> Vec<Conflict> {
    let Ok(text) = std::fs::read_to_string(&paths.sync_conflicts_file) else { return Vec::new(); };
    text.lines().filter_map(|l| { let l=l.trim(); if l.is_empty()||l.starts_with('#'){None}else{serde_json::from_str(l).ok()} }).collect()
}
pub fn save_conflicts(paths: &Paths, conflicts: &[Conflict]) -> Result<(), SyncError> {
    let mut out = String::new();
    for c in conflicts { out.push_str(&serde_json::to_string(c).unwrap()); out.push('\n'); }
    atomic_write(&paths.sync_conflicts_file, out.as_bytes())?;
    Ok(())
}

pub fn login(paths: &Paths, server: &str, account: &str, password: &str) -> Result<Identity, SyncError> {
    let cookie = paths.sync_dir.join("cookies.txt");
    let form = vec![
        ("account", account.to_string()),
        ("password", password.to_string()),
        ("client", "chrome".to_string()),
    ];
    let resp = curl_post(server, "v63/user/login", &form, &cookie)?;
    let v: Value = serde_json::from_str(&resp).map_err(|_| SyncError::BadResponse(resp.clone()))?;
    let status = v.get("status").and_then(|x| x.as_i64()).unwrap_or(-999);
    if status != 0 {
        let msg = v.get("errMsg").and_then(|x| x.as_str()).unwrap_or("identifiants invalides");
        return Err(SyncError::LoginRequired(msg.to_string()));
    }
    let id = Identity {
        server: server.trim().to_string(),
        acct: v.get("acct").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        name: v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        pid: v.get("pid").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        uid: v.get("uid").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        jsession_id: v.get("jsessionId").and_then(|x| x.as_str()).unwrap_or("").to_string(),
    };
    if id.uid.is_empty() || id.acct.is_empty() { return Err(SyncError::BadResponse("login sans uid/acct".into())); }
    save_identity(paths, &id)?;
    Ok(id)
}

fn value_for_project(p: &Project) -> Value { serde_json::to_value(p).unwrap() }
fn value_for_task(t: &Task) -> Value { serde_json::to_value(t).unwrap() }
fn value_for_subtask(s: &Subtask) -> Value { serde_json::to_value(s).unwrap() }
fn value_for_schedule(s: &Schedule) -> Value { serde_json::to_value(s).unwrap() }
fn value_for_pomodoro(p: &Pomodoro) -> Value { serde_json::to_value(p).unwrap() }

fn records_differ<T: Serialize>(a: &T, b: &T) -> bool {
    serde_json::to_value(a).ok() != serde_json::to_value(b).ok()
}

fn merge_vec<T: Serialize + Clone>(local: &mut Vec<T>, base: &[T], remote: &[T], id: fn(&T)->&str, kind: &str, conflicts: &mut Vec<Conflict>, now: i64) {
    // index base
    let mut base_map: BTreeMap<String, T> = BTreeMap::new();
    for x in base { base_map.insert(id(x).to_string(), x.clone()); }
    for r in remote {
        let rid = id(r).to_string();
        if let Some(li) = local.iter().position(|x| id(x) == rid) {
            let l = &local[li];
            let b = base_map.get(&rid);
            let local_changed = b.map(|bv| records_differ(l, bv)).unwrap_or(true);
            let remote_changed = b.map(|bv| records_differ(r, bv)).unwrap_or(true);
            if !local_changed && remote_changed {
                local[li] = r.clone();
            } else if local_changed && remote_changed && records_differ(l, r) {
                // conflict: keep local, record remote
                conflicts.retain(|c| !(c.kind==kind && c.id==rid));
                conflicts.push(Conflict { kind: kind.to_string(), id: rid.clone(), field: "*".into(), local: serde_json::to_string(l).unwrap_or_default(), remote: serde_json::to_string(r).unwrap_or_default(), at: now });
                // keep local
            } else if !local_changed && !remote_changed {
                // same
            }
            // local changed only => keep local
        } else {
            // new remote record
            local.push(r.clone());
        }
    }
    // local-only records (not in base, not in remote) are kept as new/pending push.
}

fn collect_dirty<T: Serialize + Clone>(local: &[T], base: &[T], id: fn(&T)->&str) -> Vec<T> {
    let mut base_map: BTreeMap<String, T> = BTreeMap::new();
    for x in base { base_map.insert(id(x).to_string(), x.clone()); }
    let mut out = Vec::new();
    for l in local {
        let lid = id(l).to_string();
        match base_map.get(&lid) {
            Some(b) => if records_differ(l, b) { out.push(l.clone()); },
            None => out.push(l.clone()),
        }
    }
    out
}

pub fn pending_changes(local: &DataSet, base: &DataSet) -> usize {
    collect_dirty(&local.projects, &base.projects, |p| &p.id).len()
    + collect_dirty(&local.tasks, &base.tasks, |t| &t.id).len()
    + collect_dirty(&local.subtasks, &base.subtasks, |s| &s.id).len()
    + collect_dirty(&local.schedules, &base.schedules, |s| &s.id).len()
}

pub fn sync_now(paths: &Paths, server: &str) -> Result<SyncReport, SyncError> {
    let identity = load_identity(paths, server)?.ok_or(SyncError::NotLoggedIn)?;
    let mut meta = load_meta(paths);
    let mut base = store::load_base(&paths.sync_base_file);
    let mut conflicts = load_conflicts(paths);
    let (mut local, warnings_load) = store::load_dataset(&paths.tasks_file);
    let mut report = SyncReport { warnings: warnings_load, ..Default::default() };

    // reset meta if server changed
    let key = server_key(server);
    if !meta.server.is_empty() && server_key(&meta.server) != key {
        report.warnings.push(format!("Serveur changé ({} -> {}): cursor/base/conflicts locaux réinitialisés, données locales conservées.", meta.server, server));
        meta = Meta::default();
        base = DataSet::default();
        conflicts.clear();
    }
    if !meta.uid.is_empty() && meta.uid != identity.uid {
        return Err(SyncError::LoginRequired(format!("Le compte connecté ({}) diffère du compte de la base locale ({}). Déconnectez/effacez l'état sync si vous voulez changer de compte.", identity.uid, meta.uid)));
    }
    if meta.client_id.is_empty() {
        meta.client_id = format!("planning-{}", simple_uuid());
    }
    meta.server = server.to_string();
    meta.uid = identity.uid.clone();
    let first_sync = meta.timestamp == 0;

    // ---- PULL ----
    let cookie = paths.sync_dir.join("cookies.txt");
    let ts_s = meta.timestamp.to_string();
    let pull_form: Vec<(&str, String)> = vec![
        ("timestamp", ts_s),
        ("clientId", meta.client_id.clone()),
        ("client", "chrome".to_string()),
        ("projects", "[]".to_string()),
        ("tasks", "[]".to_string()),
        ("subtasks", "[]".to_string()),
        ("pomodoros", "[]".to_string()),
        ("schedules", "[]".to_string()),
        ("acct", identity.acct.clone()),
        ("name", identity.name.clone()),
        ("pid", identity.pid.clone()),
        ("uid", identity.uid.clone()),
    ];
    let pull_resp = curl_post(server, "v64/sync", &pull_form, &cookie)?;
    let pull_v: Value = serde_json::from_str(&pull_resp).map_err(|_| SyncError::BadResponse(pull_resp.clone()))?;
    let status = pull_v.get("status").and_then(|x| x.as_i64()).unwrap_or(-999);
    if status == -1 || status == -2 || status == -9 {
        return Err(SyncError::LoginRequired(format!("status {status}")));
    }
    if status != 0 {
        return Err(SyncError::BadResponse(format!("status {status}: {}", pull_resp)));
    }
    let new_ts = pull_v.get("timestamp").and_then(|x| x.as_i64()).unwrap_or(meta.timestamp);
    let remote_projects = parse_array::<Project>(&pull_v, "projects");
    let remote_tasks = parse_array::<Task>(&pull_v, "tasks");
    let remote_subtasks = parse_array::<Subtask>(&pull_v, "subtasks");
    let remote_pomodoros = parse_array::<Pomodoro>(&pull_v, "pomodoros");
    let remote_schedules = parse_array::<Schedule>(&pull_v, "schedules");
    report.pulled = remote_projects.len()+remote_tasks.len()+remote_subtasks.len()+remote_schedules.len()+remote_pomodoros.len();

    let now = now_millis();
    merge_vec(&mut local.projects, &base.projects, &remote_projects, |p| &p.id, "project", &mut conflicts, now);
    merge_vec(&mut local.tasks, &base.tasks, &remote_tasks, |t| &t.id, "task", &mut conflicts, now);
    merge_vec(&mut local.subtasks, &base.subtasks, &remote_subtasks, |s| &s.id, "subtask", &mut conflicts, now);
    merge_vec(&mut local.schedules, &base.schedules, &remote_schedules, |s| &s.id, "schedule", &mut conflicts, now);
    merge_vec(&mut local.pomodoros, &base.pomodoros, &remote_pomodoros, |p| &p.id, "pomodoro", &mut conflicts, now);

    // apply remote deletions / state from server: rows come as full rows; merge_vec already replaced.
    // Update base to reflect remote+merged state before push? We'll set base to "server agreed" after successful push/pull.
    // Save local after pull merge.
    store::save_dataset(&paths.tasks_file, &local)?;
    // Update base with remote items merged in (conservative: set base to local for records that match remote or were taken)
    // Simpler: after pull, set base to a snapshot where remote-known records equal remote, others keep previous base.
    apply_remote_to_base(&mut base, &remote_projects, &remote_tasks, &remote_subtasks, &remote_schedules, &remote_pomodoros);
    // but also for records where local==remote after merge (no conflict), base should equal that.
    sync_base_with_local_for_clean(&local, &mut base);
    store::save_base(&paths.sync_base_file, &base)?;
    meta.timestamp = new_ts;
    meta.last_sync = now;
    save_meta(paths, &meta)?;
    save_conflicts(paths, &conflicts)?;

    // ---- PUSH (only if not first sync and there are dirty records) ----
    let dirty_projects = collect_dirty(&local.projects, &base.projects, |p| &p.id);
    let dirty_tasks = collect_dirty(&local.tasks, &base.tasks, |t| &t.id);
    let dirty_subtasks = collect_dirty(&local.subtasks, &base.subtasks, |s| &s.id);
    let dirty_schedules = collect_dirty(&local.schedules, &base.schedules, |s| &s.id);
    // pomodoros: we don't create them; don't push
    let push_count = dirty_projects.len()+dirty_tasks.len()+dirty_subtasks.len()+dirty_schedules.len();
    if push_count > 0 && !first_sync {
        // filter out records that have unresolved conflicts
        let dirty_projects: Vec<Project> = dirty_projects.into_iter().filter(|p| !conflicts.iter().any(|c| c.kind=="project" && c.id==p.id)).collect();
        let dirty_tasks: Vec<Task> = dirty_tasks.into_iter().filter(|t| !conflicts.iter().any(|c| c.kind=="task" && c.id==t.id)).collect();
        let dirty_subtasks: Vec<Subtask> = dirty_subtasks.into_iter().filter(|s| !conflicts.iter().any(|c| c.kind=="subtask" && c.id==s.id)).collect();
        let dirty_schedules: Vec<Schedule> = dirty_schedules.into_iter().filter(|s| !conflicts.iter().any(|c| c.kind=="schedule" && c.id==s.id)).collect();
        let push_count2 = dirty_projects.len()+dirty_tasks.len()+dirty_subtasks.len()+dirty_schedules.len();
        if push_count2 > 0 {
            let cookie2 = paths.sync_dir.join("cookies.txt");
            let ts_s2 = meta.timestamp.to_string();
            let push_form: Vec<(&str, String)> = vec![
                ("timestamp", ts_s2),
                ("clientId", meta.client_id.clone()),
                ("client", "chrome".to_string()),
                ("projects", serde_json::to_string(&dirty_projects.iter().map(|p| p.wire_value()).collect::<Vec<_>>()).unwrap()),
                ("tasks", serde_json::to_string(&dirty_tasks.iter().map(|t| t.wire_value()).collect::<Vec<_>>()).unwrap()),
                ("subtasks", serde_json::to_string(&dirty_subtasks.iter().map(|s| s.wire_value()).collect::<Vec<_>>()).unwrap()),
                ("pomodoros", "[]".to_string()),
                ("schedules", serde_json::to_string(&dirty_schedules.iter().map(|s| s.wire_value()).collect::<Vec<_>>()).unwrap()),
                ("acct", identity.acct.clone()),
                ("name", identity.name.clone()),
                ("pid", identity.pid.clone()),
                ("uid", identity.uid.clone()),
            ];
            let push_resp = curl_post(server, "v64/sync", &push_form, &cookie2)?;
            let push_v: Value = serde_json::from_str(&push_resp).map_err(|_| SyncError::BadResponse(push_resp.clone()))?;
            let st = push_v.get("status").and_then(|x| x.as_i64()).unwrap_or(-999);
            if st == -1 || st == -2 || st == -9 { return Err(SyncError::LoginRequired(format!("status {st}"))); }
            if st != 0 { return Err(SyncError::BadResponse(format!("status {st}: {}", push_resp))); }
            let new_ts2 = push_v.get("timestamp").and_then(|x| x.as_i64()).unwrap_or(meta.timestamp);
            // mark pushed records as base
            for p in &dirty_projects { upsert_base_project(&mut base, p.clone()); }
            for t in &dirty_tasks { upsert_base_task(&mut base, t.clone()); }
            for s in &dirty_subtasks { upsert_base_subtask(&mut base, s.clone()); }
            for s in &dirty_schedules { upsert_base_schedule(&mut base, s.clone()); }
            // apply echo/other records from push response
            let rp = parse_array::<Project>(&push_v, "projects");
            let rt = parse_array::<Task>(&push_v, "tasks");
            let rs = parse_array::<Subtask>(&push_v, "subtasks");
            let rsch = parse_array::<Schedule>(&push_v, "schedules");
            let rpom = parse_array::<Pomodoro>(&push_v, "pomodoros");
            if !rp.is_empty()||!rt.is_empty()||!rs.is_empty()||!rsch.is_empty()||!rpom.is_empty() {
                merge_vec(&mut local.projects, &base.projects, &rp, |p| &p.id, "project", &mut conflicts, now);
                merge_vec(&mut local.tasks, &base.tasks, &rt, |t| &t.id, "task", &mut conflicts, now);
                merge_vec(&mut local.subtasks, &base.subtasks, &rs, |s| &s.id, "subtask", &mut conflicts, now);
                merge_vec(&mut local.schedules, &base.schedules, &rsch, |s| &s.id, "schedule", &mut conflicts, now);
                merge_vec(&mut local.pomodoros, &base.pomodoros, &rpom, |p| &p.id, "pomodoro", &mut conflicts, now);
                apply_remote_to_base(&mut base, &rp, &rt, &rs, &rsch, &rpom);
                store::save_dataset(&paths.tasks_file, &local)?;
            }
            store::save_base(&paths.sync_base_file, &base)?;
            meta.timestamp = new_ts2;
            meta.last_sync = now_millis();
            save_meta(paths, &meta)?;
            save_conflicts(paths, &conflicts)?;
            report.pushed = push_count2;
        }
    }

    report.conflicts = conflicts.len();
    report.message = format!("Sync OK. Pull: {} objets, Push: {} objets, Conflits: {}.", report.pulled, report.pushed, report.conflicts);
    Ok(report)
}

fn parse_array<T: for<'de> Deserialize<'de>>(v: &Value, key: &str) -> Vec<T> {
    v.get(key).and_then(|x| x.as_array()).cloned().unwrap_or_default()
        .into_iter().filter_map(|x| serde_json::from_value(x).ok()).collect()
}

fn upsert_base_project(base: &mut DataSet, p: Project) { if let Some(x)=base.projects.iter_mut().find(|x|x.id==p.id){*x=p;} else {base.projects.push(p);} }
fn upsert_base_task(base: &mut DataSet, t: Task) { if let Some(x)=base.tasks.iter_mut().find(|x|x.id==t.id){*x=t;} else {base.tasks.push(t);} }
fn upsert_base_subtask(base: &mut DataSet, s: Subtask) { if let Some(x)=base.subtasks.iter_mut().find(|x|x.id==s.id){*x=s;} else {base.subtasks.push(s);} }
fn upsert_base_schedule(base: &mut DataSet, s: Schedule) { if let Some(x)=base.schedules.iter_mut().find(|x|x.id==s.id){*x=s;} else {base.schedules.push(s);} }
fn upsert_base_pomodoro(base: &mut DataSet, p: Pomodoro) { if let Some(x)=base.pomodoros.iter_mut().find(|x|x.id==p.id){*x=p;} else {base.pomodoros.push(p);} }

fn apply_remote_to_base(base: &mut DataSet, projects: &[Project], tasks: &[Task], subtasks: &[Subtask], schedules: &[Schedule], pomodoros: &[Pomodoro]) {
    for p in projects { upsert_base_project(base, p.clone()); }
    for t in tasks { upsert_base_task(base, t.clone()); }
    for s in subtasks { upsert_base_subtask(base, s.clone()); }
    for s in schedules { upsert_base_schedule(base, s.clone()); }
    for p in pomodoros { upsert_base_pomodoro(base, p.clone()); }
}

fn sync_base_with_local_for_clean(local: &DataSet, base: &mut DataSet) {
    // for any local record that has no base and was not pushed (shouldn't happen), leave it.
    // for records equal to remote-applied state this is already fine.
    // also ensure base contains entries for local items that match base? no-op.
    let _ = (local, base);
}

fn simple_uuid() -> String {
    // not cryptographic; good enough for clientId
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    format!("{:x}-{:x}", n, std::process::id())
}
