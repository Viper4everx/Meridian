//! Screen sharing (D68, your answer): the screen or one window as a live
//! video for apps (video calls in Brave, Zoom, Teams, Discord, OBS).
//!
//! How it fits together:
//!
//! 1. An app asks the portal (`meridian-portal`, ScreenCast) to share.
//! 2. The portal shows the "what to share" window (`meridian-shell share`)
//!    and asks the compositor, over D-Bus, to start a cast of what the
//!    person picked (`StartCast`).
//! 3. The compositor makes a PipeWire video stream (PipeWire is the
//!    system's audio and video service) and answers with the stream's
//!    number. The portal hands that number to the app, which reads the
//!    video from PipeWire.
//! 4. Every time the screen is drawn (at most 30 times a second), the
//!    compositor draws it once more into memory and copies the picture
//!    into the stream.
//! 5. When the app stops sharing, the portal asks the compositor to stop
//!    (`StopCast`).
//!
//! Rust concept: PipeWire's objects may only be used on the thread that
//! made them, so all of this lives on the compositor's main thread. The
//! callbacks PipeWire calls write into a small shared record
//! (`Rc<RefCell<…>>`: one owner on one thread, changed through a borrow
//! that is checked while running), which the drawing code reads.

use std::cell::RefCell;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use pipewire as pw;
use pw::properties::properties;
use pw::spa;
use pw::spa::pod::{Pod, Property, PropertyFlags, Value};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::{GlesRenderbuffer, GlesRenderer};
use smithay::backend::renderer::{Bind, ExportMem, Offscreen};
use smithay::output::Output;
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{Interest, Mode, PostAction};
use smithay::utils::{Physical, Rectangle, Size, Transform};
use tracing::{info, warn};

use crate::render::MeridianElement;
use crate::state::Meridian;

/// At most this many pictures a second (enough for calls, light on the
/// processor when there is no graphics card).
const MAX_FPS: u32 = 30;

/// What is shared.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// A whole screen, by its name (like "eDP-1").
    Screen(String),
    /// One window, by its number.
    Window(u64),
}

/// The answer to `StartCast`: the PipeWire stream's number, or why not.
pub type Reply = tokio::sync::oneshot::Sender<Result<(u32, u32, u32), String>>;

/// What PipeWire's callbacks tell the drawing code.
#[derive(Default)]
struct Shared {
    /// The app is reading pictures now.
    streaming: bool,
    /// The picture size agreed with the app, in pixels.
    agreed: Option<(u32, u32)>,
    /// A new picture is wanted right away (sharing just started).
    wants_frame: bool,
    /// The stream broke or the app went away.
    ended: bool,
    /// Waiting to tell the portal the stream's number.
    reply: Option<Reply>,
    size: (u32, u32),
    /// The picture memory, one file per picture slot: (which slot, its
    /// file number, the file).
    memory: Vec<(usize, i64, File)>,
}

struct Cast {
    id: u32,
    target: Target,
    /// Draw the pointer into the picture.
    pointer: bool,
    size: (u32, u32),
    last: Option<Instant>,
    /// A picture failed already (warned once, not 30 times a second).
    warned: bool,
    /// The first picture was sent (logged once).
    sent: bool,
    /// Why no picture was sent last time (logged when it changes).
    waiting: &'static str,
    shared: Rc<RefCell<Shared>>,
    stream: pw::stream::Stream,
    _listener: pw::stream::StreamListener<()>,
}

/// Every running cast and the connection to PipeWire.
pub struct Casting {
    casts: Vec<Cast>,
    next_id: u32,
    /// A redraw is already planned (pictures come at most 30 a second).
    timer_pending: bool,
    core: pw::core::Core,
    _context: pw::context::Context,
    main_loop: pw::main_loop::MainLoop,
}

/// The "which formats can you take?" list: plain RGB pictures of exactly
/// this size, at up to 30 pictures a second.
fn format_pod(width: u32, height: u32) -> Option<Vec<u8>> {
    use spa::param::format::{FormatProperties, MediaSubtype, MediaType};
    use spa::param::video::VideoFormat;
    let object = pw::spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        pw::spa::pod::property!(FormatProperties::MediaType, Id, MediaType::Video),
        pw::spa::pod::property!(FormatProperties::MediaSubtype, Id, MediaSubtype::Raw),
        // The compositor draws red, green, blue, alpha bytes; both names
        // describe exactly those bytes.
        pw::spa::pod::property!(
            FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::RGBx,
            VideoFormat::RGBx,
            VideoFormat::RGBA,
        ),
        pw::spa::pod::property!(
            FormatProperties::VideoSize,
            Rectangle,
            spa::utils::Rectangle { width, height }
        ),
        pw::spa::pod::property!(
            FormatProperties::VideoFramerate,
            Fraction,
            spa::utils::Fraction { num: 0, denom: 1 }
        ),
        pw::spa::pod::property!(
            FormatProperties::VideoMaxFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction {
                num: MAX_FPS,
                denom: 1
            },
            spa::utils::Fraction { num: 1, denom: 1 },
            spa::utils::Fraction {
                num: MAX_FPS,
                denom: 1
            }
        ),
    );
    serialize(object)
}

/// How the picture memory is laid out: one block per picture, shared with
/// the app through a memory file.
fn buffers_pod(width: u32, height: u32) -> Option<Vec<u8>> {
    use spa::sys;
    let stride = (width * 4) as i32;
    let prop = |key: u32, value: Value| Property {
        key,
        flags: PropertyFlags::empty(),
        value,
    };
    let object = pw::spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamBuffers.as_raw(),
        id: spa::param::ParamType::Buffers.as_raw(),
        properties: vec![
            prop(
                sys::SPA_PARAM_BUFFERS_buffers,
                Value::Choice(pw::spa::pod::ChoiceValue::Int(spa::utils::Choice(
                    spa::utils::ChoiceFlags::empty(),
                    spa::utils::ChoiceEnum::Range {
                        default: 4,
                        min: 2,
                        max: 8,
                    },
                ))),
            ),
            prop(sys::SPA_PARAM_BUFFERS_blocks, Value::Int(1)),
            prop(
                sys::SPA_PARAM_BUFFERS_size,
                Value::Int(stride * height as i32),
            ),
            prop(sys::SPA_PARAM_BUFFERS_stride, Value::Int(stride)),
            // Shared memory (a "memory file"): browsers only accept this
            // kind (or graphics-card memory). Written as a list of allowed
            // kinds, the way apps write it, so PipeWire matches both sides;
            // as a plain number it fell back to private memory, which
            // browsers silently drop.
            prop(
                sys::SPA_PARAM_BUFFERS_dataType,
                Value::Choice(pw::spa::pod::ChoiceValue::Int(spa::utils::Choice(
                    spa::utils::ChoiceFlags::empty(),
                    spa::utils::ChoiceEnum::Flags {
                        default: 1 << sys::SPA_DATA_MemFd,
                        flags: vec![1 << sys::SPA_DATA_MemFd],
                    },
                ))),
            ),
        ],
    };
    serialize(object)
}

fn serialize(object: pw::spa::pod::Object) -> Option<Vec<u8>> {
    pw::spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &Value::Object(object),
    )
    .ok()
    .map(|(cursor, _)| cursor.into_inner())
}

/// Connects to PipeWire and lets the compositor's main loop run
/// PipeWire's work. `None` (with a warning) when PipeWire isn't there:
/// then sharing is simply not offered.
pub fn start(state: &mut Meridian) {
    pw::init();
    let made = (|| -> Result<Casting, pw::Error> {
        let main_loop = pw::main_loop::MainLoop::new(None)?;
        let context = pw::context::Context::new(&main_loop)?;
        let core = context.connect(None)?;
        Ok(Casting {
            casts: Vec::new(),
            next_id: 1,
            timer_pending: false,
            core,
            _context: context,
            main_loop,
        })
    })();
    let casting = match made {
        Ok(c) => c,
        Err(err) => {
            warn!("screen sharing is not available: {err}");
            return;
        }
    };
    // PipeWire says "I have work" through a file handle; the compositor's
    // loop watches it and lets PipeWire do that work.
    let source = match casting.main_loop.loop_().fd().try_clone_to_owned() {
        Ok(owned) => Generic::new(owned, Interest::READ, Mode::Level),
        Err(err) => {
            warn!("screen sharing is not available: {err}");
            return;
        }
    };
    let inserted = state
        .loop_handle
        .insert_source(source, |_, _, state: &mut Meridian| {
            state.pipewire_work();
            Ok(PostAction::Continue)
        });
    if let Err(err) = inserted {
        warn!("screen sharing is not available: {err}");
        return;
    }
    state.casting = Some(casting);
    info!("screen sharing ready");
}

impl Meridian {
    /// PipeWire has work: do it, then act on what its callbacks noted.
    fn pipewire_work(&mut self) {
        let Some(casting) = &mut self.casting else {
            return;
        };
        casting.main_loop.loop_().iterate(Duration::ZERO);
        let mut redraw = false;
        casting.casts.retain(|cast| {
            let mut s = cast.shared.borrow_mut();
            redraw |= std::mem::take(&mut s.wants_frame);
            if s.ended {
                info!(cast = cast.id, "screen sharing ended by the app");
            }
            !s.ended
        });
        if redraw {
            self.queue_redraw();
        }
    }

    /// The portal asks to share `target`. The answer (the stream's number
    /// and the picture size) is sent once PipeWire has set the stream up.
    pub fn start_cast(&mut self, target: Target, pointer: bool, reply: Reply) {
        let size = match self.cast_size(&target) {
            Some(size) => size,
            None => {
                let _ = reply.send(Err("there is nothing like that to share".into()));
                return;
            }
        };
        let Some(casting) = &mut self.casting else {
            let _ = reply.send(Err("screen sharing is not available".into()));
            return;
        };
        let id = casting.next_id;
        casting.next_id += 1;
        match make_stream(&casting.core, id, size, reply) {
            Ok((stream, listener, shared)) => {
                info!(cast = id, ?target, "screen sharing starts");
                casting.casts.push(Cast {
                    id,
                    target,
                    pointer,
                    size,
                    last: None,
                    warned: false,
                    sent: false,
                    waiting: "",
                    shared,
                    stream,
                    _listener: listener,
                });
            }
            Err(reply) => {
                if let Some(reply) = reply {
                    let _ = reply.send(Err("PipeWire refused the stream".into()));
                }
            }
        }
    }

    /// The portal says the app stopped sharing (`node`: the stream's
    /// PipeWire number).
    pub fn stop_cast(&mut self, node: u32) {
        if let Some(casting) = &mut self.casting {
            casting.casts.retain(|c| {
                let this = c.stream.node_id() == node;
                if this {
                    let _ = c.stream.disconnect();
                    info!(cast = c.id, "screen sharing stopped");
                }
                !this
            });
        }
    }

    /// How big the shared picture is, in pixels.
    fn cast_size(&self, target: &Target) -> Option<(u32, u32)> {
        match target {
            Target::Screen(name) => {
                let output = self.space.outputs().find(|o| o.name() == *name)?;
                let geo = self.space.output_geometry(output)?;
                let scale = output.current_scale().fractional_scale();
                let size = geo.size.to_f64().to_physical(scale).to_i32_round::<i32>();
                Some((size.w.max(1) as u32, size.h.max(1) as u32))
            }
            Target::Window(id) => {
                let m = self
                    .windows
                    .iter()
                    .find(|m| m.id == meridian_wm::WindowId::from_raw(*id))?;
                let scale = self
                    .space
                    .outputs_for_element(&m.window)
                    .first()
                    .or_else(|| self.space.outputs().next())
                    .map_or(1.0, |o| o.current_scale().fractional_scale());
                let size = m
                    .window
                    .geometry()
                    .size
                    .to_f64()
                    .to_physical(scale)
                    .to_i32_round::<i32>();
                Some((size.w.max(1) as u32, size.h.max(1) as u32))
            }
        }
    }

    /// The screens, for the "what to share" window: name, width, height.
    pub fn cast_screens(&self) -> Vec<(String, u32, u32)> {
        self.space
            .outputs()
            .filter_map(|o| {
                let geo = self.space.output_geometry(o)?;
                Some((o.name(), geo.size.w as u32, geo.size.h as u32))
            })
            .collect()
    }
}

/// Makes the stream; on failure hands the reply back.
#[allow(clippy::type_complexity)]
fn make_stream(
    core: &pw::core::Core,
    id: u32,
    size: (u32, u32),
    reply: Reply,
) -> Result<
    (
        pw::stream::Stream,
        pw::stream::StreamListener<()>,
        Rc<RefCell<Shared>>,
    ),
    Option<Reply>,
> {
    let shared = Rc::new(RefCell::new(Shared {
        reply: Some(reply),
        size,
        ..Shared::default()
    }));
    let take_reply = |shared: &Rc<RefCell<Shared>>| shared.borrow_mut().reply.take();
    let stream = match pw::stream::Stream::new(
        core,
        &format!("meridian-screen-{id}"),
        properties! {
            *pw::keys::MEDIA_CLASS => "Video/Source",
            *pw::keys::MEDIA_ROLE => "Screen",
            *pw::keys::NODE_DESCRIPTION => "Shared screen",
        },
    ) {
        Ok(s) => s,
        Err(_) => return Err(take_reply(&shared)),
    };
    let on_state = Rc::clone(&shared);
    let on_param = Rc::clone(&shared);
    let on_add = Rc::clone(&shared);
    let on_remove = Rc::clone(&shared);
    let listener = stream
        .add_local_listener_with_user_data(())
        .state_changed(move |stream, _, _, new| {
            let mut s = on_state.borrow_mut();
            match new {
                pw::stream::StreamState::Paused => {
                    s.streaming = false;
                    if let Some(reply) = s.reply.take() {
                        let _ = reply.send(Ok((stream.node_id(), s.size.0, s.size.1)));
                    }
                }
                pw::stream::StreamState::Streaming => {
                    s.streaming = true;
                    s.wants_frame = true;
                }
                pw::stream::StreamState::Error(err) => {
                    warn!("screen sharing stream failed: {err}");
                    if let Some(reply) = s.reply.take() {
                        let _ = reply.send(Err(err));
                    }
                    s.ended = true;
                }
                pw::stream::StreamState::Unconnected => {
                    if let Some(reply) = s.reply.take() {
                        let _ = reply.send(Err("the stream closed".into()));
                    }
                    s.ended = true;
                }
                pw::stream::StreamState::Connecting => {}
            }
        })
        .param_changed(move |stream, _, id, param| {
            let Some(param) = param else { return };
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            let mut info = spa::param::video::VideoInfoRaw::new();
            if info.parse(param).is_err() {
                return;
            }
            let (w, h) = (info.size().width, info.size().height);
            on_param.borrow_mut().agreed = Some((w, h));
            if let Some(bytes) = buffers_pod(w, h) {
                if let Some(pod) = Pod::from_bytes(&bytes) {
                    let _ = stream.update_params(&mut [pod]);
                }
            }
        })
        .add_buffer(move |_, _, buffer| {
            let (w, h) = {
                let s = on_add.borrow();
                s.agreed.unwrap_or(s.size)
            };
            let size = w.saturating_mul(4).saturating_mul(h);
            let file = match memory_file(size) {
                Ok(file) => file,
                Err(err) => {
                    warn!("no memory for screen sharing: {err}");
                    return;
                }
            };
            let fd = i64::from(file.as_raw_fd());
            if describe_memory(buffer, fd, size) {
                on_add.borrow_mut().memory.push((buffer as usize, fd, file));
            }
        })
        .remove_buffer(move |_, _, buffer| {
            // Dropping the file frees the memory.
            on_remove
                .borrow_mut()
                .memory
                .retain(|(slot, _, _)| *slot != buffer as usize);
        })
        .register();
    let listener = match listener {
        Ok(l) => l,
        Err(_) => return Err(take_reply(&shared)),
    };
    let Some(bytes) = format_pod(size.0, size.1) else {
        return Err(take_reply(&shared));
    };
    let Some(pod) = Pod::from_bytes(&bytes) else {
        return Err(take_reply(&shared));
    };
    let connected = stream.connect(
        spa::utils::Direction::Output,
        None,
        // DRIVER: the compositor sets the pace (a picture when the screen
        // changes). ALLOC_BUFFERS: the compositor provides the picture
        // memory itself (see `memory_file`), as memory the app can open:
        // memory PipeWire provides on its own is a kind browsers drop.
        pw::stream::StreamFlags::DRIVER | pw::stream::StreamFlags::ALLOC_BUFFERS,
        &mut [pod],
    );
    if connected.is_err() {
        return Err(take_reply(&shared));
    }
    Ok((stream, listener, shared))
}

/// After a screen was drawn: send a new picture to every cast showing
/// something on it.
pub fn after_draw(state: &mut Meridian, output: &Output) {
    let Some(mut casting) = state.casting.take() else {
        return;
    };
    let now = Instant::now();
    let interval = Duration::from_secs(1) / MAX_FPS;
    let locked = state.lock.is_locked();
    let mut redraw_soon = false;
    for cast in &mut casting.casts {
        let wait = |cast: &mut Cast, why: &'static str| {
            if cast.waiting != why {
                cast.waiting = why;
                info!(cast = cast.id, "screen sharing waits: {why}");
            }
        };
        {
            let s = cast.shared.borrow();
            if !s.streaming || s.ended {
                drop(s);
                wait(cast, "the app isn't reading yet");
                continue;
            }
        }
        if cast.last.is_some_and(|t| now.duration_since(t) < interval) {
            // Too soon: draw again shortly so the last change isn't lost.
            redraw_soon = true;
            continue;
        }
        let shown_here = match &cast.target {
            Target::Screen(name) => *name == output.name(),
            Target::Window(id) => {
                // A window is shared only while it is visible, never over
                // the lock screen.
                !locked
                    && state
                        .layout
                        .visible()
                        .any(|r| r.id == meridian_wm::WindowId::from_raw(*id))
                    && state
                        .windows
                        .iter()
                        .find(|m| m.id == meridian_wm::WindowId::from_raw(*id))
                        .is_some_and(|m| {
                            state
                                .space
                                .outputs_for_element(&m.window)
                                .iter()
                                .any(|o| o == output)
                        })
            }
        };
        if !shown_here {
            continue;
        }
        if let Some(size) = state.cast_size(&cast.target) {
            if size != cast.size {
                // The window (or screen) changed size: agree on the new
                // size first.
                cast.size = size;
                {
                    let mut s = cast.shared.borrow_mut();
                    s.size = size;
                    s.agreed = None;
                }
                if let Some(bytes) = format_pod(size.0, size.1) {
                    if let Some(pod) = Pod::from_bytes(&bytes) {
                        let _ = cast.stream.update_params(&mut [pod]);
                    }
                }
                continue;
            }
        }
        if cast.shared.borrow().agreed != Some(cast.size) {
            wait(cast, "the picture size isn't agreed yet");
            continue;
        }
        cast.last = Some(now);
        match send_picture(state, output, cast) {
            Ok(true) if !cast.sent => {
                cast.sent = true;
                info!(cast = cast.id, "screen sharing: first picture sent");
            }
            // Sent: a later wait is worth logging again.
            Ok(true) => cast.waiting = "",
            Ok(false) => wait(cast, "the app hasn't read the earlier pictures"),
            Err(err) if !cast.warned => {
                cast.warned = true;
                warn!(cast = cast.id, "screen sharing picture failed: {err}");
            }
            Err(_) => {}
        }
    }
    if redraw_soon && !casting.timer_pending {
        casting.timer_pending = true;
        let timer = smithay::reexports::calloop::timer::Timer::from_duration(interval);
        let _ = state.loop_handle.insert_source(timer, |_, _, state| {
            if let Some(c) = &mut state.casting {
                c.timer_pending = false;
            }
            state.queue_redraw();
            smithay::reexports::calloop::timer::TimeoutAction::Drop
        });
    }
    state.casting = Some(casting);
}

/// Draws what the cast shows into memory and copies it into the stream.
/// `Ok(false)`: skipped, because the app hasn't read the earlier pictures.
fn send_picture(state: &mut Meridian, output: &Output, cast: &Cast) -> Result<bool, String> {
    let scale = output.current_scale().fractional_scale();
    let (w, h) = cast.size;
    let size: Size<i32, Physical> = Size::from((w as i32, h as i32));
    let (backend, mut scene) = state.split();
    if !cast.pointer {
        scene.pointer = smithay::utils::Point::from((-1.0e9, -1.0e9));
    }
    let renderer = crate::backend::renderer(backend).ok_or("not drawing yet")?;
    let elements: Vec<MeridianElement> = match &cast.target {
        Target::Screen(_) => crate::render::output_elements(renderer, &mut scene, output),
        Target::Window(id) => crate::render::window_elements(renderer, &mut scene, *id, scale)
            .ok_or("the window is gone")?,
    };
    let Some(mut buffer) = cast.stream.dequeue_buffer() else {
        // The app hasn't read the earlier pictures yet: skip this one.
        return Ok(false);
    };
    let datas = buffer.datas_mut();
    let Some(data) = datas.first_mut() else {
        return Err("the stream has no picture memory".into());
    };
    let stride = (w * 4) as usize;
    let fd = data.as_raw().fd;
    let mut written = Ok(());
    draw_into(renderer, &elements, size, scale, |pixels| {
        let shared = cast.shared.borrow();
        written = match shared.memory.iter().find(|(_, f, _)| *f == fd) {
            Some((_, _, file)) => {
                let n = pixels.len().min(stride * h as usize);
                file.write_all_at(&pixels[..n], 0)
                    .map_err(|e| format!("could not write the picture: {e}"))
            }
            None => Err("the picture memory is missing".to_string()),
        };
    })?;
    written?;
    let chunk = data.chunk_mut();
    *chunk.offset_mut() = 0;
    *chunk.stride_mut() = stride as i32;
    *chunk.size_mut() = (stride * h as usize) as u32;
    drop(buffer);
    let _ = cast.stream.trigger_process();
    Ok(true)
}

/// A file that lives only in memory, `size` bytes, for one picture. It is
/// made in the session's runtime folder (kept in memory, never on disk)
/// and its name is removed at once: only the open file remains, shared
/// with the app by its number.
fn memory_file(size: u32) -> std::io::Result<File> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = dir.join(format!(
        "meridian-cast-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    std::fs::remove_file(&path)?;
    file.set_len(u64::from(size))?;
    Ok(file)
}

/// Tells PipeWire that the picture slot `buffer` uses the memory file `fd`
/// of `size` bytes. False when the slot has no room for it.
fn describe_memory(buffer: *mut pw::sys::pw_buffer, fd: i64, size: u32) -> bool {
    // SAFETY: PipeWire calls `add_buffer` with a valid slot that only this
    // thread uses until `remove_buffer`; every pointer is checked for null
    // and the count of memory blocks is checked before the first is
    // written. Only plain number fields are set (no memory is handed over:
    // the file stays owned by `Shared::memory`). PipeWire's Rust crate has
    // no safe way to set these, which is why this block is needed.
    #[allow(unsafe_code)]
    unsafe {
        let Some(buffer) = buffer.as_mut() else {
            return false;
        };
        let Some(spa) = buffer.buffer.as_mut() else {
            return false;
        };
        if spa.n_datas < 1 || spa.datas.is_null() {
            return false;
        }
        let data = &mut *spa.datas;
        data.type_ = spa::sys::SPA_DATA_MemFd;
        data.flags = spa::sys::SPA_DATA_FLAG_READWRITE | spa::sys::SPA_DATA_FLAG_MAPPABLE;
        data.fd = fd;
        data.mapoffset = 0;
        data.maxsize = size;
        data.data = std::ptr::null_mut();
    }
    true
}

/// Draws `elements` into a picture in memory and hands its bytes (red,
/// green, blue, alpha; rows top to bottom) to `use_pixels`.
fn draw_into(
    renderer: &mut GlesRenderer,
    elements: &[MeridianElement],
    size: Size<i32, Physical>,
    scale: f64,
    use_pixels: impl FnOnce(&[u8]),
) -> Result<(), String> {
    let buffer_size = Size::from((size.w, size.h));
    let mut target: GlesRenderbuffer = renderer
        .create_buffer(Fourcc::Abgr8888, buffer_size)
        .map_err(|e| format!("no room to draw: {e}"))?;
    let mut framebuffer = renderer
        .bind(&mut target)
        .map_err(|e| format!("could not draw: {e}"))?;
    let mut damage = OutputDamageTracker::new(size, scale, Transform::Normal);
    damage
        .render_output(
            renderer,
            &mut framebuffer,
            0,
            elements,
            [0.0, 0.0, 0.0, 1.0],
        )
        .map_err(|e| format!("drawing failed: {e:?}"))?;
    let mapping = renderer
        .copy_framebuffer(
            &framebuffer,
            Rectangle::from_size(buffer_size),
            Fourcc::Abgr8888,
        )
        .map_err(|e| format!("could not read the picture: {e}"))?;
    let pixels = renderer
        .map_texture(&mapping)
        .map_err(|e| format!("could not read the picture: {e}"))?;
    use_pixels(pixels);
    Ok(())
}
