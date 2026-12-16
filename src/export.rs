use std::path::Path;
use crate::model::{DataSet, Task, Subtask};
use crate::plan::{Planning, parse_hhmm};
use crate::timeutil::{days_in_range, format_date_human, parse_date, now_millis, millis_to_local_date};
use crate::paths::atomic_write;

pub struct ExportContext<'a> {
    pub planning: &'a Planning,
    pub data: &'a DataSet,
}

fn project_name(data: &DataSet, task: &Task) -> String {
    if task.project_id.is_empty() || task.project_id == crate::model::INBOX_ID { return "Inbox".into(); }
    data.project(&task.project_id).map(|p| p.name.clone()).unwrap_or_else(|| "Inbox".into())
}

fn project_color(data: &DataSet, task: &Task) -> Option<String> {
    let p = data.project(&task.project_id)?;
    let s = p.color.trim().trim_start_matches('#');
    if s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()) { return Some(format!("#{}", s)); }
    if s.len() == 8 && s.chars().all(|c| c.is_ascii_hexdigit()) { return Some(format!("#{}", &s[0..6])); }
    None
}

fn tag_names(data: &DataSet, task: &Task) -> Vec<String> {
    task.tag_ids().iter().filter_map(|id| data.project(id)).filter(|p| p.is_tag()).map(|p| p.name.clone()).collect()
}

fn priority_label(p: i32) -> &'static str { crate::model::priority_label(p) }

fn subtasks_for<'a>(data: &'a DataSet, task_id: &str) -> Vec<&'a Subtask> { data.active_subtasks_of(task_id) }

fn schedules_for_day_slot(data: &DataSet, date: jiff::civil::Date, slot_start: &str, slot_end: &str) -> Vec<(crate::model::Schedule, Option<Task>)> {
    let (sh,sm) = parse_hhmm(slot_start).unwrap_or((0,0));
    let (eh,em) = parse_hhmm(slot_end).unwrap_or((23,59));
    let start_ms = crate::timeutil::date_time_to_millis(date, sh, sm).unwrap_or(0);
    let end_ms = crate::timeutil::date_time_to_millis(date, eh, em).unwrap_or(0);
    let mut out = Vec::new();
    for s in data.active_schedules() {
        let ss = s.start_date();
        let se = s.end_date;
        // overlap with slot
        if ss < end_ms && se > start_ms {
            let task = data.task(&s.task_id).cloned();
            out.push((s.clone(), task));
        }
    }
    out.sort_by_key(|(s,_)| s.start_date());
    out
}

fn week_chunks(days: &[jiff::civil::Date]) -> Vec<Vec<jiff::civil::Date>> {
    if days.is_empty() { return Vec::new(); }
    let mut weeks: Vec<Vec<jiff::civil::Date>> = Vec::new();
    let mut cur: Vec<jiff::civil::Date> = Vec::new();
    for d in days {
        let weekday = d.weekday().to_monday_one_offset(); // 1=Mon..7=Sun
        let monday = d.checked_sub(jiff::Span::new().days(i64::from(weekday - 1))).ok();
        let key = monday.map(|m| (m.year(), m.month() as i16, m.day() as i16));
        let cur_key = cur.first().and_then(|fd| {
            let wd = fd.weekday().to_monday_one_offset();
            fd.checked_sub(jiff::Span::new().days(i64::from(wd - 1))).ok().map(|m| (m.year(), m.month() as i16, m.day() as i16))
        });
        if cur.is_empty() || key == cur_key {
            cur.push(*d);
        } else {
            weeks.push(cur);
            cur = vec![*d];
        }
    }
    if !cur.is_empty() { weeks.push(cur); }
    weeks
}

pub fn export_html(ctx: &ExportContext, path: &Path) -> std::io::Result<()> {
    let days = days_in_range(&ctx.planning.start_date, &ctx.planning.end_date);
    let weeks = week_chunks(&days);
    let mut html = String::new();
    html.push_str("<!doctype html><html><head><meta charset='utf-8'>");
    html.push_str(&format!("<title>{}</title>", escape(&ctx.planning.name)));
    html.push_str(r#"<style>
@page { size: A4 landscape; margin: 8mm; }
* { box-sizing: border-box; }
body { font-family: "Inter", "Segoe UI", "Noto Sans", Arial, sans-serif; font-size: 9pt; color: #1f2937; margin: 0; }
.page { page-break-after: always; break-after: page; }
.page:last-child { page-break-after: auto; break-after: auto; }
.header { display: flex; justify-content: space-between; align-items: flex-end; margin-bottom: 8px; padding-bottom: 6px; border-bottom: 2px solid #dbe4ee; }
h1 { font-size: 18pt; margin: 0; color: #0f2742; letter-spacing: 0.2px; }
.meta { color: #5b6b7c; font-size: 8.5pt; text-align: right; }
.week-block { margin-bottom: 10px; }
.week-title { font-size: 9.5pt; font-weight: 700; color: #334e68; margin: 0 0 4px 2px; }
table { width: 100%; border-collapse: separate; border-spacing: 0; table-layout: fixed; border: 1px solid #cfd8e3; border-radius: 6px; overflow: hidden; }
thead { display: table-header-group; }
tr { page-break-inside: avoid; break-inside: avoid; }
th, td { border-right: 1px solid #d7e0ea; border-bottom: 1px solid #d7e0ea; vertical-align: top; padding: 3px 4px; overflow: hidden; }
th:last-child, td:last-child { border-right: none; }
tbody tr:last-child td { border-bottom: none; }
th { background: #edf3f8; font-size: 8.5pt; text-align: center; color: #243b53; padding: 5px 4px; }
.slot { font-weight: 700; width: 88px; background: #f7f9fc; font-size: 8.5pt; color: #243b53; }
.slot .time { font-weight: 500; color: #627d98; font-size: 7.5pt; margin-top: 2px; }
.daycell { min-height: 34px; }
.task { margin: 2px 0; padding: 3px 4px; border-left: 3px solid #4a7ab5; background: #f8fbff; border-radius: 2px; page-break-inside: avoid; break-inside: avoid; }
.task .title { font-weight: 600; font-size: 8.8pt; line-height: 1.2; word-wrap: break-word; color: #102a43; }
.task .proj { color: #627d98; font-size: 7.3pt; word-wrap: break-word; margin-top: 1px; }
.flag { display: inline-block; width: 8px; height: 8px; border-radius: 2px; margin-right: 4px; vertical-align: middle; }
.p0 { background: #a0a0a0; } .p1 { background: #4285f4; } .p2 { background: #f29900; } .p3 { background: #d93025; }
.done { border-left-color: #9aa5b1; background: #f5f7fa; }
.done .title, .done .proj { color: #7b8794; }
.done .title { text-decoration: line-through; }
@media print { body { -webkit-print-color-adjust: exact; print-color-adjust: exact; } }
</style></head><body>"#);

    if ctx.planning.slots.is_empty() {
        html.push_str(&format!("<h1>{}</h1>", escape(&ctx.planning.name)));
        html.push_str("<p>Aucune période configurée.</p></body></html>");
        return atomic_write(path, html.as_bytes());
    }

    let mut i = 0usize;
    while i < weeks.len() {
        html.push_str("<div class='page'>");
        html.push_str("<div class='header'>");
        html.push_str(&format!("<h1>{}</h1>", escape(&ctx.planning.name)));
        html.push_str(&format!("<div class='meta'>Période : {} au {}</div>", escape(&ctx.planning.start_date), escape(&ctx.planning.end_date)));
        html.push_str("</div>");

        for (offset, week_days) in weeks.iter().skip(i).take(2).enumerate() {
            let wi = i + offset + 1;
            html.push_str("<div class='week-block'>");
            let week_label = if let (Some(first), Some(last)) = (week_days.first(), week_days.last()) {
                format!("Semaine {} — {} au {}", wi, format_date_human(*first), format_date_human(*last))
            } else { format!("Semaine {}", wi) };
            html.push_str(&format!("<div class='week-title'>{}</div>", escape(&week_label)));

            html.push_str("<table><thead><tr><th class='slot'>Créneau</th>");
            for d in week_days { html.push_str(&format!("<th>{}</th>", escape(&format_date_human(*d)))); }
            html.push_str("</tr></thead><tbody>");

            for slot in &ctx.planning.slots {
                html.push_str("<tr>");
                html.push_str(&format!("<td class='slot'>{}<div class='time'>{}–{}</div></td>", escape(&slot.name), escape(&slot.start), escape(&slot.end)));
                for d in week_days {
                    html.push_str("<td class='daycell'>");
                    let items = schedules_for_day_slot(ctx.data, *d, &slot.start, &slot.end);
                    for (_sched, task_opt) in items {
                        if let Some(task) = task_opt {
                            let done = task.is_finished || task.state == 1;
                            let cls = if done { "task done" } else { "task" };
                            let proj = project_name(ctx.data, &task);
                            let pcls = match task.priority { 1 => "p1", 2 => "p2", 3 => "p3", _ => "p0" };
                            let color = project_color(ctx.data, &task);
                            let style = if let Some(c) = &color {
                                format!(" style='background:{}22;border-left-color:{}'", c, c)
                            } else {
                                String::new()
                            };
                            let flag = if task.priority > 0 { format!("<span class='flag {}'></span>", pcls) } else { String::new() };
                            html.push_str(&format!("<div class='{}'{}><div class='title'>{}{}</div><div class='proj'>{}</div></div>",
                                cls, style, flag, escape(&task.name), escape(&proj)));
                        } else {
                            html.push_str("<div class='task'><div class='proj'>(tâche supprimée)</div></div>");
                        }
                    }
                    html.push_str("</td>");
                }
                html.push_str("</tr>");
            }
            html.push_str("</tbody></table>");
            html.push_str("</div>");
        }

        html.push_str("</div>");
        i += 2;
    }

    html.push_str("</body></html>");
    atomic_write(path, html.as_bytes())
}

pub fn export_json(ctx: &ExportContext, path: &Path) -> std::io::Result<()> {
    let days = days_in_range(&ctx.planning.start_date, &ctx.planning.end_date);
    let mut items = Vec::new();
    for d in &days {
        for slot in &ctx.planning.slots {
            for (sched, task_opt) in schedules_for_day_slot(ctx.data, *d, &slot.start, &slot.end) {
                items.push(serde_json::json!({
                    "date": d.to_string(),
                    "slot": slot.name,
                    "slot_start": slot.start,
                    "slot_end": slot.end,
                    "schedule_id": sched.id,
                    "task_id": sched.task_id,
                    "subtask_id": sched.subtask_id,
                    "task": task_opt.as_ref().map(|t| serde_json::json!({
                        "name": t.name, "project": project_name(ctx.data, t), "tags": tag_names(ctx.data, t), "priority": t.priority, "is_finished": t.is_finished, "remark": t.remark
                    })),
                }));
            }
        }
    }
    let out = serde_json::json!({
        "planning": ctx.planning,
        "exported_at": now_millis(),
        "items": items,
    });
    atomic_write(path, serde_json::to_string_pretty(&out).unwrap().as_bytes())
}

pub fn export_csv(ctx: &ExportContext, path: &Path) -> std::io::Result<()> {
    let days = days_in_range(&ctx.planning.start_date, &ctx.planning.end_date);
    let mut out = String::from("date,slot,slot_start,slot_end,task_id,task_name,project,tags,priority,finished,subtask_id\n");
    for d in &days {
        for slot in &ctx.planning.slots {
            for (sched, task_opt) in schedules_for_day_slot(ctx.data, *d, &slot.start, &slot.end) {
                let (name, project, tags, prio, done) = if let Some(t) = &task_opt {
                    (t.name.clone(), project_name(ctx.data, t), tag_names(ctx.data, t).join("|"), t.priority.to_string(), t.is_finished.to_string())
                } else { (String::new(), String::new(), String::new(), String::new(), String::new()) };
                out.push_str(&format!("{},{},{},{},{},{},{},{},{},{},{}\n",
                    d, csv(&slot.name), slot.start, slot.end, csv(&sched.task_id), csv(&name), csv(&project), csv(&tags), prio, done, csv(&sched.subtask_id)));
            }
        }
    }
    atomic_write(path, out.as_bytes())
}

pub fn export_ics(ctx: &ExportContext, path: &Path) -> std::io::Result<()> {
    let days = days_in_range(&ctx.planning.start_date, &ctx.planning.end_date);
    let mut out = String::new();
    out.push_str("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//planning//FR\r\nCALSCALE:GREGORIAN\r\n");
    for d in &days {
        for slot in &ctx.planning.slots {
            for (sched, task_opt) in schedules_for_day_slot(ctx.data, *d, &slot.start, &slot.end) {
                let Some(task) = task_opt else { continue; };
                let (sh,sm)=parse_hhmm(&slot.start).unwrap_or((8,0));
                let (eh,em)=parse_hhmm(&slot.end).unwrap_or((9,0));
                let dtstart = format!("{:04}{:02}{:02}T{:02}{:02}00", d.year(), d.month(), d.day(), sh, sm);
                let dtend = format!("{:04}{:02}{:02}T{:02}{:02}00", d.year(), d.month(), d.day(), eh, em);
                let uid = format!("{}@planning", sched.id);
                let desc = format!("Projet: {}\\nTags: {}\\nPriorité: {}\\n{}",
                    ics_escape(&project_name(ctx.data, &task)), ics_escape(&tag_names(ctx.data, &task).join(", ")), priority_label(task.priority), ics_escape(&task.remark));
                out.push_str("BEGIN:VEVENT\r\n");
                out.push_str(&format!("UID:{}\r\n", ics_escape(&uid)));
                out.push_str(&format!("DTSTART:{}\r\n", dtstart));
                out.push_str(&format!("DTEND:{}\r\n", dtend));
                out.push_str(&format!("SUMMARY:{}\r\n", ics_escape(&task.name)));
                out.push_str(&format!("DESCRIPTION:{}\r\n", desc));
                out.push_str("END:VEVENT\r\n");
            }
        }
    }
    out.push_str("END:VCALENDAR\r\n");
    atomic_write(path, out.as_bytes())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn csv(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}
fn ics_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n")
}

pub fn export_pdf(ctx: &ExportContext, path: &Path) -> Result<(), String> {
    // Generate a print-ready HTML next to it, then try headless browser to render PDF.
    let html_path = path.with_extension("html");
    export_html(ctx, &html_path).map_err(|e| e.to_string())?;
    let html_url = format!("file://{}", html_path.display());
    let candidates: &[(&str, &[&str])] = &[
        ("chromium", &["--headless=new", "--disable-gpu", "--print-to-pdf=" , "--no-pdf-header-footer", ""]),
        ("chromium-browser", &["--headless=new", "--disable-gpu", "--print-to-pdf=" , "--no-pdf-header-footer", ""]),
        ("google-chrome-stable", &["--headless=new", "--disable-gpu", "--print-to-pdf=" , "--no-pdf-header-footer", ""]),
        ("brave", &["--headless=new", "--disable-gpu", "--print-to-pdf=" , "--no-pdf-header-footer", ""]),
    ];
    for (bin, _) in candidates {
        let out = std::process::Command::new(bin)
            .arg("--headless=new")
            .arg("--disable-gpu")
            .arg(format!("--print-to-pdf={}", path.display()))
            .arg("--no-pdf-header-footer")
            .arg("--print-to-pdf-no-header")
            .arg(&html_url)
            .output();
        if let Ok(o) = out {
            if o.status.success() && path.exists() {
                return Ok(());
            }
        }
    }
    // fallback: try wkhtmltopdf
    let out = std::process::Command::new("wkhtmltopdf")
        .arg("-O").arg("Landscape")
        .arg(html_path.as_os_str())
        .arg(path.as_os_str())
        .output();
    if let Ok(o) = out {
        if o.status.success() && path.exists() { return Ok(()); }
    }
    Err(format!("PDF automatique indisponible (chromium/wkhtmltopdf non trouvé). Un fichier HTML imprimable a été créé: {}", html_path.display()))
}
