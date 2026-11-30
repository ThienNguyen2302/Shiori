use std::path::PathBuf;

pub enum StartupState {
    Ready(PathBuf),
    Failed(String),
}

pub struct App {
    startup: StartupState,
}

impl App {
    pub fn new(startup: StartupState) -> Self {
        Self { startup }
    }
}

impl eframe::App for App {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(context, |ui| {
            ui.heading("Shiori");
            match &self.startup {
                StartupState::Ready(path) => {
                    ui.label("The application is ready.");
                    ui.label(format!("Data directory: {}", path.display()));
                }
                StartupState::Failed(message) => {
                    ui.heading("Initialization failed");
                    ui.label(message);
                }
            }
        });
    }
}
