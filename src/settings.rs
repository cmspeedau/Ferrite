//! Settings panel: a compositor-rendered window for Ferrite and system settings.
//!
//! Opened with the `Settings` action (Super+S by default). Panels launch the relevant
//! system tools for things that belong to the OS (network, sound, ...) instead of
//! reimplementing them inside the compositor.

use egui::{vec2, CentralPanel, Color32, Context, RichText, ScrollArea, SidePanel, Ui, Window};
use smithay::{
    backend::renderer::{
        element::texture::TextureRenderElement,
        gles::{GlesError, GlesTexture},
        glow::GlowRenderer,
    },
    utils::{Logical, Rectangle},
};
use smithay_egui::EguiState;

use crate::{apps::AppEntry, state::CONFIG, utils::process};

const SURFACE: Color32 = Color32::from_rgb(0x17, 0x18, 0x1d);
const TEXT: Color32 = Color32::from_rgb(0xec, 0xef, 0xf3);
const TEXT_DIM: Color32 = Color32::from_rgb(0x9a, 0xa1, 0xad);

pub struct SettingsPanelUi {
    egui: EguiState,
    pub open: bool,
    tab: usize,
    /// App images from the user folder, shown in the App Images tab.
    app_images: Vec<AppEntry>,
}

impl Default for SettingsPanelUi {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsPanelUi {
    pub fn new() -> Self {
        let egui = EguiState::new(Rectangle::from_loc_and_size((0, 0), (1, 1)));
        egui.context().set_visuals(visuals());
        Self {
            egui,
            open: false,
            tab: 0,
            app_images: Vec::new(),
        }
    }

    pub fn render(
        &mut self,
        renderer: &mut GlowRenderer,
        area: Rectangle<i32, Logical>,
        dock: &mut crate::dock::DockUi,
    ) -> Result<TextureRenderElement<GlesTexture>, GlesError> {
        let egui = self.egui.clone();
        let open = self.open;
        egui.render(
            |ctx| self.draw_frame(ctx, open, dock),
            renderer,
            area,
            1.0,
            1.0,
        )
    }

    pub fn draw_frame(&mut self, ctx: &Context, _open: bool, dock: &mut crate::dock::DockUi) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        Window::new("Ficsit Settings")
            .open(&mut open)
            .default_size(vec2(640.0, 460.0))
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    SidePanel::left("settings_sidebar")
                        .exact_width(150.0)
                        .show_inside(ui, |ui| {
                            let tabs = [
                                "General",
                                "Display",
                                "Dock",
                                "Top Bar",
                                "Appearance",
                                "Workspaces",
                                "Network",
                                "Sound",
                                "Power",
                                "App Images",
                            ];
                            for (i, name) in tabs.iter().enumerate() {
                                if ui.selectable_label(self.tab == i, *name).clicked() {
                                    self.tab = i;
                                }
                            }
                        });
                    CentralPanel::default().show_inside(ui, |ui| {
                        ScrollArea::vertical().show(ui, |ui| {
                            let tab = self.tab;
                            match tab {
                                0 => self.general_tab(ui),
                                1 => self.display_tab(ui),
                                2 => self.dock_tab(ui),
                                3 => self.top_bar_tab(ui),
                                4 => self.appearance_tab(ui),
                                5 => self.workspaces_tab(ui),
                                6 => self.network_tab(ui),
                                7 => self.sound_tab(ui),
                                8 => self.power_tab(ui),
                                9 => self.app_images_tab(ui, dock),
                                _ => {}
                            }
                        });
                    });
                });
            });
        self.open = open;
    }

    fn general_tab(&self, ui: &mut Ui) {
        ui.heading("General");
        ui.label(RichText::new("Ferrite compositor settings").color(TEXT_DIM));
        ui.separator();
        row_toggle(ui, "Blur effects", CONFIG.blur);
        row_toggle(ui, "Animations", CONFIG.animations);
        row_value(ui, "Gaps", &format!("{:?}", CONFIG.gaps));
        row_value(ui, "Workspaces", &CONFIG.workspaces.to_string());
    }

    fn display_tab(&self, ui: &mut Ui) {
        ui.heading("Display");
        ui.label(RichText::new("Managed by the compositor output configuration").color(TEXT_DIM));
    }

    fn dock_tab(&self, ui: &mut Ui) {
        ui.heading("Dock");
        row_toggle(ui, "Enable dock", CONFIG.dock);
        row_value(ui, "Dock height", &CONFIG.dock_height.to_string());
        ui.label(RichText::new("Pinned apps are stored in ferrite/dock.ron").color(TEXT_DIM));
    }

    fn top_bar_tab(&self, ui: &mut Ui) {
        ui.heading("Top Bar");
        row_toggle(ui, "Enable top bar", CONFIG.top_bar);
        row_value(ui, "Top bar height", &CONFIG.top_bar_height.to_string());
    }

    fn appearance_tab(&self, ui: &mut Ui) {
        ui.heading("Appearance");
        ui.label(RichText::new("Theme").color(TEXT_DIM));
        ui.horizontal(|ui| {
            ui.selectable_label(true, "Satisfactory").clicked();
            ui.selectable_label(false, "Cyberpunk").clicked();
        });
        row_value(ui, "Blur radius", &format!("{}", CONFIG.blur_radius));
        row_value(
            ui,
            "Animation duration",
            &format!("{} ms", CONFIG.animation_duration_ms),
        );
        row_value(
            ui,
            "Border thickness",
            &CONFIG.borders.thickness.to_string(),
        );
        ui.label(
            RichText::new("Theme files (GTK/Qt) can be exported for use by other desktops.")
                .color(TEXT_DIM),
        );
    }

    fn workspaces_tab(&self, ui: &mut Ui) {
        ui.heading("Workspaces");
        row_value(ui, "Count", &CONFIG.workspaces.to_string());
    }

    fn network_tab(&self, ui: &mut Ui) {
        ui.heading("Network");
        ui.label(RichText::new("Handed off to the system's network manager").color(TEXT_DIM));
        if ui.button("Open NetworkManager").clicked() {
            process::spawn("nm-connection-editor");
        }
        if ui.button("Open system network settings").clicked() {
            process::spawn("gnome-control-center network");
        }
    }

    fn sound_tab(&self, ui: &mut Ui) {
        ui.heading("Sound");
        ui.label(RichText::new("Output device").color(TEXT_DIM));
        ui.label("Built-in Speakers  (Analog Stereo)");
        ui.label(RichText::new("Input device").color(TEXT_DIM));
        ui.label("Built-in Microphone  (Analog Stereo)");
        ui.add_space(8.0);
        ui.label(RichText::new("Master volume").color(TEXT_DIM));
        ui.label("Output: 62%   Input: 45%");
        ui.add_space(8.0);
        if ui.button("Open mixer").clicked() {
            process::spawn("pavucontrol");
        }
        ui.label(
            RichText::new("Per-application volumes are managed in the quick panel.")
                .color(TEXT_DIM),
        );
    }

    fn power_tab(&self, ui: &mut Ui) {
        ui.heading("Power");
        if ui.button("Open power settings").clicked() {
            process::spawn("gnome-control-center power");
        }
    }

    fn app_images_tab(&mut self, ui: &mut Ui, dock: &mut crate::dock::DockUi) {
        ui.heading("App Images");
        ui.label(RichText::new("AppImages the user installed live in ~/appimages").color(TEXT_DIM));
        self.app_images = crate::apps::app_images().unwrap_or_else(|_| Vec::new());
        if self.app_images.is_empty() {
            ui.label(
                RichText::new("No AppImages found. Copy an AppImage into ~/appimages.")
                    .color(TEXT_DIM),
            );
            return;
        }
        ui.add_space(8.0);
        let apps = self.app_images.clone();
        for app in apps {
            ui.horizontal(|ui| {
                ui.label(&app.name);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Launch").clicked() {
                        process::spawn(&app.exec);
                    }
                    if ui.button("Remove").clicked() {
                        self.remove_app_image(dock, &app);
                    }
                });
            });
        }
    }

    fn remove_app_image(&mut self, dock: &mut crate::dock::DockUi, app: &AppEntry) {
        if let Some(path) = &app.path {
            let _ = std::fs::remove_file(path);
        }
        dock.remove_app(&app.id);
        self.app_images.retain(|a| a.id != app.id);
    }

    pub fn handle_pointer_motion(
        &mut self,
        position: smithay::utils::Point<i32, smithay::utils::Logical>,
    ) {
        self.egui.handle_pointer_motion(position);
    }

    pub fn handle_pointer_button(
        &mut self,
        button: smithay::backend::input::MouseButton,
        pressed: bool,
    ) {
        self.egui.handle_pointer_button(button, pressed);
    }

    pub fn handle_pointer_axis(&mut self, x: f64, y: f64) {
        self.egui.handle_pointer_axis(x, y);
    }

    pub fn wants_pointer(&self) -> bool {
        self.open
    }

    pub fn handle_keyboard(
        &mut self,
        handle: &smithay::input::keyboard::KeysymHandle,
        pressed: bool,
        modifiers: smithay::input::keyboard::ModifiersState,
    ) {
        self.egui.handle_keyboard(handle, pressed, modifiers);
    }
}

fn row_toggle(ui: &mut Ui, label: &str, value: bool) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut v = value;
            ui.checkbox(&mut v, "");
        });
    });
}

fn row_value(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).color(TEXT_DIM));
        });
    });
}

fn visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = SURFACE;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = Color32::from_rgb(0x08, 0x09, 0x0b);
    visuals.override_text_color = Some(TEXT);
    visuals
}
