// HaramBlur System - Native Wayland zwlr_layer_shell_v1 Click-Through Overlay
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::buffer::render_patches_to_argb_buffer;
use crate::{BlurOverlay, OverlayError, OverlayPatch, OverlayRect};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_output, wl_shm, wl_surface},
    Connection, QueueHandle,
};

pub const OVERLAY_NAMESPACE: &str = "haramblur-overlay";

enum OverlayCmd {
    UpdatePatches {
        monitor_name: Option<String>,
        patches: Vec<OverlayPatch>,
    },
    SetPeek(bool),
    ClearAll,
    Shutdown,
}

struct OutputOverlay {
    output_name: String,
    layer_surface: LayerSurface,
    pool: SlotPool,
    width: u32,
    height: u32,
    configured: bool,
    prev_rects: Vec<OverlayRect>,
    current_patches: Vec<OverlayPatch>,
}

struct WaylandOverlayApp {
    registry_state: RegistryState,
    output_state: OutputState,
    compositor_state: CompositorState,
    shm: Shm,
    layer_shell: LayerShell,
    surfaces: HashMap<u32, OutputOverlay>,
    peek_active: bool,
    running: bool,
}

impl WaylandOverlayApp {
    fn create_surface_for_output(
        &mut self,
        qh: &QueueHandle<Self>,
        output: &wl_output::WlOutput,
        output_id: u32,
        output_name: String,
    ) {
        if self.surfaces.contains_key(&output_id) {
            return;
        }
        let surface = self.compositor_state.create_surface(qh);
        // Empty input region -> 100% mouse/keyboard passthrough
        if let Ok(empty_region) = Region::new(&self.compositor_state) {
            surface.set_input_region(Some(empty_region.wl_region()));
        }

        let layer_surface = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some(OVERLAY_NAMESPACE),
            Some(output),
        );
        layer_surface.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer_surface.set_exclusive_zone(-1);
        layer_surface.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer_surface.commit();

        if let Ok(pool) = SlotPool::new(2560 * 1440 * 4, &self.shm) {
            self.surfaces.insert(
                output_id,
                OutputOverlay {
                    output_name,
                    layer_surface,
                    pool,
                    width: 0,
                    height: 0,
                    configured: false,
                    prev_rects: Vec::new(),
                    current_patches: Vec::new(),
                },
            );
        }
    }

    fn redraw_all(&mut self) {
        for ov in self.surfaces.values_mut() {
            if !ov.configured || ov.width == 0 || ov.height == 0 {
                continue;
            }
            let stride = (ov.width as i32) * 4;
            let needed = (stride as usize) * (ov.height as usize);
            if ov.pool.len() < needed {
                let _ = ov.pool.resize(needed);
            }
            let Ok((buffer, canvas)) = ov.pool.create_buffer(
                ov.width as i32,
                ov.height as i32,
                stride,
                wl_shm::Format::Argb8888,
            ) else {
                continue;
            };

            let dirty = render_patches_to_argb_buffer(
                canvas,
                ov.width,
                ov.height,
                &ov.current_patches,
                &ov.prev_rects,
                self.peek_active,
            );
            ov.prev_rects = if self.peek_active {
                Vec::new()
            } else {
                ov.current_patches.iter().map(|p| p.rect).collect()
            };

            let wl_surf = ov.layer_surface.wl_surface();
            // Re-assert empty input region on every commit
            if let Ok(empty_region) = Region::new(&self.compositor_state) {
                wl_surf.set_input_region(Some(empty_region.wl_region()));
            }
            let _ = buffer.attach_to(wl_surf);
            if dirty.is_empty() {
                wl_surf.damage_buffer(0, 0, ov.width as i32, ov.height as i32);
            } else {
                for r in dirty {
                    wl_surf.damage_buffer(r.x, r.y, r.width as i32, r.height as i32);
                }
            }
            wl_surf.commit();
        }
    }
}

impl CompositorHandler for WaylandOverlayApp {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_factor: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wayland_client::protocol::wl_output::Transform,
    ) {
    }
    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
    }
    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for WaylandOverlayApp {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        let info = self.output_state.info(&output);
        let id = info.as_ref().map(|i| i.id).unwrap_or(0);
        let name = info
            .and_then(|i| i.name)
            .unwrap_or_else(|| format!("output-{id}"));
        self.create_surface_for_output(qh, &output, id, name);
    }
    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }
    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        if let Some(info) = self.output_state.info(&output) {
            self.surfaces.remove(&info.id);
        }
    }
}

impl LayerShellHandler for WaylandOverlayApp {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        self.running = false;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        for ov in self.surfaces.values_mut() {
            if ov.layer_surface.wl_surface() == layer.wl_surface() {
                ov.width = configure.new_size.0.max(1);
                ov.height = configure.new_size.1.max(1);
                ov.configured = true;
                break;
            }
        }
        self.redraw_all();
    }
}

impl ShmHandler for WaylandOverlayApp {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for WaylandOverlayApp {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState];
}

delegate_compositor!(WaylandOverlayApp);
delegate_output!(WaylandOverlayApp);
delegate_shm!(WaylandOverlayApp);
delegate_layer!(WaylandOverlayApp);
delegate_registry!(WaylandOverlayApp);

pub struct WaylandLayerOverlay {
    cmd_tx: Sender<OverlayCmd>,
    thread: Option<JoinHandle<()>>,
}

impl WaylandLayerOverlay {
    pub fn spawn() -> Result<Self, OverlayError> {
        let conn = Connection::connect_to_env()
            .map_err(|e| OverlayError::Backend(format!("Wayland connect failed: {e}")))?;
        let (globals, mut event_queue) = registry_queue_init(&conn)
            .map_err(|e| OverlayError::Backend(format!("Wayland registry init failed: {e}")))?;
        let qh = event_queue.handle();

        let compositor_state = CompositorState::bind(&globals, &qh)
            .map_err(|e| OverlayError::Backend(format!("wl_compositor unavailable: {e}")))?;
        let layer_shell = LayerShell::bind(&globals, &qh)
            .map_err(|e| OverlayError::Backend(format!("zwlr_layer_shell_v1 unavailable: {e}")))?;
        let shm = Shm::bind(&globals, &qh)
            .map_err(|e| OverlayError::Backend(format!("wl_shm unavailable: {e}")))?;

        let mut app = WaylandOverlayApp {
            registry_state: RegistryState::new(&globals),
            output_state: OutputState::new(&globals, &qh),
            compositor_state,
            shm,
            layer_shell,
            surfaces: HashMap::new(),
            peek_active: false,
            running: true,
        };

        // Initial roundtrip so outputs & layer surfaces configure immediately
        event_queue
            .roundtrip(&mut app)
            .map_err(|e| OverlayError::Backend(format!("Wayland initial roundtrip: {e}")))?;
        let outputs: Vec<_> = app.output_state.outputs().collect();
        for out in outputs {
            if let Some(info) = app.output_state.info(&out) {
                let name = info.name.unwrap_or_else(|| format!("output-{}", info.id));
                app.create_surface_for_output(&qh, &out, info.id, name);
            }
        }
        let _ = event_queue.roundtrip(&mut app);

        let (cmd_tx, cmd_rx) = mpsc::channel::<OverlayCmd>();
        let thread = thread::spawn(move || {
            while app.running {
                let mut dirty = false;
                while let Ok(cmd) = cmd_rx.try_recv() {
                    match cmd {
                        OverlayCmd::UpdatePatches {
                            monitor_name,
                            patches,
                        } => {
                            for ov in app.surfaces.values_mut() {
                                if monitor_name
                                    .as_deref()
                                    .map(|m| m == ov.output_name)
                                    .unwrap_or(true)
                                {
                                    ov.current_patches = patches.clone();
                                }
                            }
                            dirty = true;
                        }
                        OverlayCmd::SetPeek(peek) => {
                            app.peek_active = peek;
                            dirty = true;
                        }
                        OverlayCmd::ClearAll => {
                            for ov in app.surfaces.values_mut() {
                                ov.current_patches.clear();
                            }
                            dirty = true;
                        }
                        OverlayCmd::Shutdown => {
                            app.running = false;
                            for ov in app.surfaces.values_mut() {
                                ov.current_patches.clear();
                            }
                            app.redraw_all();
                            let _ = event_queue.roundtrip(&mut app);
                            return;
                        }
                    }
                }
                if dirty {
                    app.redraw_all();
                    let _ = event_queue.roundtrip(&mut app);
                } else {
                    let _ = event_queue.flush();
                    if let Some(guard) = event_queue.prepare_read() {
                        let _ = guard.read();
                    }
                    let _ = event_queue.dispatch_pending(&mut app);
                }
                thread::sleep(Duration::from_millis(8));
            }
        });

        Ok(Self {
            cmd_tx,
            thread: Some(thread),
        })
    }
}

impl BlurOverlay for WaylandLayerOverlay {
    fn update_patches(
        &mut self,
        monitor_name: Option<&str>,
        patches: Vec<OverlayPatch>,
    ) -> Result<(), OverlayError> {
        self.cmd_tx
            .send(OverlayCmd::UpdatePatches {
                monitor_name: monitor_name.map(|s| s.to_string()),
                patches,
            })
            .map_err(|e| OverlayError::Backend(e.to_string()))
    }

    fn set_peek(&mut self, peek_active: bool) -> Result<(), OverlayError> {
        self.cmd_tx
            .send(OverlayCmd::SetPeek(peek_active))
            .map_err(|e| OverlayError::Backend(e.to_string()))
    }

    fn clear_all(&mut self) -> Result<(), OverlayError> {
        self.cmd_tx
            .send(OverlayCmd::ClearAll)
            .map_err(|e| OverlayError::Backend(e.to_string()))
    }
}

impl Drop for WaylandLayerOverlay {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(OverlayCmd::Shutdown);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}
