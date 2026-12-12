//! Real hardware: the normal session.
//!
//! Steps at start-up:
//! 1. Ask the system (logind, through libseat) for the right to use this
//!    computer's screen and input devices.
//! 2. Open the main graphics card and set up OpenGL ES on it (or software
//!    rendering if that is all there is, as in virtual machines).
//! 3. Find connected screens and start drawing on each.
//! 4. Read keyboards, mice and touchpads with libinput.
//!
//! Frames: after a frame is shown, the screen reports a "vblank"; if
//! anything changed since, the next frame is drawn. When nothing changes,
//! nothing is drawn, which saves battery.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use smithay::backend::allocator::format::FormatSet;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::allocator::{Fourcc, Modifier};
use smithay::backend::drm::compositor::{FrameFlags, PrimaryPlaneElement};
use smithay::backend::drm::exporter::gbm::GbmFramebufferExporter;
use smithay::backend::drm::output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements};
use smithay::backend::drm::{DrmDevice, DrmDeviceFd, DrmEvent, DrmNode, NodeType};
use smithay::backend::egl::context::ContextPriority;
use smithay::backend::egl::{EGLContext, EGLDevice, EGLDisplay};
use smithay::backend::input::InputEvent;
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::{ImportDma, ImportEgl, ImportMemWl};
use smithay::backend::session::libseat::LibSeatSession;
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::backend::udev::{all_gpus, primary_gpu, UdevBackend, UdevEvent};
use smithay::output::{Mode as WlMode, Output, PhysicalProperties};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{EventLoop, RegistrationToken};
use smithay::reexports::drm::control::{connector, crtc, ModeTypeFlags};
use smithay::reexports::input::Libinput;
use smithay::reexports::rustix::fs::OFlags;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::DeviceFd;
use smithay::wayland::dmabuf::DmabufFeedbackBuilder;
use smithay_drm_extras::drm_scanner::{DrmScanEvent, DrmScanner};
use tracing::{error, info, warn};

use crate::backend::Backend;
use crate::render::{self, MeridianElement};
use crate::shaders::Shaders;
use crate::state::Meridian;

/// 8-bit color is enough for office work and supported everywhere.
const COLOR_FORMATS: &[Fourcc] = &[Fourcc::Argb8888, Fourcc::Xrgb8888];

type Manager = DrmOutputManager<
    GbmAllocator<DrmDeviceFd>,
    GbmFramebufferExporter<DrmDeviceFd>,
    (),
    DrmDeviceFd,
>;
type Surface =
    DrmOutput<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;

/// Where a screen is in its drawing cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cycle {
    /// Nothing waiting.
    Idle,
    /// A redraw is scheduled.
    Queued,
    /// A frame was handed to the screen; waiting for it to be shown.
    /// `again` is set if something changed in the meantime.
    Waiting { again: bool },
}

struct Screen {
    output: Output,
    surface: Surface,
    cycle: Cycle,
}

struct Gpu {
    node: DrmNode,
    /// No hardware acceleration: draw everything into one picture (no
    /// separate hardware layers for the pointer or apps).
    software: bool,
    manager: Manager,
    scanner: DrmScanner,
    screens: HashMap<crtc::Handle, Screen>,
    _token: RegistrationToken,
}

pub struct UdevData {
    session: LibSeatSession,
    gpu: Option<Gpu>,
    pub renderer: Option<GlesRenderer>,
}

impl UdevData {
    pub fn early_import(&mut self, surface: &WlSurface) {
        let _ = surface;
        // Optional optimisation (moving buffers to the GPU before drawing);
        // drawing works without it.
    }

    pub fn switch_vt(&mut self, vt: i32) {
        if let Err(err) = self.session.change_vt(vt) {
            warn!(?err, vt, "could not switch to the text console");
        }
    }
}

/// Starts the real-hardware backend.
pub fn init(
    event_loop: &mut EventLoop<'static, Meridian>,
    state: &mut Meridian,
) -> anyhow::Result<()> {
    let (session, notifier) = LibSeatSession::new().map_err(|e| {
        anyhow::anyhow!(
            "could not get access to this computer's screen ({e}); is this a graphical login?"
        )
    })?;
    let seat_name = session.seat();

    let primary = primary_gpu(&seat_name)
        .ok()
        .flatten()
        .and_then(|path| DrmNode::from_path(path).ok())
        .or_else(|| {
            all_gpus(&seat_name)
                .ok()?
                .into_iter()
                .find_map(|path| DrmNode::from_path(path).ok())
        })
        .ok_or_else(|| anyhow::anyhow!("no graphics card found"))?;
    info!(%primary, "using graphics card");

    state.backend = Backend::Udev(UdevData {
        session: session.clone(),
        gpu: None,
        renderer: None,
    });

    // Input devices.
    let mut libinput =
        Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
    libinput
        .udev_assign_seat(&seat_name)
        .map_err(|()| anyhow::anyhow!("could not read input devices"))?;
    let input_backend = LibinputInputBackend::new(libinput.clone());
    event_loop
        .handle()
        .insert_source(input_backend, move |mut event, _, state| {
            if let InputEvent::DeviceAdded { device } = &mut event {
                // Tap to click, natural scrolling and pointer speed as
                // chosen in Settings → Mouse & touchpad.
                state.add_input_device(device.clone());
            }
            state.process_input_event(event);
        })
        .map_err(|e| anyhow::anyhow!("input: {e}"))?;

    // Switching to a text console and back pauses and resumes everything.
    let mut libinput_for_session = libinput.clone();
    event_loop
        .handle()
        .insert_source(notifier, move |event, _, state| match event {
            SessionEvent::PauseSession => {
                info!("session paused (another console is active)");
                libinput_for_session.suspend();
                if let Backend::Udev(data) = &mut state.backend {
                    if let Some(gpu) = data.gpu.as_mut() {
                        gpu.manager.pause();
                    }
                }
            }
            SessionEvent::ActivateSession => {
                info!("session resumed");
                if libinput_for_session.resume().is_err() {
                    error!("could not resume input devices");
                }
                if let Backend::Udev(data) = &mut state.backend {
                    if let Some(gpu) = data.gpu.as_mut() {
                        if let Err(err) = gpu.manager.activate(false) {
                            error!(?err, "could not resume the screen");
                        }
                        for screen in gpu.screens.values_mut() {
                            screen.cycle = Cycle::Idle;
                        }
                    }
                }
                state.queue_redraw();
            }
        })
        .map_err(|e| anyhow::anyhow!("session events: {e}"))?;

    // Graphics cards.
    let udev = UdevBackend::new(&seat_name).map_err(|e| anyhow::anyhow!("udev: {e}"))?;
    let primary_path = udev.device_list().find_map(|(id, path)| {
        let node = DrmNode::from_dev_id(id).ok()?;
        let same = node == primary
            || primary
                .node_with_type(NodeType::Primary)
                .and_then(|n| n.ok())
                == Some(node);
        same.then(|| (node, path.to_path_buf()))
    });
    let (node, path) =
        primary_path.ok_or_else(|| anyhow::anyhow!("the graphics card disappeared"))?;
    add_gpu(event_loop, state, node, &path)?;

    event_loop
        .handle()
        .insert_source(udev, move |event, _, state| match event {
            UdevEvent::Changed { device_id } => {
                // A screen was plugged in or out.
                if let Ok(node) = DrmNode::from_dev_id(device_id) {
                    scan_screens(state, node);
                }
            }
            UdevEvent::Added { device_id, .. } => {
                info!(
                    device_id,
                    "another graphics device appeared; only the main one is used"
                );
            }
            UdevEvent::Removed { device_id } => {
                warn!(device_id, "a graphics device was removed");
            }
        })
        .map_err(|e| anyhow::anyhow!("udev events: {e}"))?;

    // Inactivity lock (blueprint: lock screen timeout).
    event_loop
        .handle()
        .insert_source(
            Timer::from_duration(Duration::from_secs(15)),
            |_, _, state| {
                crate::lock::check_idle(state);
                TimeoutAction::ToDuration(Duration::from_secs(15))
            },
        )
        .map_err(|e| anyhow::anyhow!("idle timer: {e}"))?;

    Ok(())
}

fn add_gpu(
    event_loop: &mut EventLoop<'static, Meridian>,
    state: &mut Meridian,
    node: DrmNode,
    path: &Path,
) -> anyhow::Result<()> {
    let Backend::Udev(data) = &mut state.backend else {
        anyhow::bail!("not on real hardware");
    };
    let fd = data
        .session
        .open(
            path,
            OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
        )
        .map_err(|e| anyhow::anyhow!("could not open {}: {e}", path.display()))?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (drm, notifier) = DrmDevice::new(fd.clone(), true)?;
    let gbm = GbmDevice::new(fd)?;

    // SAFETY: the GBM device lives as long as the renderer that uses it
    // (both are kept in `UdevData` until the compositor exits). This is the
    // documented way to start EGL on a graphics card.
    #[allow(unsafe_code)]
    let display = unsafe { EGLDisplay::new(gbm.clone())? };
    let software = EGLDevice::device_for_display(&display)
        .map(|d| d.is_software())
        .unwrap_or(true);
    if software {
        info!("no hardware graphics acceleration; drawing in software (slower, but works)");
    }
    let render_node = EGLDevice::device_for_display(&display)
        .ok()
        .and_then(|d| d.try_get_render_node().ok().flatten())
        .unwrap_or(node);
    let context = EGLContext::new_with_priority(&display, ContextPriority::High)?;
    // SAFETY: the context was just created for this display and is used only
    // by this renderer, on this thread.
    #[allow(unsafe_code)]
    let mut renderer = unsafe { GlesRenderer::new(context)? };

    state.shaders = Some(Shaders::compile(&mut renderer)?);
    state.shm_state.update_formats(renderer.shm_formats());
    if let Err(err) = renderer.bind_wl_display(&state.display_handle) {
        info!(?err, "older apps' GPU buffers are not supported");
    }
    let feedback =
        DmabufFeedbackBuilder::new(render_node.dev_id(), renderer.dmabuf_formats()).build()?;
    let global = state
        .dmabuf_state
        .create_global_with_default_feedback::<Meridian>(&state.display_handle, &feedback);
    state.dmabuf_global = Some(global);

    let allocator = GbmAllocator::new(
        gbm.clone(),
        GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
    );
    let exporter = GbmFramebufferExporter::new(gbm.clone(), Some(render_node));
    // Software rendering can only draw into buffers laid out plainly in
    // memory: "linear", or "implicit" (unspecified), which on displays
    // without a GPU means linear. Offering it other layouts crashed the
    // second frame in VM testing; Smithay's own example has the same rule.
    let render_formats: FormatSet = renderer
        .egl_context()
        .dmabuf_render_formats()
        .iter()
        .filter(|format| {
            !software || matches!(format.modifier, Modifier::Linear | Modifier::Invalid)
        })
        .copied()
        .collect();
    let manager = Manager::new(
        drm,
        allocator,
        exporter,
        Some(gbm),
        COLOR_FORMATS.iter().copied(),
        render_formats,
    );

    let token = event_loop
        .handle()
        .insert_source(notifier, move |event, _, state| match event {
            DrmEvent::VBlank(crtc) => vblank(state, crtc),
            DrmEvent::Error(err) => error!(?err, "graphics card error"),
        })
        .map_err(|e| anyhow::anyhow!("graphics events: {e}"))?;

    let Backend::Udev(data) = &mut state.backend else {
        anyhow::bail!("not on real hardware");
    };
    data.renderer = Some(renderer);
    data.gpu = Some(Gpu {
        node,
        software,
        manager,
        scanner: DrmScanner::new(),
        screens: HashMap::new(),
        _token: token,
    });
    scan_screens(state, node);
    Ok(())
}

/// Looks for screens plugged in or out and sets them up or removes them.
fn scan_screens(state: &mut Meridian, node: DrmNode) {
    let Backend::Udev(data) = &mut state.backend else {
        return;
    };
    let Some(gpu) = data.gpu.as_mut() else { return };
    if gpu.node != node {
        return;
    }
    let events = match gpu.scanner.scan_connectors(gpu.manager.device()) {
        Ok(events) => events,
        Err(err) => {
            warn!(?err, "could not look for screens");
            return;
        }
    };
    for event in events {
        match event {
            DrmScanEvent::Connected {
                connector,
                crtc: Some(crtc),
            } => screen_connected(state, connector, crtc),
            DrmScanEvent::Disconnected {
                crtc: Some(crtc), ..
            } => screen_disconnected(state, crtc),
            DrmScanEvent::Connected {
                connector,
                crtc: None,
            } => warn!(
                screen = %format!("{}-{}", connector.interface().as_str(), connector.interface_id()),
                "a screen is plugged in but the graphics card has no free output for it"
            ),
            _ => {}
        }
    }
    // Windows follow the new screen arrangement.
    let area = state.area_at(state.pointer_location);
    state.layout.area_changed(area);
    let ids: Vec<_> = state.windows.iter().map(|m| m.id).collect();
    for id in ids {
        state.apply(id);
    }
    state.queue_redraw();
}

fn screen_connected(state: &mut Meridian, connector: connector::Info, crtc: crtc::Handle) {
    let name = format!(
        "{}-{}",
        connector.interface().as_str(),
        connector.interface_id()
    );
    let Some(&mode) = connector
        .modes()
        .iter()
        .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
        .or_else(|| connector.modes().first())
    else {
        warn!(%name, "screen has no usable resolution");
        return;
    };
    let (w_mm, h_mm) = connector.size().unwrap_or((0, 0));
    let output = Output::new(
        name.clone(),
        PhysicalProperties {
            size: (w_mm as i32, h_mm as i32).into(),
            subpixel: connector.subpixel().into(),
            make: "Unknown".into(),
            model: name.clone(),
        },
    );
    let wl_mode = WlMode::from(mode);
    // Screens sit side by side, left to right.
    let x = state
        .space
        .outputs()
        .filter_map(|o| state.space.output_geometry(o))
        .map(|g| g.loc.x + g.size.w)
        .max()
        .unwrap_or(0);
    let _global = output.create_global::<Meridian>(&state.display_handle);
    output.set_preferred(wl_mode);
    // The scaling chosen in Settings → Display (read at start, before
    // the screen existed).
    output.change_current_state(
        Some(wl_mode),
        None,
        Some(smithay::output::Scale::Fractional(state.scale)),
        Some((x, 0).into()),
    );
    state.space.map_output(&output, (x, 0));
    if state.space.outputs().count() == 1 {
        // Start with the pointer in the middle of the first screen.
        let size = wl_mode.size;
        state.pointer_location = (f64::from(size.w) / 2.0, f64::from(size.h) / 2.0).into();
    }

    let Backend::Udev(data) = &mut state.backend else {
        return;
    };
    let (Some(gpu), Some(renderer)) = (data.gpu.as_mut(), data.renderer.as_mut()) else {
        return;
    };
    let surface = match gpu.manager.initialize_output::<_, MeridianElement>(
        crtc,
        mode,
        &[connector.handle()],
        &output,
        None,
        renderer,
        &DrmOutputRenderElements::default(),
    ) {
        Ok(surface) => surface,
        Err(err) => {
            warn!(%name, ?err, "could not start the screen");
            state.space.unmap_output(&output);
            return;
        }
    };
    info!(%name, w = wl_mode.size.w, h = wl_mode.size.h, "screen connected");
    gpu.screens.insert(
        crtc,
        Screen {
            output,
            surface,
            cycle: Cycle::Idle,
        },
    );
    // A top bar and a switcher for it (D96).
    state
        .desktops_bus
        .send(crate::desktops_bus::Update::ScreensChanged);
}

fn screen_disconnected(state: &mut Meridian, crtc: crtc::Handle) {
    let Backend::Udev(data) = &mut state.backend else {
        return;
    };
    let Some(gpu) = data.gpu.as_mut() else { return };
    if let Some(screen) = gpu.screens.remove(&crtc) {
        info!(name = %screen.output.name(), "screen disconnected");
        state.space.unmap_output(&screen.output);
        state.wallpapers.remove(&screen.output.name());
        state
            .desktops_bus
            .send(crate::desktops_bus::Update::ScreensChanged);
    }
}

/// Asks every screen to redraw: now if idle, after the current frame if one
/// is being shown.
pub fn queue_redraw(state: &mut Meridian) {
    let Backend::Udev(data) = &mut state.backend else {
        return;
    };
    let Some(gpu) = data.gpu.as_mut() else { return };
    let mut to_start = Vec::new();
    for (crtc, screen) in gpu.screens.iter_mut() {
        match screen.cycle {
            Cycle::Idle => {
                screen.cycle = Cycle::Queued;
                to_start.push(*crtc);
            }
            Cycle::Waiting { .. } => screen.cycle = Cycle::Waiting { again: true },
            Cycle::Queued => {}
        }
    }
    for crtc in to_start {
        state
            .loop_handle
            .insert_idle(move |state| draw(state, crtc));
    }
}

/// The screen showed the last frame.
fn vblank(state: &mut Meridian, crtc: crtc::Handle) {
    let again = {
        let Backend::Udev(data) = &mut state.backend else {
            return;
        };
        let Some(gpu) = data.gpu.as_mut() else { return };
        let Some(screen) = gpu.screens.get_mut(&crtc) else {
            return;
        };
        if let Err(err) = screen.surface.frame_submitted() {
            warn!(?err, "frame was not shown");
        }
        let again = matches!(screen.cycle, Cycle::Waiting { again: true });
        screen.cycle = if again { Cycle::Queued } else { Cycle::Idle };
        again
    };
    if again {
        draw(state, crtc);
    }
}

fn draw(state: &mut Meridian, crtc: crtc::Handle) {
    let output = {
        let (backend, mut scene) = state.split();
        let Backend::Udev(data) = backend else { return };
        let (Some(gpu), Some(renderer)) = (data.gpu.as_mut(), data.renderer.as_mut()) else {
            return;
        };
        let Some(screen) = gpu.screens.get_mut(&crtc) else {
            return;
        };
        if screen.cycle != Cycle::Queued {
            return;
        }
        let output = screen.output.clone();
        let elements = render::output_elements(renderer, &mut scene, &output);
        let flags = if gpu.software {
            FrameFlags::empty()
        } else {
            FrameFlags::DEFAULT
        };
        let result = screen
            .surface
            .render_frame(renderer, &elements, [0.0, 0.0, 0.0, 1.0], flags);
        // Drawing may still be going on in the background. Wait for it before
        // the frame is shown; otherwise the screen could show a half-drawn
        // picture, and software rendering could still be writing into a
        // buffer the screen already uses (this crashed in VM testing).
        if let Ok(frame) = &result {
            if let PrimaryPlaneElement::Swapchain(element) = &frame.primary_element {
                if element.sync.wait().is_err() {
                    warn!("waiting for drawing to finish was interrupted");
                }
            }
        }
        match result {
            Ok(frame) if !frame.is_empty => match screen.surface.queue_frame(()) {
                Ok(()) => screen.cycle = Cycle::Waiting { again: false },
                Err(err) => {
                    warn!(?err, "could not show the frame");
                    screen.cycle = Cycle::Idle;
                }
            },
            // Nothing changed on this screen.
            Ok(_) => screen.cycle = Cycle::Idle,
            Err(err) => {
                warn!(?err, "drawing failed");
                screen.cycle = Cycle::Idle;
            }
        }
        output
    };
    render::after_frame(state, &output);
    crate::cast::after_draw(state, &output);
    state.space.refresh();
    state.popups.cleanup();
    let _ = state.display_handle.flush_clients();
}

/// Unused import guard for `ImportDma` (used through the trait in mod.rs).
#[allow(dead_code)]
fn _uses(r: &mut GlesRenderer) {
    let _ = r.dmabuf_formats();
}
