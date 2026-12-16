use eframe::egui;
use crate::config::Config;
use crate::model::{self, DataSet, Task, Subtask, Schedule, Project, INBOX_ID};
use crate::paths::Paths;
use crate::plan::{self, Planning, DaySlot};
use crate::store;
use crate::sync;
use crate::timeutil;
use crate::export::{self, ExportContext};

const CALENDAR_SCROLL_SPEED: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page { Plannings, Planning, Tasks, Sync, Settings }

pub struct PlanningApp {
    paths: Paths,
    config: Config,
    data: DataSet,
    base: DataSet,
    plans: Vec<Planning>,
    selected_plan: Option<String>,
    page: Page,

    // task editor
    selected_task: Option<String>,
    selected_tasks: std::collections::HashSet<String>,
    last_task_click: Option<String>,
    task_sort: String, // alpha | project | tag
    new_task_name: String,
    new_subtask_name: String,
    task_search: String,
    filter_project: String,
    filter_tag: String,
    filter_priority: i32, // -1 any
    filter_status: String, // all/open/done
    filter_unplanned: bool,

    // planning editor
    new_plan_name: String,
    slot_name: String,
    slot_start: String,
    slot_end: String,

    // sync/login
    login_password: String,
    sync_message: String,
    sync_busy: bool,

    // export/status
    status: String,

    // drag
    drag_task: Option<String>,
    cal_scroll_x: f32,

    // creation
    new_project_name: String,
    new_tag_name: String,

    // bulk
    bulk_project: String,
    bulk_priority: i32,
    bulk_tag: String,
}

impl PlanningApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let paths = Paths::discover();
        let _ = paths.ensure_dirs();
        let config = Config::load(&paths.config_file);
        let (data, warnings) = store::load_dataset(&paths.tasks_file);
        let base = store::load_base(&paths.sync_base_file);
        let mut plans = store::load_plans(&paths.plans_file);
        let selected_plan = plans.first().map(|p| p.id.clone());
        let status = if warnings.is_empty() { "Prêt.".into() } else { format!("Avertissements: {}", warnings.join(" | ")) };
        Self {
            paths, config, data, base, plans, selected_plan,
            page: Page::Planning,
            selected_task: None,
            selected_tasks: std::collections::HashSet::new(),
            last_task_click: None,
            task_sort: "alpha".into(),
            new_task_name: String::new(),
            new_subtask_name: String::new(),
            task_search: String::new(),
            filter_project: String::new(),
            filter_tag: String::new(),
            filter_priority: -1,
            filter_status: "open".into(),
            filter_unplanned: false,
            new_plan_name: String::new(),
            slot_name: "Période".into(),
            slot_start: "08:00".into(),
            slot_end: "10:00".into(),
            login_password: String::new(),
            sync_message: String::new(),
            sync_busy: false,
            status,
            drag_task: None,
            cal_scroll_x: 0.0,
            new_project_name: String::new(),
            new_tag_name: String::new(),
            bulk_project: String::new(),
            bulk_priority: 0,
            bulk_tag: String::new(),
        }
    }

    fn save_data(&mut self) {
        if let Err(e) = store::save_dataset(&self.paths.tasks_file, &self.data) {
            self.status = format!("Erreur sauvegarde données: {e}");
        }
    }
    fn save_plans(&mut self) {
        if let Err(e) = store::save_plans(&self.paths.plans_file, &self.plans) {
            self.status = format!("Erreur sauvegarde plannings: {e}");
        }
    }
    fn save_config(&mut self) {
        if let Err(e) = self.config.save(&self.paths.config_file) {
            self.status = format!("Erreur sauvegarde config: {e}");
        }
    }

    fn active_plan(&self) -> Option<&Planning> {
        let id = self.selected_plan.as_ref()?;
        self.plans.iter().find(|p| &p.id == id)
    }
    fn active_plan_mut(&mut self) -> Option<&mut Planning> {
        let id = self.selected_plan.clone()?;
        self.plans.iter_mut().find(|p| p.id == id)
    }

    fn ensure_plan(&mut self) {
        if self.plans.is_empty() {
            let mut p = Planning::default();
            p.id = new_id();
            p.name = "Mon planning".into();
            p.start_date = plan::week_start_string();
            p.end_date = plan::week_end_string();
            self.selected_plan = Some(p.id.clone());
            self.plans.push(p);
            self.save_plans();
        } else if self.selected_plan.is_none() {
            self.selected_plan = self.plans.first().map(|p| p.id.clone());
        }
    }

    fn pending_count(&self) -> usize { sync::pending_changes(&self.data, &self.base) }

    fn project_label(&self, project_id: &str) -> String {
        if project_id.is_empty() || project_id == INBOX_ID { return "Inbox".into(); }
        self.data.project(project_id).map(|p| p.name.clone()).unwrap_or_else(|| "Inbox".into())
    }

    fn parse_color(s: &str) -> Option<egui::Color32> {
        let s = s.trim().trim_start_matches('#');
        if s.len() == 6 {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            return Some(egui::Color32::from_rgb(r,g,b));
        }
        if s.len() == 8 {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            let a = u8::from_str_radix(&s[6..8], 16).ok()?;
            return Some(egui::Color32::from_rgba_unmultiplied(r,g,b,a));
        }
        None
    }

    fn project_color(&self, project_id: &str) -> Option<egui::Color32> {
        let p = self.data.project(project_id)?;
        Self::parse_color(&p.color)
    }

    fn task_accent_color(&self, task: &Task) -> egui::Color32 {
        self.project_color(&task.project_id).unwrap_or_else(|| {
            let (r,g,b) = model::priority_color_rgb(task.priority);
            egui::Color32::from_rgb(r,g,b)
        })
    }

    fn task_label(&self, task_id: &str) -> String {
        self.data.task(task_id).map(|t| t.name.clone()).unwrap_or_else(|| "(tâche supprimée)".into())
    }
}

impl eframe::App for PlanningApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.ensure_plan();
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("Planning");
                ui.separator();
                if ui.selectable_label(self.page==Page::Plannings, "Plannings").clicked() { self.page = Page::Plannings; }
                if ui.selectable_label(self.page==Page::Planning, "Calendrier").clicked() { self.page = Page::Planning; }
                if ui.selectable_label(self.page==Page::Tasks, "Tâches").clicked() { self.page = Page::Tasks; }
                if ui.selectable_label(self.page==Page::Sync, "Sync").clicked() { self.page = Page::Sync; }
                if ui.selectable_label(self.page==Page::Settings, "Paramètres/Export").clicked() { self.page = Page::Settings; }
                ui.separator();
                let pending = self.pending_count();
                ui.label(format!("Changements locaux: {}", pending));
                if let Some(p) = self.active_plan() { ui.label(format!("| Planning: {}", p.name)); }
            });
        });
        egui::Panel::bottom("bottom").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            match self.page {
                Page::Plannings => self.ui_plannings(ui),
                Page::Planning => self.ui_planning(ui),
                Page::Tasks => self.ui_tasks(ui),
                Page::Sync => self.ui_sync(ui),
                Page::Settings => self.ui_settings(ui),
            }
        });
    }
}

impl PlanningApp {
    fn ui_plannings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Plannings");
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.new_plan_name);
            if ui.button("Créer un planning").clicked() {
                let mut p = Planning::default();
                p.id = new_id();
                p.name = if self.new_plan_name.trim().is_empty() { "Nouveau planning".into() } else { self.new_plan_name.trim().to_string() };
                p.start_date = plan::week_start_string();
                p.end_date = plan::week_end_string();
                self.selected_plan = Some(p.id.clone());
                self.plans.push(p);
                self.new_plan_name.clear();
                self.save_plans();
            }
        });
        ui.separator();

        let mut to_delete: Option<String> = None;
        let mut to_duplicate: Option<Planning> = None;
        let mut to_remap: Option<String> = None;
        let ids: Vec<String> = self.plans.iter().map(|p| p.id.clone()).collect();
        for id in ids {
            let Some(p) = self.plans.iter_mut().find(|p| p.id == id) else { continue; };
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    let sel = self.selected_plan.as_ref() == Some(&p.id);
                    if ui.selectable_label(sel, &p.name).clicked() { self.selected_plan = Some(p.id.clone()); }
                    ui.label(format!("{} -> {}", p.start_date, p.end_date));
                    ui.label(format!("[{}]", p.status));
                });
                ui.horizontal(|ui| {
                    ui.label("Nom:");
                    ui.text_edit_singleline(&mut p.name);
                    ui.label("Début:");
                    ui.text_edit_singleline(&mut p.start_date);
                    ui.label("Fin:");
                    ui.text_edit_singleline(&mut p.end_date);
                    egui::ComboBox::from_id_salt(format!("status-{}", p.id)).selected_text(&p.status).show_ui(ui, |ui| {
                        ui.selectable_value(&mut p.status, "draft".into(), "brouillon");
                        ui.selectable_value(&mut p.status, "active".into(), "actif");
                        ui.selectable_value(&mut p.status, "archived".into(), "archivé");
                    });
                });
                ui.horizontal(|ui| {
                    if ui.button("Cette semaine").clicked() { p.start_date = plan::week_start_string(); p.end_date = plan::week_end_string(); }
                    if ui.button("Semaine prochaine").clicked() { p.start_date = plan::next_week_start_string(); p.end_date = plan::next_week_end_string(); }
                    if ui.button("Dupliquer").clicked() { to_duplicate = Some(p.clone()); }
                    if ui.button("Supprimer").clicked() { to_delete = Some(p.id.clone()); }
                });
                ui.collapsing("Périodes de la journée (créneaux)", |ui| {
                    let mut remove_idx: Option<usize> = None;
                    for i in 0..p.slots.len() {
                        ui.horizontal(|ui| {
                            ui.label(format!("#{}", i+1));
                            ui.add(egui::TextEdit::singleline(&mut p.slots[i].name).desired_width(120.0));
                            ui.label("Début");
                            ui.add(egui::TextEdit::singleline(&mut p.slots[i].start).desired_width(60.0));
                            ui.label("Fin");
                            ui.add(egui::TextEdit::singleline(&mut p.slots[i].end).desired_width(60.0));
                            if ui.button("Supprimer").clicked() { remove_idx = Some(i); }
                        });
                    }
                    if let Some(i) = remove_idx { p.slots.remove(i); }
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.slot_name).desired_width(120.0));
                        ui.add(egui::TextEdit::singleline(&mut self.slot_start).desired_width(60.0));
                        ui.add(egui::TextEdit::singleline(&mut self.slot_end).desired_width(60.0));
                        if ui.button("Ajouter période").clicked() {
                            p.slots.push(DaySlot { id: new_id(), name: self.slot_name.clone(), start: self.slot_start.clone(), end: self.slot_end.clone() });
                        }
                    });
                    ui.small("Exemple: Matin 08:00-10:00, Matin 10:00-12:00, Après-midi 14:00-16:00, Après-midi 16:00-18:00");
                    if ui.button("Réaligner les blocs sur les créneaux").clicked() {
                        to_remap = Some(p.id.clone());
                    }
                });
            });
            ui.add_space(4.0);
        }
        if let Some(mut p) = to_duplicate {
            p.id = new_id();
            p.name = format!("{} (copie)", p.name);
            self.selected_plan = Some(p.id.clone());
            self.plans.push(p);
        }
        if let Some(id) = to_delete {
            self.plans.retain(|p| p.id != id);
            if self.selected_plan.as_ref() == Some(&id) { self.selected_plan = self.plans.first().map(|p| p.id.clone()); }
        }
        if ui.button("Sauvegarder les plannings").clicked() {
            self.save_plans();
            self.status = "Plannings sauvegardés.".into();
        }
        if let Some(pid) = to_remap {
            self.save_plans();
            self.remap_schedules_to_slots(&pid);
        }
    }
}

impl PlanningApp {
    fn ui_planning(&mut self, ui: &mut egui::Ui) {
        // planning selector
        ui.horizontal(|ui| {
            ui.label("Planning:");
            let current_name = self.active_plan().map(|p| p.name.clone()).unwrap_or_else(|| "(aucun)".into());
            egui::ComboBox::from_id_salt("plan-select").selected_text(current_name).show_ui(ui, |ui| {
                for p in &self.plans {
                    if ui.selectable_label(self.selected_plan.as_ref()==Some(&p.id), &p.name).clicked() {
                        self.selected_plan = Some(p.id.clone());
                    }
                }
            });
            if ui.button("Nouveau planning").clicked() {
                let mut p = Planning::default();
                p.id = new_id();
                p.name = format!("Planning {}", self.plans.len()+1);
                p.start_date = plan::week_start_string();
                p.end_date = plan::week_end_string();
                self.selected_plan = Some(p.id.clone());
                self.plans.push(p);
                self.save_plans();
            }
            if ui.button("Sauvegarder").clicked() { self.save_plans(); self.save_data(); self.status = "Sauvegardé.".into(); }
        });

        let Some(plan_id) = self.selected_plan.clone() else {
            ui.label("Aucun planning. Créez-en un dans l'onglet Plannings.");
            return;
        };
        // copy needed plan data
        let (plan_start, plan_end, plan_slots, plan_name) = {
            let p = self.plans.iter().find(|p| p.id == plan_id).unwrap();
            (p.start_date.clone(), p.end_date.clone(), p.slots.clone(), p.name.clone())
        };

        ui.horizontal(|ui| {
            ui.label(format!("Période: {} -> {}", plan_start, plan_end));
            ui.label(format!(" ({} créneaux)", plan_slots.len()));
        });
        ui.separator();

        // Split: backlog left, calendar right
        let total = ui.available_width();
        let left_w = (total * 0.28).clamp(220.0, 420.0);
        let right_w = (total - left_w - 8.0).max(300.0);

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(left_w, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.group(|ui| {
                    ui.heading("Backlog");
                    ui.horizontal(|ui| {
                        let resp = ui.add(egui::TextEdit::singleline(&mut self.new_task_name).hint_text("Nouvelle tâche...").desired_width(left_w - 80.0));
                        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.button("Ajouter").clicked() || enter { self.add_task_quick(); }
                        if enter { resp.request_focus(); }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Recherche");
                        ui.add(egui::TextEdit::singleline(&mut self.task_search).desired_width(left_w - 100.0));
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.filter_unplanned, "Non planifiées seulement");
                        ui.label("Tri:");
                        egui::ComboBox::from_id_salt("task-sort-backlog").selected_text(match self.task_sort.as_str() { "project" => "Projet", "tag" => "Tag", _ => "Alphabétique" }).show_ui(ui, |ui| {
                            if ui.selectable_label(self.task_sort=="alpha", "Alphabétique").clicked() { self.task_sort = "alpha".into(); }
                            if ui.selectable_label(self.task_sort=="project", "Projet").clicked() { self.task_sort = "project".into(); }
                            if ui.selectable_label(self.task_sort=="tag", "Tag").clicked() { self.task_sort = "tag".into(); }
                        });
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("backlog-scroll").max_height(ui.available_height()-20.0).show(ui, |ui| {
                        let plan_task_ids = self.plans.iter().find(|p| p.id == plan_id).map(|p| p.task_ids.clone()).unwrap_or_default();
                        let mut tasks: Vec<Task> = self.data.active_tasks().cloned().filter(|t| plan_task_ids.iter().any(|id| id == &t.id)).collect();
                        // filters
                        let q = self.task_search.to_lowercase();
                        if !q.is_empty() { tasks.retain(|t| t.name.to_lowercase().contains(&q) || t.remark.to_lowercase().contains(&q)); }
                        if self.filter_status == "open" { tasks.retain(|t| !t.is_finished); }
                        if self.filter_status == "done" { tasks.retain(|t| t.is_finished); }
                        if self.filter_unplanned {
                            tasks.retain(|t| !self.data.active_schedules().any(|s| s.task_id == t.id));
                        }
                        self.sort_tasks(&mut tasks);
                        for t in tasks {
                            let (pr,pg,pb) = model::priority_color_rgb(t.priority);
                            let pcolor = egui::Color32::from_rgb(pr,pg,pb);
                            let bg = self.project_color(&t.project_id).map(|c| egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 40)).unwrap_or(egui::Color32::TRANSPARENT);
                            let label = format!("{}{}", if t.is_finished {"✓ "} else {""}, t.name);
                            let resp = egui::Frame::new().fill(bg).corner_radius(3.0).inner_margin(egui::Margin::symmetric(4,2)).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if t.priority > 0 {
                                        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                        ui.painter().rect_filled(rect, 2.0, pcolor);
                                    }
                                    ui.add(egui::Label::new(label).sense(egui::Sense::click_and_drag()))
                                }).inner
                            }).inner;
                            if resp.drag_started() {
                                self.drag_task = Some(t.id.clone());
                            }
                            if resp.clicked() {
                                self.selected_task = Some(t.id.clone());
                                self.page = Page::Tasks;
                            }
                            let proj = self.project_label(&t.project_id);
                            let c = self.project_color(&t.project_id).unwrap_or(egui::Color32::from_gray(160));
                            ui.colored_label(c, egui::RichText::new(proj).small());
                            ui.add_space(2.0);
                        }
                    });
                });
            });

            ui.allocate_ui_with_layout(egui::vec2(right_w, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.group(|ui| {
                    ui.heading(format!("Calendrier — {}", plan_name));
                    if plan_slots.is_empty() {
                        ui.label("Aucune période configurée. Ajoutez des créneaux dans l'onglet Plannings.");
                        return;
                    }
                    let days = timeutil::days_in_range(&plan_start, &plan_end);
                    if days.is_empty() {
                        ui.label("Période invalide (dates YYYY-MM-DD).");
                        return;
                    }
                    // show drag hint
                    if let Some(dt) = &self.drag_task {
                        ui.colored_label(egui::Color32::from_rgb(200,120,0), format!("Déplacement: {} (déposez sur une case)", self.task_label(dt)));
                        if ui.small_button("Annuler déplacement").clicked() { self.drag_task = None; }
                    }

                    let visible_cols = (days.len() as f32).min(5.0).max(1.0);
                    let col_w = ((right_w - 150.0) / visible_cols).clamp(110.0, 220.0);
                    let out = egui::ScrollArea::both().id_salt("calendar-scroll").horizontal_scroll_offset(self.cal_scroll_x).show(ui, |ui| {
                        let mut drop_target: Option<(String, String, String)> = None; // (date, slot_start, slot_end)
                        let mut remove_schedule: Option<String> = None;

                        egui::Grid::new("calendar-grid").striped(false).min_col_width(col_w).max_col_width(col_w).show(ui, |ui| {
                            ui.scope(|ui| {
                                ui.set_min_width(130.0);
                                ui.strong("Période / Jour");
                            });
                            for d in &days {
                                ui.scope(|ui| {
                                    ui.set_min_width(col_w);
                                    ui.strong(timeutil::format_date_human(*d));
                                });
                            }
                            ui.end_row();

                            for slot in &plan_slots {
                                ui.scope(|ui| {
                                    ui.set_min_width(130.0);
                                    ui.set_min_height(72.0);
                                    ui.vertical(|ui| {
                                        ui.strong(&slot.name);
                                        ui.small(format!("{}–{}", slot.start, slot.end));
                                    });
                                });

                                for d in &days {
                                    let date_str = d.to_string();
                                    let (sh,sm) = plan::parse_hhmm(&slot.start).unwrap_or((0,0));
                                    let (eh,em) = plan::parse_hhmm(&slot.end).unwrap_or((23,59));
                                    let start_ms = timeutil::date_time_to_millis(*d, sh, sm).unwrap_or(0);
                                    let end_ms = timeutil::date_time_to_millis(*d, eh, em).unwrap_or(0);

                                    let frame = egui::Frame::new()
                                        .fill(egui::Color32::from_rgb(35,35,35))
                                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(80)))
                                        .inner_margin(4.0);
                                    frame.show(ui, |ui| {
                                        ui.set_min_width(col_w);
                                        ui.set_min_height(72.0);
                                        let mut items: Vec<(Schedule, Option<Task>)> = self.data.active_schedules()
                                            .filter(|s| s.start_date() < end_ms && s.end_date > start_ms)
                                            .map(|s| (s.clone(), self.data.task(&s.task_id).cloned()))
                                            .collect();
                                        items.sort_by_key(|(s,_)| s.start_date());

                                        let mut cell_resp = None;
                                        if items.is_empty() {
                                            let r = ui.add(egui::Label::new(egui::RichText::new("+ déposer").small().color(egui::Color32::from_gray(90))).sense(egui::Sense::click()));
                                            cell_resp = Some(r);
                                        } else {
                                            for (sched, task_opt) in items {
                                                let name = task_opt.as_ref().map(|t| t.name.as_str()).unwrap_or("(tâche supprimée)");
                                                let name = {
                                                    let mut it = name.chars();
                                                    let t: String = it.by_ref().take(28).collect();
                                                    if it.next().is_some() { format!("{}…", t) } else { name.to_string() }
                                                };
                                                let prio = task_opt.as_ref().map(|t| t.priority).unwrap_or(0);
                                                let (pr,pg,pb) = model::priority_color_rgb(prio);
                                                let pcolor = egui::Color32::from_rgb(pr,pg,pb);
                                                let bg = task_opt.as_ref().and_then(|t| self.project_color(&t.project_id))
                                                    .map(|c| egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 45))
                                                    .unwrap_or(egui::Color32::TRANSPARENT);
                                                let r = egui::Frame::new().fill(bg).corner_radius(3.0).inner_margin(egui::Margin::symmetric(3,2)).show(ui, |ui| {
                                                    ui.set_max_width(col_w - 14.0);
                                                    ui.horizontal(|ui| {
                                                        if prio > 0 {
                                                            let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                                            ui.painter().rect_filled(rect, 2.0, pcolor);
                                                        }
                                                        ui.add(egui::Label::new(name).truncate().sense(egui::Sense::click_and_drag()))
                                                    }).inner
                                                }).inner;
                                                if r.clicked() { self.selected_task = Some(sched.task_id.clone()); self.page = Page::Tasks; }
                                                if r.drag_started() { self.drag_task = Some(sched.task_id.clone()); remove_schedule = Some(sched.id.clone()); }
                                                if r.secondary_clicked() { remove_schedule = Some(sched.id.clone()); }
                                            }
                                            let r = ui.add(egui::Label::new(egui::RichText::new(" ").small()).sense(egui::Sense::click()));
                                            cell_resp = Some(r);
                                        }

                                        let hovered = ui.rect_contains_pointer(ui.max_rect());
                                        if hovered && self.drag_task.is_some() {
                                            ui.painter().rect_stroke(ui.max_rect(), 2.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(120,180,120)), egui::StrokeKind::Inside);
                                        }
                                        let released = ui.input(|i| i.pointer.any_released());
                                        if self.drag_task.is_some() && hovered && released {
                                            drop_target = Some((date_str.clone(), slot.start.clone(), slot.end.clone()));
                                        }
                                        if let Some(resp) = cell_resp {
                                            if self.drag_task.is_some() && resp.clicked() {
                                                drop_target = Some((date_str.clone(), slot.start.clone(), slot.end.clone()));
                                            }
                                        }
                                    });
                                }
                                ui.end_row();
                            }
                        });

                        if let Some(sid) = remove_schedule {
                            if let Some(s) = self.data.schedules.iter_mut().find(|s| s.id == sid) {
                                s.state = -1;
                            }
                            self.save_data();
                        }
                        if let Some((date_str, slot_start, slot_end)) = drop_target {
                            if let Some(task_id) = self.drag_task.clone() {
                                self.place_task_in_slot(&task_id, &date_str, &slot_start, &slot_end);
                                self.drag_task = None;
                                self.save_data();
                                self.status = "Tâche planifiée.".into();
                            }
                        }
                    });
                    self.cal_scroll_x = out.state.offset().x;
                    if ui.rect_contains_pointer(out.inner_rect) {
                        let dy = ui.input(|i| i.smooth_scroll_delta.y);
                        let dx = ui.input(|i| i.smooth_scroll_delta.x);
                        if dy.abs() > 0.0 && dx.abs() == 0.0 {
                            self.cal_scroll_x = (self.cal_scroll_x - dy * CALENDAR_SCROLL_SPEED).max(0.0);
                            ui.ctx().request_repaint();
                        }
                    }
                    ui.small("Astuce: glissez une tâche du backlog vers une case, ou cliquez une case pendant un déplacement. Clic droit sur un bloc = retirer.");
                });
            });
        });
    }

    fn add_task_quick(&mut self) {
        let name = self.new_task_name.trim().to_string();
        if name.is_empty() { return; }
        let mut t = Task::default();
        t.id = new_id();
        t.name = name;
        t.creation_date = timeutil::now_millis();
        t.order = self.data.tasks.iter().map(|x| x.order).min().unwrap_or(0) - 10000;
        t.pomodoro_interval = self.config.focus_seconds;
        let tid = t.id.clone();
        self.data.tasks.push(t);
        self.selected_task = Some(tid.clone());
        if let Some(plan) = self.active_plan_mut() {
            if !plan.task_ids.iter().any(|x| x == &tid) { plan.task_ids.push(tid); }
            self.save_plans();
        }
        self.new_task_name.clear();
        self.save_data();
    }

    fn remap_schedules_to_slots(&mut self, plan_id: &str) {
        let Some(plan) = self.plans.iter().find(|p| p.id == plan_id).cloned() else { return; };
        let days = timeutil::days_in_range(&plan.start_date, &plan.end_date);
        if plan.slots.is_empty() { return; }
        let mut changed = false;
        for d in &days {
            for sched in self.data.schedules.iter_mut().filter(|s| s.state == 0) {
                let sd = timeutil::millis_to_local_date(sched.start_date());
                if sd.as_ref() != Some(d) { continue; }
                let ss = sched.start_date();
                let se = sched.end_date;
                let mut best: Option<(i64, i64, i64)> = None; // (score, slot_start, slot_end)
                for slot in &plan.slots {
                    let (sh,sm) = plan::parse_hhmm(&slot.start).unwrap_or((0,0));
                    let (eh,em) = plan::parse_hhmm(&slot.end).unwrap_or((0,0));
                    let Some(slot_start) = timeutil::date_time_to_millis(*d, sh, sm) else { continue; };
                    let Some(slot_end) = timeutil::date_time_to_millis(*d, eh, em) else { continue; };
                    let overlap = (se.min(slot_end) - ss.max(slot_start)).max(0);
                    let dist = (ss - slot_start).abs();
                    let score = overlap * 10000 - dist;
                    if best.map(|b| score > b.0).unwrap_or(true) {
                        best = Some((score, slot_start, slot_end));
                    }
                }
                if let Some((_, slot_start, slot_end)) = best {
                    let new_interval = ((slot_end - slot_start) / 1000).max(60);
                    if sched.end_date != slot_end || sched.interval != new_interval {
                        sched.end_date = slot_end;
                        sched.interval = new_interval;
                        changed = true;
                    }
                }
            }
        }
        if changed { self.save_data(); self.status = "Blocs réalignés sur les créneaux.".into(); }
        else { self.status = "Aucun bloc à réaligner.".into(); }
    }

    fn place_task_in_slot(&mut self, task_id: &str, date_str: &str, slot_start: &str, slot_end: &str) {
        let Some(date) = timeutil::parse_date(date_str) else { self.status = "Date invalide".into(); return; };
        let (sh,sm) = plan::parse_hhmm(slot_start).unwrap_or((8,0));
        let (eh,em) = plan::parse_hhmm(slot_end).unwrap_or((10,0));
        let Some(start_ms) = timeutil::date_time_to_millis(date, sh, sm) else { return; };
        let Some(end_ms) = timeutil::date_time_to_millis(date, eh, em) else { return; };
        let interval = ((end_ms - start_ms) / 1000).max(60);
        let mut s = Schedule::default();
        s.id = new_id();
        s.creation_date = timeutil::now_millis();
        s.state = 0;
        s.task_id = task_id.to_string();
        s.project_id = self.data.task(task_id).map(|t| t.project_id.clone()).unwrap_or_default();
        s.end_date = end_ms;
        s.interval = interval;
        if let Some(task) = self.data.task_mut(task_id) {
            if task.deadline == 0 {
                task.deadline = timeutil::date_to_millis_end_of_day(date);
            }
        }
        self.data.schedules.push(s);
        if let Some(plan) = self.active_plan_mut() {
            if !plan.task_ids.iter().any(|x| x == task_id) { plan.task_ids.push(task_id.to_string()); }
            self.save_plans();
        }
    }
}

impl PlanningApp {
    fn ui_tasks(&mut self, ui: &mut egui::Ui) {
        ui.heading("Tâches");
        ui.horizontal(|ui| {
            let resp = ui.add(egui::TextEdit::singleline(&mut self.new_task_name).hint_text("Nouvelle tâche..."));
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Ajouter").clicked() || enter { self.add_task_quick(); }
            if enter { resp.request_focus(); }
            ui.separator();
            ui.label("Filtre:");
            ui.add(egui::TextEdit::singleline(&mut self.task_search).desired_width(120.0));
            egui::ComboBox::from_id_salt("filter-status").selected_text(match self.filter_status.as_str() {"open"=>"Ouvertes","done"=>"Terminées",_=>"Toutes"}).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.filter_status, "all".into(), "Toutes");
                ui.selectable_value(&mut self.filter_status, "open".into(), "Ouvertes");
                ui.selectable_value(&mut self.filter_status, "done".into(), "Terminées");
            });
            ui.separator();
            ui.label("Tri:");
            egui::ComboBox::from_id_salt("task-sort-tasks").selected_text(match self.task_sort.as_str() { "project" => "Projet", "tag" => "Tag", _ => "Alphabétique" }).show_ui(ui, |ui| {
                if ui.selectable_label(self.task_sort=="alpha", "Alphabétique").clicked() { self.task_sort = "alpha".into(); }
                if ui.selectable_label(self.task_sort=="project", "Projet").clicked() { self.task_sort = "project".into(); }
                if ui.selectable_label(self.task_sort=="tag", "Tag").clicked() { self.task_sort = "tag".into(); }
            });
        });
        ui.separator();

        let total = ui.available_width();
        let left_w = (total * 0.40).clamp(260.0, 520.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(left_w, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
                let plan_task_ids = self.active_plan().map(|p| p.task_ids.clone()).unwrap_or_default();
                let mut tasks: Vec<Task> = self.data.active_tasks().cloned().filter(|t| plan_task_ids.iter().any(|id| id == &t.id)).collect();
                let q = self.task_search.to_lowercase();
                if !q.is_empty() { tasks.retain(|t| t.name.to_lowercase().contains(&q) || t.remark.to_lowercase().contains(&q)); }
                if self.filter_status == "open" { tasks.retain(|t| !t.is_finished); }
                if self.filter_status == "done" { tasks.retain(|t| t.is_finished); }
                self.sort_tasks_done_last(&mut tasks);

                ui.horizontal(|ui| {
                    if ui.small_button("Tout sélectionner").clicked() {
                        for t in &tasks { self.selected_tasks.insert(t.id.clone()); }
                    }
                    if ui.small_button("Aucun").clicked() { self.selected_tasks.clear(); }
                    ui.label(format!("{} sélectionnée(s)", self.selected_tasks.len()));
                });
                ui.separator();

                egui::ScrollArea::vertical().id_salt("tasks-list").show(ui, |ui| {
                    let visible_ids: Vec<String> = tasks.iter().map(|t| t.id.clone()).collect();
                    for t in &tasks {
                        let selected = self.selected_task.as_ref() == Some(&t.id) || self.selected_tasks.contains(&t.id);
                        let (pr,pg,pb) = model::priority_color_rgb(t.priority);
                        let pcolor = egui::Color32::from_rgb(pr,pg,pb);
                        let bg = self.project_color(&t.project_id).map(|c| egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 35)).unwrap_or(egui::Color32::TRANSPARENT);
                        let label = format!("{}{}  [{}]", if t.is_finished {"✓ "} else {""}, t.name, self.project_label(&t.project_id));
                        let resp = egui::Frame::new().fill(bg).corner_radius(3.0).inner_margin(egui::Margin::symmetric(3,1)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if t.priority > 0 {
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                    ui.painter().rect_filled(rect, 2.0, pcolor);
                                }
                                ui.selectable_label(selected, label)
                            }).inner
                        }).inner;
                        if resp.clicked() {
                            let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                            let shift = ui.input(|i| i.modifiers.shift);
                            if shift {
                                if let Some(anchor) = &self.last_task_click.clone() {
                                    let a = visible_ids.iter().position(|x| x == anchor);
                                    let b = visible_ids.iter().position(|x| x == &t.id);
                                    if let (Some(a), Some(b)) = (a,b) {
                                        let (lo,hi) = if a <= b { (a,b) } else { (b,a) };
                                        for id in visible_ids[lo..=hi].iter() { self.selected_tasks.insert(id.clone()); }
                                    } else {
                                        self.selected_tasks.insert(t.id.clone());
                                    }
                                } else {
                                    self.selected_tasks.insert(t.id.clone());
                                    self.last_task_click = Some(t.id.clone());
                                }
                                self.selected_task = Some(t.id.clone());
                            } else if ctrl {
                                if self.selected_tasks.contains(&t.id) { self.selected_tasks.remove(&t.id); }
                                else { self.selected_tasks.insert(t.id.clone()); }
                                self.selected_task = Some(t.id.clone());
                                self.last_task_click = Some(t.id.clone());
                            } else {
                                self.selected_tasks.clear();
                                self.selected_tasks.insert(t.id.clone());
                                self.selected_task = Some(t.id.clone());
                                self.last_task_click = Some(t.id.clone());
                            }
                        }
                    }
                });
            });

            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2((total-left_w-20.0).max(200.0), ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt("task-editor").show(ui, |ui| {
                    if self.selected_tasks.len() > 1 {
                        self.ui_bulk_actions(ui);
                        ui.label("Sélection multiple : l’édition individuelle est masquée.");
                    } else {
                        self.ui_task_editor(ui);
                    }
                });
            });
        });
    }

    fn sort_tasks(&self, tasks: &mut Vec<Task>) {
        match self.task_sort.as_str() {
            "project" => tasks.sort_by(|a,b| {
                let pa = self.project_label(&a.project_id).to_lowercase();
                let pb = self.project_label(&b.project_id).to_lowercase();
                pa.cmp(&pb).then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }),
            "tag" => tasks.sort_by(|a,b| {
                let ta = a.tag_ids().iter().filter_map(|id| self.data.project(id)).map(|p| p.name.to_lowercase()).next().unwrap_or_else(|| "zzzz".into());
                let tb = b.tag_ids().iter().filter_map(|id| self.data.project(id)).map(|p| p.name.to_lowercase()).next().unwrap_or_else(|| "zzzz".into());
                ta.cmp(&tb).then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }),
            _ => tasks.sort_by(|a,b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        }
    }

    fn sort_tasks_done_last(&self, tasks: &mut Vec<Task>) {
        match self.task_sort.as_str() {
            "project" => tasks.sort_by(|a,b| {
                a.is_finished.cmp(&b.is_finished).then({
                    let pa = self.project_label(&a.project_id).to_lowercase();
                    let pb = self.project_label(&b.project_id).to_lowercase();
                    pa.cmp(&pb).then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                })
            }),
            "tag" => tasks.sort_by(|a,b| {
                a.is_finished.cmp(&b.is_finished).then({
                    let ta = a.tag_ids().iter().filter_map(|id| self.data.project(id)).map(|p| p.name.to_lowercase()).next().unwrap_or_else(|| "zzzz".into());
                    let tb = b.tag_ids().iter().filter_map(|id| self.data.project(id)).map(|p| p.name.to_lowercase()).next().unwrap_or_else(|| "zzzz".into());
                    ta.cmp(&tb).then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                })
            }),
            _ => tasks.sort_by(|a,b| a.is_finished.cmp(&b.is_finished).then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))),
        }
    }

    fn ui_bulk_actions(&mut self, ui: &mut egui::Ui) {
        let count = self.selected_tasks.len();
        if count <= 1 { return; }
        ui.heading(format!("Actions groupées ({} tâches)", count));
        let ids: Vec<String> = self.selected_tasks.iter().cloned().collect();

        let mut projects: Vec<(String,String)> = vec![(INBOX_ID.to_string(), "Inbox".to_string())];
        let mut real_projects: Vec<(String,String)> = self.data.active_projects().map(|p| (p.id.clone(), p.name.clone())).collect();
        real_projects.sort_by(|a,b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        projects.extend(real_projects);
        let mut tags: Vec<(String,String)> = self.data.active_tags().map(|p| (p.id.clone(), p.name.clone())).collect();
        tags.sort_by(|a,b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));

        ui.horizontal(|ui| {
            ui.label("Projet:");
            let cur = projects.iter().find(|(id,_)| id == &self.bulk_project).map(|(_,n)| n.clone()).unwrap_or_else(|| "Choisir...".into());
            egui::ComboBox::from_id_salt("bulk-project").selected_text(cur).show_ui(ui, |ui| {
                for (id,name) in &projects {
                    if ui.selectable_label(&self.bulk_project == id, name).clicked() { self.bulk_project = id.clone(); }
                }
            });
            if ui.button("Appliquer projet").clicked() && !self.bulk_project.is_empty() {
                for id in &ids { if let Some(t) = self.data.task_mut(id) { t.project_id = self.bulk_project.clone(); } }
                self.save_data();
                self.status = format!("Projet appliqué à {} tâche(s).", ids.len());
            }
        });

        ui.horizontal(|ui| {
            ui.label("Tag:");
            let cur = tags.iter().find(|(id,_)| id == &self.bulk_tag).map(|(_,n)| n.clone()).unwrap_or_else(|| "Choisir...".into());
            egui::ComboBox::from_id_salt("bulk-tag").selected_text(cur).show_ui(ui, |ui| {
                for (id,name) in &tags {
                    if ui.selectable_label(&self.bulk_tag == id, name).clicked() { self.bulk_tag = id.clone(); }
                }
            });
            if ui.button("Ajouter tag").clicked() && !self.bulk_tag.is_empty() {
                let tag = self.bulk_tag.clone();
                for id in &ids { if let Some(t) = self.data.task_mut(id) { if !t.has_tag(&tag) { t.toggle_tag(&tag); } } }
                self.save_data();
                self.status = format!("Tag ajouté à {} tâche(s).", ids.len());
            }
            if ui.button("Retirer tag").clicked() && !self.bulk_tag.is_empty() {
                let tag = self.bulk_tag.clone();
                for id in &ids { if let Some(t) = self.data.task_mut(id) { if t.has_tag(&tag) { t.toggle_tag(&tag); } } }
                self.save_data();
                self.status = format!("Tag retiré de {} tâche(s).", ids.len());
            }
        });

        ui.horizontal(|ui| {
            ui.label("Priorité:");
            egui::ComboBox::from_id_salt("bulk-priority").selected_text(model::priority_label(self.bulk_priority)).show_ui(ui, |ui| {
                for p in 0..=3 { if ui.selectable_label(self.bulk_priority==p, model::priority_label(p)).clicked() { self.bulk_priority = p; } }
            });
            if ui.button("Appliquer priorité").clicked() {
                let p = self.bulk_priority;
                for id in &ids { if let Some(t) = self.data.task_mut(id) { t.priority = p; } }
                self.save_data();
                self.status = format!("Priorité appliquée à {} tâche(s).", ids.len());
            }
        });

        ui.horizontal(|ui| {
            if ui.button("Marquer terminées").clicked() {
                for id in &ids { if let Some(t) = self.data.task_mut(id) { t.is_finished = true; t.finished_date = timeutil::now_millis(); t.state = 0; } }
                self.save_data();
                self.status = format!("{} tâche(s) terminées.", ids.len());
            }
            if ui.button("Marquer ouvertes").clicked() {
                for id in &ids { if let Some(t) = self.data.task_mut(id) { t.is_finished = false; t.finished_date = 0; t.state = 0; } }
                self.save_data();
                self.status = format!("{} tâche(s) réouvertes.", ids.len());
            }
            if ui.button("Supprimer la sélection").clicked() {
                for id in &ids {
                    if let Some(t) = self.data.task_mut(id) { t.state = -1; }
                    for s in self.data.schedules.iter_mut().filter(|s| &s.task_id == id) { s.state = -1; }
                    for s in self.data.subtasks.iter_mut().filter(|s| &s.task_id == id) { s.state = -1; }
                }
                self.selected_tasks.clear();
                self.selected_task = None;
                self.save_data();
                self.status = "Tâches supprimées.".into();
            }
        });
    }

    fn ui_task_editor(&mut self, ui: &mut egui::Ui) {
        let Some(task_id) = self.selected_task.clone() else {
            ui.label("Sélectionnez une tâche pour l'éditer.");
            return;
        };
        let Some(task_idx) = self.data.tasks.iter().position(|t| t.id == task_id) else {
            ui.label("Tâche introuvable.");
            return;
        };

        // gather project/tag options
        let mut projects: Vec<(String,String)> = vec![(INBOX_ID.to_string(), "Inbox".to_string())];
        let mut real_projects: Vec<(String,String)> = self.data.active_projects().map(|p| (p.id.clone(), p.name.clone())).collect();
        real_projects.sort_by(|a,b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        projects.extend(real_projects);
        let mut tags: Vec<(String,String)> = self.data.active_tags().map(|p| (p.id.clone(), p.name.clone())).collect();
        tags.sort_by(|a,b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));

        let mut changed = false;
        let mut delete_task = false;
        let mut add_subtask = false;

        {
            let task = &mut self.data.tasks[task_idx];
            ui.heading("Édition tâche");
            ui.horizontal(|ui| { ui.label("Titre"); changed |= ui.text_edit_singleline(&mut task.name).changed(); });
            ui.horizontal(|ui| { ui.label("Notes"); changed |= ui.text_edit_multiline(&mut task.remark).changed(); });

            ui.horizontal(|ui| {
                ui.label("Projet");
                let current = projects.iter().find(|(id,_)| id == &task.project_id).map(|(_,n)| n.clone()).unwrap_or_else(|| "Inbox".into());
                egui::ComboBox::from_id_salt("task-project").selected_text(current).show_ui(ui, |ui| {
                    for (id, name) in &projects {
                        if ui.selectable_label(&task.project_id == id, name).clicked() { task.project_id = id.clone(); changed = true; }
                    }
                });
            });

            ui.horizontal(|ui| {
                ui.label("Priorité");
                egui::ComboBox::from_id_salt("task-priority").selected_text(model::priority_label(task.priority)).show_ui(ui, |ui| {
                    for p in 0..=3 {
                        if ui.selectable_label(task.priority==p, model::priority_label(p)).clicked() { task.priority = p; changed = true; }
                    }
                });
            });

            ui.horizontal(|ui| {
                ui.label("Échéance (YYYY-MM-DD, vide=aucune)");
                let mut d = if task.deadline > 0 { timeutil::millis_to_local_date_string(task.deadline) } else { String::new() };
                if ui.text_edit_singleline(&mut d).changed() {
                    let dtrim = d.trim();
                    if dtrim.is_empty() { task.deadline = 0; changed = true; }
                    else if let Some(date) = timeutil::parse_date(dtrim) { task.deadline = timeutil::date_to_millis_end_of_day(date); changed = true; }
                }
            });

            ui.horizontal(|ui| {
                ui.label("Estimation (pomodoros)");
                let mut est = task.estimate_pomo_num;
                if ui.add(egui::DragValue::new(&mut est).range(0..=100)).changed() { task.estimate_pomo_num = est; changed = true; }
                ui.label("Durée pomodoro (s)");
                let mut dur = if task.pomodoro_interval > 0 { task.pomodoro_interval } else { self.config.focus_seconds };
                if ui.add(egui::DragValue::new(&mut dur).range(60..=14400)).changed() { task.pomodoro_interval = dur; changed = true; }
            });

            ui.horizontal(|ui| {
                let mut done = task.is_finished;
                if ui.checkbox(&mut done, "Terminée").changed() {
                    task.is_finished = done;
                    task.state = 0;
                    if done { task.finished_date = timeutil::now_millis(); task.r_cycle = 0; task.r_first_deadline=0; task.r_unit.clear(); task.r_value.clear(); }
                    else { task.finished_date = 0; }
                    changed = true;
                }
            });

            ui.separator();
            ui.label("Tags:");
            for (tid, tname) in &tags {
                let mut has = task.has_tag(tid);
                if ui.checkbox(&mut has, tname).changed() {
                    task.toggle_tag(tid);
                    changed = true;
                }
            }
            if tags.is_empty() { ui.small("Aucun tag (synchronisez ou créez-en)."); }

            ui.separator();
            ui.label("Sous-tâches:");
        }

        // subtasks
        let mut sub_changed = false;
        let mut remove_sub: Option<String> = None;
        let mut subs = self.data.active_subtasks_of(&task_id).into_iter().cloned().collect::<Vec<_>>();
        for s in &mut subs {
            ui.horizontal(|ui| {
                let mut done = s.is_finished;
                if ui.checkbox(&mut done, "").changed() {
                    if let Some(real) = self.data.subtasks.iter_mut().find(|x| x.id == s.id) {
                        real.is_finished = done; if done { real.finished_date = timeutil::now_millis(); } else { real.finished_date = 0; }
                        sub_changed = true;
                    }
                }
                let mut name = s.name.clone();
                if ui.text_edit_singleline(&mut name).changed() {
                    if let Some(real) = self.data.subtasks.iter_mut().find(|x| x.id == s.id) { real.name = name; sub_changed = true; }
                }
                if ui.button("Supprimer").clicked() { remove_sub = Some(s.id.clone()); }
            });
        }
        if let Some(sid) = remove_sub {
            if let Some(real) = self.data.subtasks.iter_mut().find(|x| x.id == sid) { real.state = -1; sub_changed = true; }
        }
        ui.horizontal(|ui| {
            let resp = ui.add(egui::TextEdit::singleline(&mut self.new_subtask_name).hint_text("Nouvelle sous-tâche"));
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Ajouter sous-tâche").clicked() || enter { add_subtask = true; }
            if enter { resp.request_focus(); }
        });

        if add_subtask {
            let name = self.new_subtask_name.trim().to_string();
            if !name.is_empty() {
                let mut s = Subtask::default();
                s.id = new_id();
                s.task_id = task_id.clone();
                s.name = name;
                s.creation_date = timeutil::now_millis();
                s.order = self.data.subtasks.iter().filter(|x| x.task_id==task_id).map(|x| x.order).max().unwrap_or(0) + 1000;
                self.data.subtasks.push(s);
                if let Some(task) = self.data.task_mut(&task_id) { task.has_subtask = true; }
                self.new_subtask_name.clear();
                sub_changed = true;
            }
        }

        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Sauvegarder").clicked() { self.save_data(); self.status = "Tâche sauvegardée.".into(); }
            if ui.button("Supprimer la tâche").clicked() { delete_task = true; }
        });

        if delete_task {
            if let Some(task) = self.data.task_mut(&task_id) {
                task.state = -1;
            }
            // also delete schedules/subtasks? keep simple: mark schedules -1
            for s in self.data.schedules.iter_mut().filter(|s| s.task_id == task_id) { s.state = -1; }
            for s in self.data.subtasks.iter_mut().filter(|s| s.task_id == task_id) { s.state = -1; }
            self.selected_task = None;
            self.save_data();
            self.status = "Tâche supprimée (state=-1, sera synchronisée).".into();
        } else if changed || sub_changed {
            // auto-save on edit
            self.save_data();
        }
    }
}

impl PlanningApp {
    fn ui_sync(&mut self, ui: &mut egui::Ui) {
        ui.heading("Synchronisation (Focus To-Do)");
        ui.label("Mode manuel: rien n'est envoyé automatiquement. Préparez localement, puis synchronisez quand vous êtes prêt.");
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Serveur:");
            ui.text_edit_singleline(&mut self.config.sync_server);
        });
        ui.horizontal(|ui| {
            ui.label("Compte (email):");
            ui.text_edit_singleline(&mut self.config.account);
        });
        ui.horizontal(|ui| {
            ui.label("Mot de passe:");
            ui.add(egui::TextEdit::singleline(&mut self.login_password).password(true));
        });
        ui.horizontal(|ui| {
            if ui.button("Se connecter / Mettre à jour session").clicked() {
                let server = self.config.sync_server.clone();
                let account = self.config.account.clone();
                let pass = self.login_password.clone();
                match sync::login(&self.paths, &server, &account, &pass) {
                    Ok(id) => {
                        self.login_password.clear();
                        self.sync_message = format!("Connecté (uid={}).", id.uid);
                        self.status = "Connexion OK.".into();
                        let _ = self.config.save(&self.paths.config_file);
                    }
                    Err(e) => { self.sync_message = format!("Erreur login: {e}"); self.status = "Erreur login.".into(); }
                }
            }
            if ui.button("Déconnexion (session locale)").clicked() {
                let _ = sync::clear_identity(&self.paths, &self.config.sync_server);
                self.sync_message = "Session locale supprimée.".into();
            }
        });

        ui.separator();
        let pending = self.pending_count();
        let meta = sync::load_meta(&self.paths);
        ui.label(format!("Changements locaux en attente de sync: {}", pending));
        ui.label(format!("Dernier timestamp serveur: {}", meta.timestamp));
        ui.label(format!("Dernière sync: {}", if meta.last_sync > 0 { timeutil::millis_to_local_date_string(meta.last_sync) } else { "jamais".into() }));
        let conflicts = sync::load_conflicts(&self.paths);
        ui.label(format!("Conflits non résolus: {}", conflicts.len()));

        if ui.button("Synchroniser maintenant (pull + push manuel)").clicked() {
            let server = self.config.sync_server.clone();
            match sync::sync_now(&self.paths, &server) {
                Ok(report) => {
                    // reload data/base after sync
                    let (data, warns) = store::load_dataset(&self.paths.tasks_file);
                    self.data = data;
                    self.base = store::load_base(&self.paths.sync_base_file);
                    let mut msg = report.message;
                    if !report.warnings.is_empty() { msg.push_str(" | Warnings: "); msg.push_str(&report.warnings.join(" ; ")); }
                    if !warns.is_empty() { msg.push_str(" | Load: "); msg.push_str(&warns.join(" ; ")); }
                    self.sync_message = msg;
                    self.status = "Sync terminée.".into();
                }
                Err(e) => {
                    self.sync_message = format!("Erreur sync: {e}");
                    self.status = "Erreur sync.".into();
                }
            }
        }

        if !self.sync_message.is_empty() {
            ui.separator();
            ui.label(&self.sync_message);
        }

        ui.separator();
        ui.collapsing("Conflits", |ui| {
            if conflicts.is_empty() { ui.label("Aucun conflit."); }
            for c in &conflicts {
                ui.group(|ui| {
                    ui.label(format!("{} {} champ={}", c.kind, c.id, c.field));
                    ui.small(format!("Local: {}", c.local));
                    ui.small(format!("Distant: {}", c.remote));
                    ui.small("Résolution MVP: modifiez la tâche localement puis resynchronisez, ou supprimez le conflit.");
                });
            }
            if !conflicts.is_empty() {
                if ui.button("Effacer les conflits (garder les valeurs locales)").clicked() {
                    let _ = sync::save_conflicts(&self.paths, &[]);
                    self.sync_message = "Conflits effacés localement.".into();
                }
            }
        });

        ui.separator();
        ui.collapsing("Créer projet/tag local (sera synchronisé)", |ui| {
            ui.horizontal(|ui| {
                ui.label("Nouveau projet:");
                ui.text_edit_singleline(&mut self.new_project_name);
                if ui.button("Créer projet").clicked() {
                    let name = self.new_project_name.trim().to_string();
                    if !name.is_empty() {
                        let mut p = Project::default();
                        p.id = new_id();
                        p.name = name;
                        p.creation_date = timeutil::now_millis();
                        p.project_type = model::PROJECT_TYPE_PROJECT;
                        p.order = self.data.projects.iter().map(|x| x.order).min().unwrap_or(0) - 10000;
                        self.data.projects.push(p);
                        self.new_project_name.clear();
                        self.save_data();
                        self.status = "Projet créé localement.".into();
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Nouveau tag:");
                ui.text_edit_singleline(&mut self.new_tag_name);
                if ui.button("Créer tag").clicked() {
                    let name = self.new_tag_name.trim().to_string();
                    if !name.is_empty() {
                        let mut p = Project::default();
                        p.id = new_id();
                        p.name = name;
                        p.creation_date = timeutil::now_millis();
                        p.project_type = model::PROJECT_TYPE_TAG;
                        p.order = self.data.projects.iter().map(|x| x.order).min().unwrap_or(0) - 10000;
                        self.data.projects.push(p);
                        self.new_tag_name.clear();
                        self.save_data();
                        self.status = "Tag créé localement.".into();
                    }
                }
            });
            ui.small("Les projets/tags créés localement seront poussés au serveur lors de la prochaine synchronisation manuelle.");
        });
    }
}

impl PlanningApp {
    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Paramètres & Export");
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Durée focus par défaut (secondes):");
            let mut v = self.config.focus_seconds;
            if ui.add(egui::DragValue::new(&mut v).range(60..=14400)).changed() { self.config.focus_seconds = v; self.save_config(); }
        });
        ui.horizontal(|ui| {
            ui.label("Format 24h:");
            let mut h = self.config.hour_24;
            if ui.checkbox(&mut h, "24h").changed() { self.config.hour_24 = h; self.save_config(); }
        });
        ui.horizontal(|ui| {
            ui.label("Thème:");
            egui::ComboBox::from_id_salt("theme-mode").selected_text(&self.config.theme_mode).show_ui(ui, |ui| {
                for m in ["auto","light","dark"] { if ui.selectable_value(&mut self.config.theme_mode, m.to_string(), m).clicked() { self.save_config(); } }
            });
        });
        ui.horizontal(|ui| {
            ui.label("Dossier export (vide = ~/Documents):");
            ui.text_edit_singleline(&mut self.config.export_dir);
            if ui.button("Sauvegarder config").clicked() { self.save_config(); self.status = "Config sauvegardée.".into(); }
        });

        ui.separator();
        ui.heading("Export du planning actif");
        let Some(plan) = self.active_plan().cloned() else { ui.label("Aucun planning sélectionné."); return; };
        ui.label(format!("Planning: {} ({} -> {})", plan.name, plan.start_date, plan.end_date));
        let default_dir = if self.config.export_dir.trim().is_empty() {
            std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(".")).join("Documents")
        } else { std::path::PathBuf::from(self.config.export_dir.trim()) };
        let base_name = format!("planning-{}-{}", sanitize_filename(&plan.name), plan.start_date);

        ui.horizontal(|ui| {
            if ui.button("Exporter PDF (imprimable)").clicked() {
                let _ = std::fs::create_dir_all(&default_dir);
                let path = default_dir.join(format!("{}.pdf", base_name));
                let ctx = ExportContext { planning: &plan, data: &self.data };
                match export::export_pdf(&ctx, &path) {
                    Ok(()) => { self.status = format!("PDF exporté: {}", path.display()); }
                    Err(e) => { self.status = format!("Export PDF: {e}"); }
                }
            }
            if ui.button("Exporter HTML (impression)").clicked() {
                let _ = std::fs::create_dir_all(&default_dir);
                let path = default_dir.join(format!("{}.html", base_name));
                let ctx = ExportContext { planning: &plan, data: &self.data };
                match export::export_html(&ctx, &path) {
                    Ok(()) => { self.status = format!("HTML exporté: {}", path.display()); }
                    Err(e) => { self.status = format!("Erreur export HTML: {e}"); }
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Exporter ICS").clicked() {
                let _ = std::fs::create_dir_all(&default_dir);
                let path = default_dir.join(format!("{}.ics", base_name));
                let ctx = ExportContext { planning: &plan, data: &self.data };
                match export::export_ics(&ctx, &path) { Ok(()) => self.status = format!("ICS exporté: {}", path.display()), Err(e) => self.status = format!("Erreur ICS: {e}") }
            }
            if ui.button("Exporter JSON").clicked() {
                let _ = std::fs::create_dir_all(&default_dir);
                let path = default_dir.join(format!("{}.json", base_name));
                let ctx = ExportContext { planning: &plan, data: &self.data };
                match export::export_json(&ctx, &path) { Ok(()) => self.status = format!("JSON exporté: {}", path.display()), Err(e) => self.status = format!("Erreur JSON: {e}") }
            }
            if ui.button("Exporter CSV").clicked() {
                let _ = std::fs::create_dir_all(&default_dir);
                let path = default_dir.join(format!("{}.csv", base_name));
                let ctx = ExportContext { planning: &plan, data: &self.data };
                match export::export_csv(&ctx, &path) { Ok(()) => self.status = format!("CSV exporté: {}", path.display()), Err(e) => self.status = format!("Erreur CSV: {e}") }
            }
        });
        ui.small("Le PDF utilise chromium/wkhtmltopdf si disponible; sinon un HTML imprimable est généré.");
    }
}

fn new_id() -> String {
    // UUID v4-like random from /dev/urandom, format standard
    let mut b = [0u8; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut b);
    } else {
        let n = timeutil::now_millis() as u128;
        b[..16].copy_from_slice(&n.to_le_bytes());
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!("{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0],b[1],b[2],b[3],b[4],b[5],b[6],b[7],b[8],b[9],b[10],b[11],b[12],b[13],b[14],b[15])
}

fn sanitize_filename(s: &str) -> String {
    let mut out: String = s.chars().map(|c| if c.is_alphanumeric() || c=='-' || c=='_' { c } else { '-' }).collect();
    if out.is_empty() { out = "planning".into(); }
    out
}
