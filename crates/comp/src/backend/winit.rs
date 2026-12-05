//! Development backend: Meridian runs inside a window of another desktop.
//! Start it with `meridian-comp --nested`.

use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::winit::{self, WinitEvent, WinitGraphicsBackend};
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::calloop::EventLoop;
use smithay::utils::{Rectangle, Transform};
use tracing::warn;

use crate::backend::Backend;
use crate::render;
use crate::shaders::Shaders;
use crate::state::Meridian;

pub struct WinitData {
    pub backend: WinitGraphicsBackend<GlesRenderer>,
    pub output: Output,
    pub damage: OutputDamageTracker,
}

impl WinitData {
    pub fn request_redraw(&mut self) {
        self.backend.window().request_redraw();
    }
}

/// Sets up the window and hooks its events into the event loop.
pub fn init(
    event_loop: &mut EventLoop<'static, Meridian>,
    state: &mut Meridian,
) -> anyhow::Result<()> {
    let (mut backend, winit_loop) =
        winit::init::<GlesRenderer>().map_err(|e| anyhow::anyhow!("nested window: {e}"))?;
    state.shaders = Some(Shaders::compile(backend.renderer())?);
    state
        .shm_state
        .update_formats(smithay::backend::renderer::ImportMemWl::shm_formats(
            backend.renderer(),
        ));

    let mode = Mode {
        size: backend.window_size(),
        refresh: 60_000,
    };
    let output = Output::new(
        "nested".to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "Meridian".into(),
            model: "Nested window".into(),
        },
    );
    let _global = output.create_global::<Meridian>(&state.display_handle);
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        None,
        Some((0, 0).into()),
    );
    output.set_preferred(mode);
    state.space.map_output(&output, (0, 0));
    let damage = OutputDamageTracker::from_output(&output);

    state.backend = Backend::Winit(WinitData {
        backend,
        output,
        damage,
    });

    event_loop
        .handle()
        .insert_source(winit_loop, move |event, _, state| match event {
            WinitEvent::Resized { size, .. } => {
                if let Backend::Winit(data) = &mut state.backend {
                    let mode = Mode {
                        size,
                        refresh: 60_000,
                    };
                    data.output
                        .change_current_state(Some(mode), None, None, None);
                    data.output.set_preferred(mode);
                }
                let area = state.area_at((0.0, 0.0).into());
                state.layout.area_changed(area);
                let ids: Vec<_> = state.windows.iter().map(|m| m.id).collect();
                for id in ids {
                    state.apply(id);
                }
            }
            WinitEvent::Input(event) => state.process_input_event(event),
            WinitEvent::Redraw => redraw(state),
            WinitEvent::CloseRequested => state.loop_signal.stop(),
            _ => {}
        })
        .map_err(|e| anyhow::anyhow!("nested events: {e}"))?;
    Ok(())
}

fn redraw(state: &mut Meridian) {
    let output = {
        let (backend, mut scene) = state.split();
        let Backend::Winit(data) = backend else {
            return;
        };
        let size = data.backend.window_size();
        let age = data.backend.buffer_age().unwrap_or(0);
        let output = data.output.clone();
        let damage = {
            let (renderer, mut framebuffer) = match data.backend.bind() {
                Ok(bound) => bound,
                Err(err) => {
                    warn!(?err, "could not draw");
                    return;
                }
            };
            let elements = render::output_elements(renderer, &mut scene, &output);
            match data.damage.render_output(
                renderer,
                &mut framebuffer,
                age,
                &elements,
                [0.0, 0.0, 0.0, 1.0],
            ) {
                Ok(result) => result.damage.cloned(),
                Err(err) => {
                    warn!(?err, "drawing failed");
                    None
                }
            }
        };
        let full = Rectangle::from_size(size);
        let damage = damage.unwrap_or_else(|| vec![full]);
        if let Err(err) = data.backend.submit(Some(&damage)) {
            warn!(?err, "could not show the frame");
        }
        output
    };
    render::after_frame(state, &output);
    crate::cast::after_draw(state, &output);
    state.space.refresh();
    state.popups.cleanup();
    let _ = state.display_handle.flush_clients();
    // Keep drawing at the window's refresh rate while nested.
    if let Backend::Winit(data) = &mut state.backend {
        data.request_redraw();
    }
}
