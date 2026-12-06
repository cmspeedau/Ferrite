//! Notification center: a compositor-rendered panel for desktop notifications.

use std::time::{SystemTime, UNIX_EPOCH};

use egui::{vec2, Color32, Context, Frame, RichText, ScrollArea, Window};
use smithay::{
    backend::renderer::{
        element::texture::TextureRenderElement,
        gles::{GlesError, GlesTexture},
        glow::GlowRenderer,
    },
    utils::{Logical, Rectangle},
};
use smithay_egui::EguiState;

const ACCENT: Color32 = Color32::from_rgb(0xff, 0x6b, 0x00);
const SURFACE: Color32 = Color32::from_rgb(0x17, 0x18, 0x1d);
const TEXT: Color32 = Color32::from_rgb(0xec, 0xef, 0xf3);
const TEXT_DIM: Color32 = Color32::from_rgb(0x9a, 0xa1, 0xad);
const BORDER: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 20);

#[derive(Clone, Debug)]
pub struct Notification {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    pub time: u64,
}

pub struct NotificationCenter {
    egui: EguiState,
    pub open: bool,
    items: Vec<Notification>,
    next_id: u32,
}

impl Default for NotificationCenter {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationCenter {
    pub fn new() -> Self {
        let egui = EguiState::new(Rectangle::from_loc_and_size((0, 0), (1, 1)));
        egui.context().set_visuals(visuals());
        Self {
            egui,
            open: false,
            items: Vec::new(),
            next_id: 1,
        }
    }

    pub fn notify(&mut self, app: &str, title: &str, body: &str) {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.items.push(Notification {
            id: self.next_id,
            app: app.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            time,
        });
        self.next_id += 1;
        // Keep last 50
        if self.items.len() > 50 {
            self.items.remove(0);
        }
    }

    pub fn dismiss(&mut self, id: u32) {
        self.items.retain(|n| n.id != id);
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn count(&self) -> usize {
        self.items.len()
    }

    pub fn render(
        &mut self,
        renderer: &mut GlowRenderer,
        area: Rectangle<i32, Logical>,
    ) -> Result<TextureRenderElement<GlesTexture>, GlesError> {
        let egui = self.egui.clone();
        let open = self.open;
        egui.render(|ctx| self.draw_frame(ctx, open), renderer, area, 1.0, 1.0)
    }

    pub fn draw_frame(&mut self, ctx: &Context, _open: bool) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        Window::new("Notifications")
            .open(&mut open)
            .default_size(vec2(360.0, 420.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} notifications", self.count())).color(TEXT_DIM),
                    );
                    if ui.button("Clear all").clicked() {
                        self.clear();
                    }
                });
                ui.separator();
                ScrollArea::vertical().show(ui, |ui| {
                    if self.items.is_empty() {
                        ui.label(RichText::new("No notifications").color(TEXT_DIM));
                        return;
                    }
                    for n in self.items.clone().iter().rev() {
                        Frame::none()
                            .fill(SURFACE)
                            .stroke(egui::Stroke::new(1.0_f32, BORDER))
                            .rounding(egui::Rounding::same(8.0))
                            .inner_margin(egui::Margin::same(10.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&n.app).color(ACCENT).size(10.0).strong(),
                                    );
                                    ui.label(
                                        RichText::new(stamp(n.time)).color(TEXT_DIM).size(10.0),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("✕").clicked() {
                                                self.dismiss(n.id);
                                            }
                                        },
                                    );
                                });
                                ui.label(RichText::new(&n.title).strong());
                                if !n.body.is_empty() {
                                    ui.label(RichText::new(&n.body).size(12.0).color(TEXT_DIM));
                                }
                            });
                        ui.add_space(6.0);
                    }
                });
            });
        self.open = open;
    }

    pub fn handle_pointer_motion(&mut self, pos: smithay::utils::Point<i32, Logical>) {
        self.egui.handle_pointer_motion(pos);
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

fn stamp(time: u64) -> String {
    chrono::DateTime::from_timestamp(time as i64, 0)
        .map(|dt| dt.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_else(|| String::from("--:--"))
}

fn visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = SURFACE;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = Color32::from_rgb(0x08, 0x09, 0x0b);
    visuals.override_text_color = Some(TEXT);
    visuals
}
