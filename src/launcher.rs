//! Centered quick launcher: a Spotlight-style search over installed applications.

use egui::{
    vec2, Align2, Area, Color32, Context, FontId, Frame, Id, Key, Pos2, Rect, RichText, Rounding,
    ScrollArea, Sense, TextEdit,
};
use smithay::{
    backend::renderer::{
        element::texture::TextureRenderElement,
        gles::{GlesError, GlesTexture},
        glow::GlowRenderer,
    },
    utils::{Logical, Rectangle},
};
use smithay_egui::EguiState;

use crate::apps::AppEntry;

const ACCENT: Color32 = Color32::from_rgb(0xff, 0x6b, 0x00);
const SURFACE: Color32 = Color32::from_rgb(0x17, 0x18, 0x1d);
const SURFACE_HI: Color32 = Color32::from_rgb(0x28, 0x2c, 0x34);
const TEXT: Color32 = Color32::from_rgb(0xec, 0xef, 0xf3);
const TEXT_DIM: Color32 = Color32::from_rgb(0x9a, 0xa1, 0xad);
const HAIRLINE: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 20);
const HOVER_BG: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 16);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickLauncherRequest {
    Activate(String),
}

pub struct QuickLauncherUi {
    egui: EguiState,
    pub open: bool,
    query: String,
    apps: Option<Result<Vec<AppEntry>, String>>,
    scan_pending: bool,
    /// Position into `visible`, not an index into `apps`.
    cursor: usize,
    /// Indices into `apps` that the current query matched, in display order.
    visible: Vec<usize>,
    requests: Vec<QuickLauncherRequest>,
    focus_search: bool,
}

impl Default for QuickLauncherUi {
    fn default() -> Self {
        Self::new()
    }
}

impl QuickLauncherUi {
    pub fn new() -> Self {
        let egui = EguiState::new(Rectangle::from_loc_and_size((0, 0), (1, 1)));
        egui.context().set_visuals(visuals());
        Self {
            egui,
            open: false,
            query: String::new(),
            apps: None,
            scan_pending: true,
            cursor: 0,
            visible: Vec::new(),
            requests: Vec::new(),
            focus_search: false,
        }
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
        if self.scan_pending {
            self.scan_pending = false;
            self.apps = Some(crate::apps::applications());
        }

        let screen = ctx.input(|i| i.screen_rect());
        let panel_w = 520.0_f32.min(screen.width() - 40.0);
        let panel_h = 420.0_f32.min(screen.height() - 80.0);

        // Backdrop
        Area::new(Id::new("ql-backdrop"))
            .order(egui::Order::Background)
            .interactable(true)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                ui.painter()
                    .rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(140));
                if ui
                    .interact(screen, Id::new("ql-backdrop-click"), Sense::click())
                    .clicked()
                {
                    self.open = false;
                }
            });

        Area::new(Id::new("ql-panel"))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, -20.0))
            .movable(false)
            .interactable(true)
            .show(ctx, |ui| {
                Frame::none()
                    .fill(SURFACE.gamma_multiply(0.97))
                    .rounding(Rounding::same(14.0))
                    .stroke(egui::Stroke::new(1.0_f32, HAIRLINE))
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        ui.set_width(panel_w - 32.0);
                        let search = ui.add_sized(
                            [ui.available_width(), 34.0],
                            TextEdit::singleline(&mut self.query)
                                .id(Id::new("ql-search"))
                                .hint_text("Search applications, files, commands...")
                                .font(FontId::proportional(14.0)),
                        );
                        if self.focus_search {
                            search.request_focus();
                            self.focus_search = false;
                        }
                        if search.changed() {
                            self.cursor = 0;
                        }
                        ui.add_space(10.0);

                        // Filter apps
                        let query = self.query.to_lowercase();
                        let visible: Vec<usize> = match &self.apps {
                            Some(Ok(apps)) => (0..apps.len())
                                .filter(|i| {
                                    query.is_empty()
                                        || apps[*i].name.to_lowercase().contains(&query)
                                })
                                .collect(),
                            _ => Vec::new(),
                        };
                        self.visible = visible.clone();

                        if self.apps.as_ref().map(|a| a.is_err()).unwrap_or(false) {
                            ui.label(RichText::new("Failed to load applications").color(TEXT_DIM));
                            return;
                        }
                        if self
                            .apps
                            .as_ref()
                            .map(|a| a.as_ref().unwrap().is_empty())
                            .unwrap_or(true)
                            && query.is_empty()
                        {
                            ui.label(RichText::new("Loading applications...").color(TEXT_DIM));
                            return;
                        }
                        if visible.is_empty() {
                            ui.label(RichText::new("No matches").color(TEXT_DIM));
                            return;
                        }

                        ScrollArea::vertical()
                            .max_height(panel_h - 80.0)
                            .show(ui, |ui| {
                                for (row, idx) in visible.iter().copied().enumerate() {
                                    let app =
                                        self.apps.as_ref().unwrap().as_ref().unwrap()[idx].clone();
                                    let selected = self.cursor == row;
                                    let (rect, response) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 40.0),
                                        Sense::click(),
                                    );
                                    if selected {
                                        ui.painter().rect_filled(
                                            rect,
                                            Rounding::same(8.0),
                                            HOVER_BG,
                                        );
                                        ui.painter().rect_stroke(
                                            rect,
                                            Rounding::same(8.0),
                                            egui::Stroke::new(1.0_f32, ACCENT),
                                        );
                                    } else if response.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            Rounding::same(8.0),
                                            HOVER_BG,
                                        );
                                    }
                                    // icon placeholder
                                    let icon_rect = Rect::from_center_size(
                                        Pos2::new(rect.left() + 20.0, rect.center().y),
                                        vec2(28.0, 28.0),
                                    );
                                    ui.painter().rect_filled(
                                        icon_rect,
                                        Rounding::same(6.0),
                                        SURFACE_HI,
                                    );
                                    let letter = app
                                        .name
                                        .chars()
                                        .next()
                                        .map(|c| c.to_uppercase().to_string())
                                        .unwrap_or("?".to_string());
                                    ui.painter().text(
                                        icon_rect.center(),
                                        Align2::CENTER_CENTER,
                                        letter,
                                        FontId::proportional(14.0),
                                        TEXT,
                                    );
                                    ui.painter().text(
                                        Pos2::new(rect.left() + 44.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        &app.name,
                                        FontId::proportional(13.0),
                                        TEXT,
                                    );
                                    if response.clicked() {
                                        self.requests
                                            .push(QuickLauncherRequest::Activate(app.id.clone()));
                                        self.open = false;
                                    }
                                    if response.hovered() {
                                        self.cursor = row;
                                    }
                                }
                            });
                    });
            });

        // Keyboard handling
        if self.open {
            let (escape, enter, up, down) = ctx.input(|i| {
                (
                    i.key_pressed(Key::Escape),
                    i.key_pressed(Key::Enter),
                    i.key_pressed(Key::ArrowUp),
                    i.key_pressed(Key::ArrowDown),
                )
            });
            if escape {
                self.open = false;
                self.query.clear();
                return;
            }
            if up && self.cursor > 0 {
                self.cursor -= 1;
            }
            if down && self.cursor + 1 < self.visible.len() {
                self.cursor += 1;
            }
            if enter && !self.visible.is_empty() {
                let idx = self.visible[self.cursor.min(self.visible.len() - 1)];
                if let Some(app) = self
                    .apps
                    .as_ref()
                    .and_then(|a| a.as_ref().ok())
                    .and_then(|a| a.get(idx))
                    .cloned()
                {
                    self.requests
                        .push(QuickLauncherRequest::Activate(app.id.clone()));
                    self.open = false;
                    self.query.clear();
                }
            }
        }
    }

    pub fn take_requests(&mut self) -> Vec<QuickLauncherRequest> {
        std::mem::take(&mut self.requests)
    }

    /// The entry a request refers to, looked up by desktop-entry id.
    pub(crate) fn entry(&self, id: &str) -> Option<&AppEntry> {
        self.apps
            .as_ref()
            .and_then(|apps| apps.as_ref().ok())
            .and_then(|apps| apps.iter().find(|app| app.id == id))
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.scan_pending |= self.apps.is_none();
            self.query.clear();
            self.cursor = 0;
            self.focus_search = true;
        }
    }

    pub fn wants_keyboard(&self) -> bool {
        self.open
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

    pub fn handle_keyboard(
        &mut self,
        handle: &smithay::input::keyboard::KeysymHandle,
        pressed: bool,
        modifiers: smithay::input::keyboard::ModifiersState,
    ) {
        self.egui.handle_keyboard(handle, pressed, modifiers);
    }
}

fn visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = SURFACE;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = Color32::from_rgb(0x08, 0x09, 0x0b);
    visuals.override_text_color = Some(TEXT);
    visuals
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app(id: &str, name: &str) -> AppEntry {
        AppEntry {
            id: id.to_string(),
            name: name.to_string(),
            exec: format!("/usr/bin/{id}"),
            icon: None,
            wm_class: None,
            path: None,
        }
    }

    /// A launcher that is already open over a fixed application list, so no scan runs.
    fn make_launcher(apps: Vec<AppEntry>) -> QuickLauncherUi {
        let mut launcher = QuickLauncherUi::new();
        launcher.apps = Some(Ok(apps));
        launcher.scan_pending = false;
        launcher.open = true;
        launcher
    }

    fn run_frame(launcher: &mut QuickLauncherUi, events: Vec<egui::Event>) {
        let ctx = launcher.egui.context().clone();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0))),
            events,
            ..Default::default()
        };
        let open = launcher.open;
        let _ = ctx.run(input, |ctx| launcher.draw_frame(ctx, open));
    }

    fn key(k: egui::Key) -> egui::Event {
        egui::Event::Key {
            key: k,
            pressed: true,
            modifiers: egui::Modifiers::default(),
            repeat: false,
        }
    }

    fn apps() -> Vec<AppEntry> {
        vec![
            test_app("zzz.desktop", "Zzz"),
            test_app("alpha.desktop", "Alpha"),
            test_app("beta.desktop", "Beta"),
        ]
    }

    #[test]
    fn toggle_opens_and_resets_the_query() {
        let mut launcher = QuickLauncherUi::new();
        launcher.apps = Some(Ok(apps()));
        launcher.scan_pending = false;
        launcher.query = "alpha".to_string();
        launcher.cursor = 2;
        launcher.toggle();
        assert!(launcher.open);
        assert!(launcher.query.is_empty());
        assert_eq!(launcher.cursor, 0);
    }

    #[test]
    fn escape_closes_and_clears_the_query() {
        let mut launcher = make_launcher(apps());
        launcher.query = "alp".to_string();
        run_frame(&mut launcher, vec![key(egui::Key::Escape)]);
        assert!(!launcher.open);
        assert!(launcher.query.is_empty());
    }

    #[test]
    fn query_filters_the_visible_list_by_app_index() {
        let mut launcher = make_launcher(apps());
        launcher.query = "a".to_string();
        run_frame(&mut launcher, vec![]);
        // Cursor is a position into `visible`, which still holds indices into `apps`.
        assert_eq!(launcher.visible, vec![1, 2]);
    }

    #[test]
    fn arrows_stay_inside_the_filtered_list() {
        let mut launcher = make_launcher(apps());
        launcher.query = "a".to_string();
        run_frame(&mut launcher, vec![]);
        assert_eq!(launcher.cursor, 0);

        for _ in 0..4 {
            run_frame(&mut launcher, vec![key(egui::Key::ArrowDown)]);
        }
        assert_eq!(launcher.cursor, launcher.visible.len() - 1);

        for _ in 0..4 {
            run_frame(&mut launcher, vec![key(egui::Key::ArrowUp)]);
        }
        assert_eq!(launcher.cursor, 0);
    }

    #[test]
    fn enter_launches_the_highlighted_match() {
        let mut launcher = make_launcher(apps());
        launcher.query = "a".to_string();
        run_frame(&mut launcher, vec![key(egui::Key::Enter)]);
        assert_eq!(
            launcher.take_requests(),
            vec![QuickLauncherRequest::Activate("alpha.desktop".to_string())]
        );
        assert!(!launcher.open);
    }

    #[test]
    fn moving_down_then_enter_launches_the_next_match() {
        let mut launcher = make_launcher(apps());
        launcher.query = "a".to_string();
        run_frame(
            &mut launcher,
            vec![key(egui::Key::ArrowDown), key(egui::Key::Enter)],
        );
        assert_eq!(
            launcher.take_requests(),
            vec![QuickLauncherRequest::Activate("beta.desktop".to_string())]
        );
    }

    #[test]
    fn an_unmatched_enter_requests_nothing() {
        let mut launcher = make_launcher(apps());
        launcher.query = "nothing matches this".to_string();
        run_frame(&mut launcher, vec![key(egui::Key::Enter)]);
        assert!(launcher.take_requests().is_empty());
        assert!(launcher.open);
    }
}
