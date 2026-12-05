//! The top bar: a compositor-rendered status bar pinned to the top edge of every output.
//!
//! Mirrors the dock in spirit (egui, compositor-rendered, theme from `docs/theme.md`) but stays
//! small: brand, workspace switcher, and a live clock. What the user asks for is reported back as
//! a [`TopBarRequest`]; switching workspaces stays in [`crate::state`].

use egui::{vec2, Align, Area, Color32, Context, Frame, Id, Layout, Pos2, Rect};
use smithay::{
    backend::renderer::{
        element::texture::TextureRenderElement,
        gles::{GlesError, GlesTexture},
        glow::GlowRenderer,
    },
    utils::{Logical, Rectangle},
};
use smithay_egui::EguiState;

use crate::state::CONFIG;
use crate::utils::process;

/// Something the user asked the top bar to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopBarRequest {
    /// Switch to the workspace with this index.
    Workspace(u8),
}

/// Palette (shared with the dock).
const ACCENT: Color32 = Color32::from_rgb(0xff, 0x6b, 0x00);
const SURFACE: Color32 = Color32::from_rgb(0x17, 0x18, 0x1d);
const SURFACE_HI: Color32 = Color32::from_rgb(0x28, 0x2c, 0x34);
const TEXT: Color32 = Color32::from_rgb(0xec, 0xef, 0xf3);
const TEXT_DIM: Color32 = Color32::from_rgb(0x9a, 0xa1, 0xad);
const HAIRLINE: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 20);

pub struct TopBarUi {
    egui: EguiState,
    requests: Vec<TopBarRequest>,
    /// Last computed bar rectangle, in egui screen space; used for hit-testing.
    last_rect: Rect,
    current_workspace: u8,
    workspace_count: u8,
}

impl Default for TopBarUi {
    fn default() -> Self {
        Self::new()
    }
}

impl TopBarUi {
    pub fn new() -> Self {
        let egui = EguiState::new(Rectangle::from_loc_and_size((0, 0), (1, 1)));
        egui.context().set_visuals(visuals());
        Self {
            egui,
            requests: Vec::new(),
            last_rect: Rect::NOTHING,
            current_workspace: 0,
            workspace_count: 3,
        }
    }

    pub fn render(
        &mut self,
        renderer: &mut GlowRenderer,
        area: Rectangle<i32, Logical>,
        current_workspace: u8,
        workspace_count: u8,
    ) -> Result<TextureRenderElement<GlesTexture>, GlesError> {
        self.current_workspace = current_workspace;
        self.workspace_count = workspace_count;
        let egui = self.egui.clone();
        egui.render(|ctx| self.draw_frame(ctx), renderer, area, 1.0, 1.0)
    }

    pub fn draw_frame(&mut self, ctx: &Context) {
        let screen = ctx.input(|i| i.screen_rect());
        let height = CONFIG.top_bar_height.max(24) as f32;
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(screen.width(), height));
        self.last_rect = rect;

        Area::new(Id::new("ferrite-topbar"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .movable(false)
            .interactable(true)
            .show(ctx, |ui| {
                Frame::none()
                    .fill(SURFACE.gamma_multiply(0.92))
                    .stroke(egui::Stroke::new(1.0_f32, HAIRLINE))
                    .inner_margin(egui::Margin::symmetric(16.0, 0.0))
                    .show(ui, |ui| {
                        ui.set_min_width(screen.width());
                        ui.set_height(height);
                        ui.horizontal_centered(|ui| {
                            ui.label(
                                egui::RichText::new("FICSIT OS")
                                    .color(ACCENT)
                                    .size(12.0)
                                    .strong(),
                            );
                            ui.add_space(16.0);
                            for i in 0..self.workspace_count {
                                let label = format!("{}", i + 1);
                                let selected = i == self.current_workspace;
                                let btn = ui.add(egui::Button::new(
                                    egui::RichText::new(label).size(12.0).color(if selected {
                                        ACCENT
                                    } else {
                                        TEXT
                                    }),
                                ));
                                if selected {
                                    ui.painter().rect_stroke(
                                        btn.rect.expand(2.0),
                                        egui::Rounding::same(6.0),
                                        egui::Stroke::new(1.0_f32, ACCENT),
                                    );
                                }
                                if btn.clicked() {
                                    self.requests.push(TopBarRequest::Workspace(i));
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let now = chrono::Local::now();
                                ui.label(
                                    egui::RichText::new(now.format("%H:%M").to_string())
                                        .color(TEXT)
                                        .size(12.0),
                                );
                                ui.add_space(8.0);
                                if ui
                                    .button(egui::RichText::new("⏻").size(12.0).color(TEXT))
                                    .clicked()
                                {
                                    process::spawn("gnome-control-center power");
                                }
                                ui.add_space(4.0);
                                ui.label(egui::RichText::new("🔋 78%").size(11.0).color(TEXT_DIM));
                                ui.add_space(4.0);
                                if ui
                                    .button(egui::RichText::new("🔊").size(12.0).color(TEXT))
                                    .clicked()
                                {
                                    process::spawn("pavucontrol");
                                }
                                ui.add_space(4.0);
                                if ui
                                    .button(egui::RichText::new("📶").size(12.0).color(TEXT))
                                    .clicked()
                                {
                                    process::spawn("nm-connection-editor");
                                }
                                ui.add_space(12.0);
                                ui.label(
                                    egui::RichText::new("Grid Stable")
                                        .color(TEXT_DIM)
                                        .size(11.0),
                                );
                                let dot_rect = ui
                                    .allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover())
                                    .0;
                                ui.painter().circle_filled(
                                    dot_rect.center(),
                                    4.0,
                                    Color32::from_rgb(0x7e, 0xe7, 0x87),
                                );
                            });
                        });
                    });
            });
    }

    pub fn take_requests(&mut self) -> Vec<TopBarRequest> {
        std::mem::take(&mut self.requests)
    }

    pub fn push_request(&mut self, request: TopBarRequest) {
        self.requests.push(request);
    }

    pub fn last_rect(&self) -> Rect {
        self.last_rect
    }

    pub fn contains(&self, pos: egui::Pos2) -> bool {
        self.last_rect.contains(pos)
    }

    pub fn contains_logical(&self, x: i32, y: i32) -> bool {
        self.last_rect.contains(egui::Pos2::new(x as f32, y as f32))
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

    pub fn wants_keyboard(&self) -> bool {
        false
    }
}

fn visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = SURFACE;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = Color32::from_rgb(0x08, 0x09, 0x0b);
    visuals.override_text_color = Some(TEXT);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_fill = SURFACE_HI;
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgba_premultiplied(255, 255, 255, 16);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, ACCENT);
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.6);
    visuals
}

pub fn reserved_height() -> i32 {
    if CONFIG.top_bar {
        CONFIG.top_bar_height.max(24)
    } else {
        0
    }
}
