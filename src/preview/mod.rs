//! A window that shows a program's objects, and updates when its files change

mod camera;
mod renderer;
mod watcher;

use std::{path::PathBuf, sync::Arc, thread};

use wgpu::{CurrentSurfaceTexture, Instance, InstanceDescriptor, Surface, SurfaceConfiguration};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalPosition,
    event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

use crate::{STACK_SIZE, diagnostic::Style};
use camera::Camera;
use renderer::{Renderer, ShapePipeline};
use watcher::{Model, compile_on_change};

/// How many pixels of smooth scrolling count as one step of a scroll wheel
const PIXELS_PER_STEP: f32 = 50.0;

/// Sent to the window from the thread that compiles
enum Message {
    /// The errors are already formatted
    Compiled(Result<Vec<Model>, String>),
}

/// Opens the window, and returns once it's closed. Must be called from the main thread
pub fn run(path: PathBuf, style: Style) -> Result<(), String> {
    let could_not_open = |style: &Style, e: &dyn std::fmt::Display| {
        style.message(format!("could not open the window: {e}"))
    };
    let event_loop = EventLoop::with_user_event()
        .build()
        .map_err(|e| could_not_open(&style, &e))?;

    let proxy = event_loop.create_proxy();
    let mut app = App {
        title: path.display().to_string(),
        style,
        screen: None,
        models: vec![],
        selected: 0,
        cursor: None,
        dragging: false,
        error: None,
    };
    let style = app.style.clone();
    // Ends along with the program, since nothing waits for it
    thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || {
            compile_on_change(&path, &style, |message| proxy.send_event(message).is_ok());
        })
        .map_err(|e| {
            app.style
                .message(format!("could not start the compiler: {e}"))
        })?;

    event_loop
        .run_app(&mut app)
        .map_err(|e| could_not_open(&app.style, &e))?;
    app.error.map_or(Ok(()), Err)
}

struct App {
    title: String,
    style: Style,
    /// Only exists once there is something to show
    screen: Option<Screen>,
    models: Vec<Model>,
    /// The index of the model that is shown
    selected: usize,
    cursor: Option<PhysicalPosition<f64>>,
    dragging: bool,
    /// Why the window had to close
    error: Option<String>,
}

/// The window, and everything needed to draw to it
struct Screen {
    window: Arc<Window>,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    renderer: Renderer,
    shape: ShapePipeline,
    camera: Camera,
}

impl Screen {
    fn new(event_loop: &ActiveEventLoop, model: &Model) -> Result<Self, String> {
        let window = event_loop
            .create_window(Window::default_attributes())
            .map_err(|e| format!("could not open the window: {e}"))?;
        let window = Arc::new(window);

        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| format!("could not draw to the window: {e}"))?;
        let renderer = Renderer::new(&instance, Some(&surface))?;

        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&renderer.adapter, size.width.max(1), size.height.max(1))
            .ok_or("the GPU can't draw to the window")?;
        // The shader's colors are linear, so prefer a format that converts them
        let formats = surface.get_capabilities(&renderer.adapter).formats;
        if let Some(format) = formats
            .into_iter()
            .find(|format| format.remove_srgb_suffix() != *format)
        {
            config.format = format;
        }
        surface.configure(&renderer.device, &config);

        Ok(Self {
            shape: renderer.compile(&model.sdf, config.format)?,
            camera: Camera::new(&model.bounds),
            window,
            surface,
            config,
            renderer,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        // Minimized windows have no size
        if width > 0 && height > 0 {
            (self.config.width, self.config.height) = (width, height);
            self.surface.configure(&self.renderer.device, &self.config);
            self.window.request_redraw();
        }
    }

    fn draw(&self, model: &Model) {
        let texture = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture)
            | CurrentSurfaceTexture::Suboptimal(texture) => texture,
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.renderer.device, &self.config);
                self.window.request_redraw();
                return;
            }
            CurrentSurfaceTexture::Timeout => {
                self.window.request_redraw();
                return;
            }
            // Drawn again once it's visible
            CurrentSurfaceTexture::Occluded | CurrentSurfaceTexture::Validation => return,
        };
        let SurfaceConfiguration { width, height, .. } = self.config;
        self.renderer.draw(
            &self.shape,
            &self.camera.view(&model.bounds, width, height),
            &texture
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default()),
        );
        self.renderer.present(texture);
    }
}

impl App {
    fn show(&mut self, event_loop: &ActiveEventLoop, models: Vec<Model>) -> Result<(), String> {
        // Keep showing the same object, even if others were added or removed
        let name = self.models.get(self.selected).map(|model| &model.name);
        let same = models.iter().position(|model| Some(&model.name) == name);
        let selected = same.unwrap_or(0);
        let model = &models[selected];

        if let Some(screen) = &mut self.screen {
            screen.shape = screen.renderer.compile(&model.sdf, screen.config.format)?;
            if same.is_none() {
                screen.camera = Camera::new(&model.bounds);
            }
        } else {
            self.screen = Some(Screen::new(event_loop, model)?);
        }
        self.models = models;
        self.selected = selected;
        self.refresh();
        Ok(())
    }

    fn select_next(&mut self) -> Result<(), String> {
        let Some(screen) = &mut self.screen else {
            return Ok(());
        };
        let selected = (self.selected + 1) % self.models.len();
        let model = &self.models[selected];
        screen.shape = screen.renderer.compile(&model.sdf, screen.config.format)?;
        screen.camera = Camera::new(&model.bounds);
        self.selected = selected;
        self.refresh();
        Ok(())
    }

    /// Updates the title, and draws again
    fn refresh(&self) {
        let Some(screen) = &self.screen else { return };
        let mut title = self.title.clone();
        if let Some(name) = &self.models[self.selected].name {
            title = format!("{title} - {name}");
        }
        if self.models.len() > 1 {
            let (number, count) = (self.selected + 1, self.models.len());
            title = format!("{title} ({number}/{count}, Tab for next)");
        }
        screen.window.set_title(&title);
        screen.window.request_redraw();
    }

    fn report(&self, error: &str) {
        eprintln!("{}", self.style.message(error));
    }
}

impl ApplicationHandler<Message> for App {
    /// The window is opened by the first message instead, once it's known that the program compiles
    fn resumed(&mut self, _: &ActiveEventLoop) {}

    fn user_event(&mut self, event_loop: &ActiveEventLoop, Message::Compiled(result): Message) {
        let is_first = self.screen.is_none();
        match result {
            Ok(models) => match self.show(event_loop, models) {
                Ok(()) if is_first => println!("Drag to turn, scroll to zoom. Reloads on save"),
                Ok(()) => println!("Reloaded"),
                Err(e) if is_first => {
                    self.error = Some(self.style.message(e));
                    event_loop.exit();
                }
                Err(e) => self.report(&e),
            },
            Err(e) if is_first => {
                self.error = Some(e);
                event_loop.exit();
            }
            // Keep showing the last version that worked
            Err(e) => eprintln!("{e}"),
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let model = &self.models[self.selected];
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => screen.resize(size.width, size.height),
            WindowEvent::RedrawRequested => screen.draw(model),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.dragging = state == ElementState::Pressed,
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(last) = self.cursor.replace(position)
                    && self.dragging
                {
                    let (dx, dy) = (position.x - last.x, position.y - last.y);
                    screen.camera.orbit(dx as f32, dy as f32);
                    screen.window.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(delta) => delta.y as f32 / PIXELS_PER_STEP,
                };
                screen.camera.zoom(steps, &model.bounds);
                screen.window.request_redraw();
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Named(NamedKey::Tab),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } if self.models.len() > 1 => {
                if let Err(e) = self.select_next() {
                    self.report(&e);
                }
            }
            _ => {}
        }
    }
}
