//! Janela única da ilha. Desenha no buffer do Windows sem criar um contexto 3D.
use crate::island_app::DynamicIslandApp;
use egui::{ViewportBuilder, ViewportId};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{error::Error, num::NonZeroU32, time::Instant};
use windows::Win32::Foundation::HWND;
use winit::{
    application::ApplicationHandler,
    event::{StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, OwnedDisplayHandle},
    window::{Window, WindowId},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn run(viewport: ViewportBuilder) -> Result<()> {
    let mut app = Desktop {
        viewport,
        window: None,
        result: Ok(()),
    };
    EventLoop::new()?.run_app(&mut app)?;
    app.result
}

struct Desktop {
    viewport: ViewportBuilder,
    window: Option<IslandWindow>,
    result: Result<()>,
}

impl ApplicationHandler for Desktop {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_none() {
            match IslandWindow::new(events, &self.viewport) {
                Ok(window) => self.window = Some(window),
                Err(error) => {
                    self.result = Err(error);
                    events.exit();
                }
            }
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            if let Some(window) = &self.window {
                window.surface.window().request_redraw();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(state) = &mut self.window else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(error) = state.draw(events) {
                    self.result = Err(error);
                    events.exit();
                }
            }
            _ => {
                let window = state.surface.window();
                if state.input.on_window_event(window, &event).repaint {
                    window.request_redraw();
                }
            }
        }
    }
}

struct IslandWindow {
    app: DynamicIslandApp,
    input: egui_winit::State,
    renderer: EguiSoftwareRender,
    surface: softbuffer::Surface<OwnedDisplayHandle, Window>,
}

impl IslandWindow {
    fn new(events: &ActiveEventLoop, viewport: &ViewportBuilder) -> Result<Self> {
        let ctx = egui::Context::default();
        let window = egui_winit::create_window(&ctx, events, viewport)?;
        let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
            return Err("A ilha requer uma janela do Windows".into());
        };
        let input = egui_winit::State::new(
            ctx,
            ViewportId::ROOT,
            events,
            Some(window.scale_factor() as f32),
            window.theme(),
            None,
        );
        let display = softbuffer::Context::new(events.owned_display_handle())?;
        window.request_redraw();
        Ok(Self {
            surface: softbuffer::Surface::new(&display, window)?,
            app: DynamicIslandApp::new(HWND(handle.hwnd.get() as _)),
            input,
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(false),
        })
    }

    fn draw(&mut self, events: &ActiveEventLoop) -> Result<()> {
        events.set_control_flow(ControlFlow::Wait);
        let window = self.surface.window();
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        let ctx = self.input.egui_ctx().clone();
        let mut raw = self.input.take_egui_input(window);
        let info = raw.viewports.entry(ViewportId::ROOT).or_default();
        egui_winit::update_viewport_info(info, &ctx, window, ctx.cumulative_pass_nr() == 0);
        let mut output = ctx.run_ui(raw, |ui| self.app.update(ui));
        self.input
            .handle_platform_output(window, output.platform_output);
        if let Some(viewport) = output.viewport_output.remove(&ViewportId::ROOT) {
            let mut info = egui::ViewportInfo::default();
            egui_winit::process_viewport_commands(
                &ctx,
                &mut info,
                viewport.commands,
                window,
                &mut Vec::new(),
            );
            if info.close_requested() {
                events.exit();
                return Ok(());
            }
            if let Some(deadline) = Instant::now().checked_add(viewport.repaint_delay) {
                events.set_control_flow(ControlFlow::WaitUntil(deadline));
            }
        }

        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        self.surface.resize(w, h)?;
        let mut buffer = self.surface.buffer_mut()?;
        buffer.fill(0);
        let mut pixels = BufferMutRef::new(
            bytemuck::cast_slice_mut(&mut buffer),
            w.get() as usize,
            h.get() as usize,
        );
        self.renderer.render(
            &mut pixels,
            &jobs,
            &output.textures_delta,
            output.pixels_per_point,
        );
        buffer.present()?;
        Ok(())
    }
}
