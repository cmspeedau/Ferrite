use std::{ffi::OsString, sync::Arc, time::Instant};

use once_cell::sync::Lazy;
use smithay::{
    desktop::{layer_map_for_output, PopupManager, Window},
    input::{keyboard::XkbConfig, Seat, SeatState},
    reexports::{
        calloop::{generic::Generic, Interest, LoopHandle, LoopSignal, Mode, PostAction},
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            Display, DisplayHandle,
        },
    },
    utils::{Logical, Point, Rectangle},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        output::OutputManagerState,
        selection::{data_device::DataDeviceState, primary_selection::PrimarySelectionState},
        shell::{
            wlr_layer::{Layer as WlrLayer, WlrLayerShellState},
            xdg::{decoration::XdgDecorationState, XdgShellState},
        },
        shm::ShmState,
        socket::ListeningSocketSource,
    },
};
use tracing::warn;

use crate::dock::{DockRequest, DockUi};
use crate::launcher::{QuickLauncherRequest, QuickLauncherUi};
use crate::notifications::NotificationCenter;
use crate::settings::SettingsPanelUi;
use crate::topbar::{TopBarRequest, TopBarUi};
use crate::utils::{
    focus::FocusTarget,
    process,
    workspace::{app_id, Workspaces},
};
#[cfg(feature = "xwayland")]
use crate::xwayland::XWaylandState;
use crate::{
    config::{load_config, Config},
    debug::FerriteDebug,
};

pub trait Backend {
    fn seat_name(&self) -> String;
}

pub static CONFIG: Lazy<Config> = Lazy::new(load_config);

pub struct FerriteState<BackendData: Backend + 'static> {
    pub dh: DisplayHandle,
    pub backend_data: BackendData,
    pub start_time: Instant,
    pub loop_handle: LoopHandle<'static, Self>,
    pub loop_signal: LoopSignal,

    // protocol state
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub xdg_decoration_state: XdgDecorationState,
    pub shm_state: ShmState,
    pub output_manager_state: OutputManagerState,
    pub data_device_state: DataDeviceState,
    pub primary_selection_state: PrimarySelectionState,
    pub seat_state: SeatState<FerriteState<BackendData>>,
    pub layer_shell_state: WlrLayerShellState,
    pub popup_manager: PopupManager,
    #[cfg(feature = "xwayland")]
    pub xwayland_state: XWaylandState,

    pub seat: Seat<Self>,
    pub seat_name: String,
    pub socket_name: OsString,

    pub workspaces: Workspaces,
    pub pointer_location: Point<f64, Logical>,
    /// The dock and its application grid.
    pub dock: DockUi,
    /// The top bar.
    pub top_bar: TopBarUi,
    /// The settings panel.
    pub settings: SettingsPanelUi,
    /// The centered quick launcher.
    pub launcher: QuickLauncherUi,
    /// The notification centre.
    pub notifications: NotificationCenter,

    #[cfg(feature = "debug")]
    pub debug: FerriteDebug,
}

impl<BackendData: Backend + 'static> FerriteState<BackendData> {
    pub fn new(
        loop_handle: LoopHandle<'static, Self>,
        loop_signal: LoopSignal,
        display: Display<FerriteState<BackendData>>,
        backend_data: BackendData,
    ) -> Self {
        let start_time = Instant::now();

        let dh = display.handle();

        let compositor_state = CompositorState::new::<Self>(&dh);
        let xdg_shell_state = XdgShellState::new::<Self>(&dh);
        let xdg_decoration_state = XdgDecorationState::new::<Self>(&dh);
        let shm_state = ShmState::new::<Self>(&dh, vec![]);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Self>(&dh);
        let primary_selection_state = PrimarySelectionState::new::<Self>(&dh);
        let seat_name = backend_data.seat_name();
        let mut seat = seat_state.new_wl_seat(&dh, seat_name.clone());
        let layer_shell_state = WlrLayerShellState::new::<Self>(&dh);

        let conf = CONFIG.xkb.clone();
        if let Err(err) = seat.add_keyboard((&conf).into(), 200, 25) {
            warn!(
                ?err,
                "Failed to load provided xkb config. Trying default...",
            );
            seat.add_keyboard(XkbConfig::default(), 200, 25)
                .expect("Failed to load xkb configuration files");
        }
        seat.add_pointer();

        let workspaces = Workspaces::new(CONFIG.workspaces);

        // Creates a new listening socket, automatically choosing the next available `wayland` socket name.
        let listening_socket = ListeningSocketSource::new_auto().unwrap();

        // Get the name of the listening socket.
        // Clients will connect to this socket.
        let socket_name = listening_socket.socket_name().to_os_string();

        loop_handle
            .insert_source(listening_socket, move |client_stream, _, state| {
                // Inside the callback, you should insert the client into the display.
                //
                // You may also associate some data with the client when inserting the client.
                state
                    .dh
                    .insert_client(client_stream, Arc::new(ClientState::default()))
                    .unwrap();
            })
            .expect("Failed to init the wayland event source.");

        // You also need to add the display itself to the event loop, so that client events will be processed by wayland-server.
        loop_handle
            .insert_source(
                Generic::new(display, Interest::READ, Mode::Level),
                |_, display, state| {
                    unsafe { display.get_mut().dispatch_clients(state).unwrap() };
                    Ok(PostAction::Continue)
                },
            )
            .expect("Failed to init wayland server source");

        #[cfg(feature = "xwayland")]
        let (xwayland_state, xwayland_source) = XWaylandState::new(&dh);
        #[cfg(feature = "xwayland")]
        loop_handle
            .insert_source(xwayland_source, |event, _, state| {
                state
                    .xwayland_state
                    .on_event(event, state.loop_handle.clone(), &mut state.dh);
            })
            .unwrap();

        Self {
            loop_handle,
            dh,
            backend_data,
            start_time,
            seat_name,
            socket_name,
            compositor_state,
            xdg_shell_state,
            xdg_decoration_state,
            loop_signal,
            shm_state,
            output_manager_state,
            popup_manager: PopupManager::default(),
            seat_state,
            data_device_state,
            primary_selection_state,
            layer_shell_state,
            #[cfg(feature = "xwayland")]
            xwayland_state,
            seat,
            workspaces,
            pointer_location: Point::from((0.0, 0.0)),
            dock: DockUi::new(),
            top_bar: TopBarUi::new(),
            settings: SettingsPanelUi::new(),
            launcher: QuickLauncherUi::new(),
            notifications: NotificationCenter::new(),
            #[cfg(feature = "debug")]
            debug: FerriteDebug {
                egui: smithay_egui::EguiState::new(Rectangle::from_loc_and_size(
                    (0, 0),
                    (800, 600),
                )),
                active: false,
                fps: Default::default(),
            },
        }
    }

    pub fn window_under(&mut self) -> Option<(Window, Point<i32, Logical>)> {
        let pos = self.pointer_location;
        self.workspaces
            .current()
            .window_under(pos)
            .map(|(w, p)| (w.clone(), p))
    }
    pub fn surface_under(&self) -> Option<(FocusTarget, Point<i32, Logical>)> {
        let pos = self.pointer_location;
        let output = self.workspaces.current().outputs().find(|o| {
            let geometry = self.workspaces.current().output_geometry(o).unwrap();
            geometry.contains(pos.to_i32_round())
        })?;
        let output_geo = self.workspaces.current().output_geometry(output).unwrap();
        let layers = layer_map_for_output(output);

        let mut under = None;
        if let Some(layer) = layers
            .layer_under(WlrLayer::Overlay, pos)
            .or_else(|| layers.layer_under(WlrLayer::Top, pos))
        {
            let layer_loc = layers.layer_geometry(layer).unwrap().loc;
            under = Some((layer.clone().into(), output_geo.loc + layer_loc))
        } else if let Some((window, location)) = self.workspaces.current().window_under(pos) {
            under = Some((window.clone().into(), location));
        } else if let Some(layer) = layers
            .layer_under(WlrLayer::Bottom, pos)
            .or_else(|| layers.layer_under(WlrLayer::Background, pos))
        {
            let layer_loc = layers.layer_geometry(layer).unwrap().loc;
            under = Some((layer.clone().into(), output_geo.loc + layer_loc));
        };
        under
    }

    /// Do what the dock asked for during the last frame: raise the application's window when it
    /// is open (on any workspace), start it when it is not.
    pub fn apply_dock_requests(&mut self) {
        for DockRequest::Activate(id) in self.dock.take_requests() {
            let Some(app) = self.dock.entry(&id).cloned() else {
                continue;
            };
            let open = self
                .workspaces
                .all_windows()
                .find(|window| {
                    app_id(window)
                        .map(|found| app.matches_app_id(&found))
                        .unwrap_or(false)
                })
                .map(|window| window.clone());
            match open {
                Some(window) => {
                    if let Some(index) = self.workspaces.index_of(&window) {
                        self.workspaces.activate(index);
                    }
                    self.set_input_focus(FocusTarget::Window(window));
                }
                None => {
                    process::spawn(&app.exec);
                }
            }
        }
    }

    /// Apply what the top bar asked for during the last frame.
    pub fn apply_top_bar_requests(&mut self) {
        for TopBarRequest::Workspace(id) in self.top_bar.take_requests() {
            self.workspaces.activate(id);
            self.set_input_focus_auto();
        }
    }

    /// Do what the quick launcher asked for during the last frame: raise the application's window
    /// when it is open (on any workspace), start it when it is not.
    pub fn apply_launcher_requests(&mut self) {
        for QuickLauncherRequest::Activate(id) in self.launcher.take_requests() {
            let Some(app) = self.launcher.entry(&id).cloned() else {
                continue;
            };
            let open = self
                .workspaces
                .all_windows()
                .find(|window| {
                    app_id(window)
                        .map(|found| app.matches_app_id(&found))
                        .unwrap_or(false)
                })
                .map(|window| window.clone());
            match open {
                Some(window) => {
                    if let Some(index) = self.workspaces.index_of(&window) {
                        self.workspaces.activate(index);
                    }
                    self.set_input_focus(FocusTarget::Window(window));
                }
                None => {
                    process::spawn(&app.exec);
                }
            }
        }
    }

    // Only one overlay receives keyboard events, so opening one closes the others.

    pub fn toggle_quick_launcher(&mut self) {
        if !self.launcher.open {
            self.settings.open = false;
            self.notifications.open = false;
        }
        self.launcher.toggle();
    }

    pub fn toggle_notification_center(&mut self) {
        if !self.notifications.open {
            self.settings.open = false;
            self.launcher.open = false;
        }
        self.notifications.open = !self.notifications.open;
    }

    pub fn toggle_settings(&mut self) {
        if !self.settings.open {
            self.launcher.open = false;
            self.notifications.open = false;
        }
        self.settings.open = !self.settings.open;
    }
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
}
impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}
