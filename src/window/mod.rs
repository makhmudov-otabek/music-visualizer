//! Shows the music in a window of its own.

mod caption;
mod overlay;
mod painter;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use winit::{
    application::ApplicationHandler,
    event::{ElementState, KeyEvent, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    platform::run_on_demand::EventLoopExtRunOnDemand,
    window::{Fullscreen, Window, WindowId},
};

use crate::{
    End,
    player::{Player, REST, REST_CHECK, turn},
};
pub use painter::VISUALS;
use painter::{BARS, Painter, Shaders};

/// How often the title is changed and the shaders are checked.
const NOW_AND_THEN: Duration = Duration::from_millis(500);

/// Opens windows, one after the other.
pub struct Windows {
    /// A program can have only one of them, so it is kept for the next window.
    events: Option<EventLoop<()>>,
    /// A folder to read the shaders from.
    folder: Option<PathBuf>,
}

impl Windows {
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self {
            events: None,
            folder,
        }
    }

    /// Returns when the window is closed. If it was opened from the terminal, closing it
    /// leads back there.
    pub fn show(
        &mut self,
        player: &mut Player,
        visual: &mut usize,
        from_terminal: bool,
    ) -> Result<End, String> {
        let shaders = match &self.folder {
            Some(folder) => Shaders::read(folder)?,
            None => Shaders::built_in(),
        };
        let events = match &mut self.events {
            Some(events) => events,
            none => none.insert(EventLoop::new().map_err(|error| {
                format!(
                    "Can't open a window without a desktop. It still works without --window.\n({error})"
                )
            })?),
        };
        if from_terminal {
            println!("The music is in the window. Press w there to come back.");
        }
        let mut app = App {
            player,
            folder: self.folder.as_deref(),
            shaders,
            screen: None,
            visual,
            show_delay: false,
            next: None,
            checked: Instant::now(),
            closed: if from_terminal {
                End::Switch
            } else {
                End::Quit
            },
            end: End::Quit,
            rounds_left: None,
            problem: None,
        };
        events
            .run_app_on_demand(&mut app)
            .map_err(|error| error.to_string())?;
        app.problem.map_or(Ok(app.end), Err)
    }
}

struct App<'a> {
    player: &'a mut Player,
    folder: Option<&'a Path>,
    shaders: Shaders,
    /// The window opens once the system is ready for it.
    screen: Option<Screen>,
    visual: &'a mut usize,
    show_delay: bool,
    /// When to draw again while nothing plays. Otherwise it is right away.
    next: Option<Instant>,
    checked: Instant,
    /// What closing the window means, and what happened in the end.
    closed: End,
    end: End,
    /// How many times to go through the events before leaving.
    rounds_left: Option<u32>,
    /// Why the window was closed, if not by the user.
    problem: Option<String>,
}

impl ApplicationHandler for App<'_> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        match Screen::open(events, &self.shaders) {
            Ok(screen) => {
                screen.window.request_redraw();
                self.screen = Some(screen);
            }
            Err(problem) => self.fail(problem),
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.finish(self.closed),
            WindowEvent::Resized(size) => {
                if let Some(screen) = &mut self.screen {
                    screen.resize([size.width, size.height]);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.press(&event);
                // Show what changed without a delay.
                self.next = self.next.map(|_| Instant::now());
            }
            WindowEvent::RedrawRequested => {
                if let Err(problem) = self.redraw() {
                    self.fail(problem);
                }
            }
            _ => {}
        }
    }

    /// Runs after all events. While resting, it comes back every few milliseconds.
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let now = Instant::now();
        // Some desktops hear about the end of a window only in the next round.
        if let Some(rounds) = &mut self.rounds_left {
            *rounds -= 1;
            if *rounds == 0 {
                events.exit();
            }
            return events.set_control_flow(ControlFlow::Poll);
        }
        events.set_control_flow(match self.next {
            Some(next) if now < next && self.player.can_rest() => {
                ControlFlow::WaitUntil(next.min(now + REST_CHECK))
            }
            Some(_) => {
                self.next = None;
                if let Some(screen) = &self.screen {
                    screen.window.request_redraw();
                }
                ControlFlow::Wait
            }
            None => ControlFlow::Wait,
        });
    }
}

impl App<'_> {
    /// Closes the window. `about_to_wait` does the rest.
    fn finish(&mut self, end: End) {
        self.end = end;
        self.screen = None;
        self.rounds_left = Some(2);
    }

    fn fail(&mut self, problem: String) {
        self.problem = Some(problem);
        self.finish(End::Quit);
    }

    fn redraw(&mut self) -> Result<(), String> {
        let Some(screen) = &mut self.screen else {
            return Ok(());
        };
        let start = Instant::now();
        if self.checked.elapsed() > NOW_AND_THEN {
            self.checked = Instant::now();
            if let Some(folder) = self.folder {
                // A file may be missing for a moment while an editor saves it.
                if let Ok(shaders) = Shaders::read(folder)
                    && shaders != self.shaders
                {
                    match screen.painter.change_shaders(&shaders) {
                        Ok(()) => eprintln!("Shaders reloaded"),
                        Err(mistake) => eprintln!("{mistake}"),
                    }
                    self.shaders = shaders;
                }
            }
            let delay = self.show_delay.then(|| self.player.delay());
            let scene = self.player.listen(BARS);
            let mut title = String::new();
            if let Some(song) = scene.song {
                title += &format!("{} · ", song.title);
                if !song.artist.is_empty() {
                    title += &format!("{} · ", song.artist);
                }
            }
            title += &format!(
                "{} · {} · {}",
                scene.source, VISUALS[*self.visual], scene.theme.name
            );
            if let Some(tempo) = scene.beat.tempo {
                title += &format!(" · {tempo:.0} BPM");
            }
            if let Some(delay) = delay {
                title += &format!(" · {} ms", delay.as_millis());
            }
            screen.window.set_title(&title);
        }

        // Waits until the screen is ready, so listen after it.
        if let Some(frame) = screen.next_frame()? {
            let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(screen.format),
                ..Default::default()
            });
            let scene = self.player.listen(BARS);
            screen.painter.paint(&scene, *self.visual, &view);
            screen.window.pre_present_notify();
            screen.painter.queue().present(frame);
            self.player.shown();
        } else {
            // The window is hidden. Don't keep asking as fast as possible.
            thread::sleep(Duration::from_millis(20));
        }
        if self.player.can_rest() {
            self.next = Some(start + REST);
        } else {
            self.next = None;
            screen.window.request_redraw();
        }
        Ok(())
    }

    fn press(&mut self, event: &KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }
        match &event.logical_key {
            Key::Named(NamedKey::ArrowLeft) => *self.visual = turn(*self.visual, -1, VISUALS.len()),
            Key::Named(NamedKey::ArrowRight) => *self.visual = turn(*self.visual, 1, VISUALS.len()),
            Key::Named(NamedKey::ArrowUp) => self.player.change_theme(-1),
            Key::Named(NamedKey::ArrowDown) => self.player.change_theme(1),
            Key::Named(NamedKey::Escape) => match &self.screen {
                Some(screen) if screen.window.fullscreen().is_some() => screen.switch_fullscreen(),
                _ => self.finish(self.closed),
            },
            _ if event.repeat => {}
            Key::Named(NamedKey::F11) => self.screen.iter().for_each(Screen::switch_fullscreen),
            Key::Character(key) => match key.as_str() {
                "q" => self.finish(End::Quit),
                "w" => self.finish(End::Switch),
                "c" => self.player.calm = !self.player.calm,
                "d" => self.show_delay = !self.show_delay,
                "f" => self.screen.iter().for_each(Screen::switch_fullscreen),
                _ => {}
            },
            _ => {}
        }
    }
}

/// The window and what is needed to draw into it.
struct Screen {
    window: Arc<Window>,
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// The format in which the painter's light is turned into ordinary colors.
    format: wgpu::TextureFormat,
    painter: Painter,
    /// The biggest width and height the graphics card can draw.
    biggest: u32,
}

impl Screen {
    fn open(events: &ActiveEventLoop, shaders: &Shaders) -> Result<Self, String> {
        let window = Window::default_attributes()
            .with_title("Music Visualizer")
            .with_inner_size(winit::dpi::LogicalSize::new(960, 600));
        // The name that window rules of the desktop can use.
        #[cfg(target_os = "linux")]
        let window = winit::platform::wayland::WindowAttributesExtWayland::with_name(
            window,
            "music-visualizer",
            "",
        );
        let window = events
            .create_window(window)
            .map_err(|error| format!("Can't open a window: {error}"))?;
        let window = Arc::new(window);

        let display = Box::new(events.owned_display_handle());
        let instance = wgpu::Instance::new(
            wgpu::InstanceDescriptor::new_with_display_handle_from_env(display),
        );
        let surface = instance
            .create_surface(window.clone())
            .map_err(|error| format!("Can't draw into the window: {error}"))?;
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions {
            // This is little work for any graphics card, so take the one that needs less
            // power. WGPU_POWER_PREF=high chooses the other one.
            power_preference: wgpu::PowerPreference::from_env()
                .unwrap_or(wgpu::PowerPreference::LowPower),
            compatible_surface: Some(&surface),
            ..Default::default()
        });
        let adapter = pollster::block_on(adapter).map_err(|error| {
            format!("No graphics card found: {error}. It still works without --window.")
        })?;
        let biggest = adapter.limits().max_texture_dimension_2d;
        let device = adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits {
                max_texture_dimension_2d: biggest,
                ..wgpu::Limits::downlevel_defaults()
            },
            ..Default::default()
        });
        let (device, queue) = pollster::block_on(device)
            .map_err(|error| format!("Can't use the graphics card: {error}"))?;

        let size = window.inner_size();
        let size = [size.width, size.height].map(|side| side.clamp(1, biggest));
        let mut config = surface
            .get_default_config(&adapter, size[0], size[1])
            .ok_or("The graphics card can't draw into this window.")?;
        // One new picture each time the screen shows one, and no old ones waiting.
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 1;
        let format = config.format.add_srgb_suffix();
        if format != config.format {
            config.view_formats.push(format);
        }
        surface.configure(&device, &config);
        let painter = Painter::new(device, queue, format, size, shaders)?;
        Ok(Self {
            window,
            instance,
            surface,
            config,
            format,
            painter,
            biggest,
        })
    }

    fn resize(&mut self, size: [u32; 2]) {
        // The size is in real pixels, so it is also right on high-DPI screens. It is zero
        // while the window is hidden on some systems.
        let size = size.map(|side| side.clamp(1, self.biggest));
        [self.config.width, self.config.height] = size;
        self.surface.configure(self.painter.device(), &self.config);
        self.painter.resize(size);
        self.window.request_redraw();
    }

    /// The next picture to draw into, or nothing if this one has to be left out.
    fn next_frame(&mut self) -> Result<Option<wgpu::SurfaceTexture>, String> {
        use wgpu::CurrentSurfaceTexture as Next;
        match self.surface.get_current_texture() {
            Next::Success(frame) | Next::Suboptimal(frame) => return Ok(Some(frame)),
            Next::Timeout | Next::Occluded => {}
            Next::Outdated => self.surface.configure(self.painter.device(), &self.config),
            Next::Lost => {
                self.surface = self
                    .instance
                    .create_surface(self.window.clone())
                    .map_err(|error| format!("Can't draw into the window anymore: {error}"))?;
                self.surface.configure(self.painter.device(), &self.config);
            }
            Next::Validation => return Err("Can't draw into the window anymore.".into()),
        }
        Ok(None)
    }

    fn switch_fullscreen(&self) {
        let full = self.window.fullscreen().is_some();
        self.window
            .set_fullscreen((!full).then_some(Fullscreen::Borderless(None)));
        self.window.set_cursor_visible(full);
    }
}
