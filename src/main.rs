mod app;
mod config;
mod export;
mod model;
mod paths;
mod plan;
mod store;
mod sync;
mod timeutil;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("Planning"),
        ..Default::default()
    };
    eframe::run_native(
        "Planning",
        options,
        Box::new(|cc| Ok(Box::new(app::PlanningApp::new(cc)))),
    )
}
