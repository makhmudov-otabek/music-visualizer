//! Draws the music with the graphics card, into a window or into a picture.

use std::{fs, io::ErrorKind, path::Path};

use super::overlay::Overlay;
use crate::visuals::{Scene, Wave};

/// Bars for each of the two channels. The shaders know this number too.
pub const BARS: usize = 64;
const WAVES: usize = 256;

/// The shaders of the visuals, and their names.
pub const VISUALS: [&str; 3] = ["Halo", "Aurora", "Tunnel"];
const FILES: [&str; 5] = [
    "halo.wgsl",
    "aurora.wgsl",
    "tunnel.wgsl",
    "final.wgsl",
    "common.wgsl",
];

/// The text of all shaders, in the order of `FILES`.
#[derive(Clone, PartialEq)]
pub struct Shaders([String; 5]);

impl Shaders {
    pub fn built_in() -> Self {
        Self(
            [
                include_str!("halo.wgsl"),
                include_str!("aurora.wgsl"),
                include_str!("tunnel.wgsl"),
                include_str!("final.wgsl"),
                include_str!("common.wgsl"),
            ]
            .map(String::from),
        )
    }

    /// Files that aren't in the folder are the built-in ones, because a newer version may
    /// have more of them than the folder.
    pub fn read(folder: &Path) -> Result<Self, String> {
        let mut texts = Self::built_in();
        let mut found = false;
        for (text, file) in texts.0.iter_mut().zip(FILES) {
            let path = folder.join(file);
            match fs::read_to_string(&path) {
                Ok(new) => (*text, found) = (new, true),
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(format!("Can't read {}: {error}", path.display())),
            }
        }
        if found {
            Ok(texts)
        } else {
            let names = FILES.join(", ");
            let folder = folder.display();
            Err(format!("There is none of these files in {folder}: {names}"))
        }
    }
}

/// What the shaders know about the music. It has the same layout as `Music` in
/// common.wgsl.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Music {
    size: [f32; 2],
    time: f32,
    passed: f32,
    pulse: f32,
    since_beat: f32,
    loudness: f32,
    calm: f32,
    /// Low, middle and high notes, and the background.
    colors: [[f32; 4]; 4],
    bars: [f32; 2 * BARS],
    waves: [f32; WAVES],
    /// How far something that moves with the music has come.
    travel: f32,
    /// How visible the cover and the caption are.
    cover: f32,
    caption: f32,
    unused: f32,
}

pub struct Painter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// The format of the window or picture.
    target: wgpu::TextureFormat,
    pipelines: Pipelines,
    group_layout: wgpu::BindGroupLayout,
    music: wgpu::Buffer,
    canvas: Canvas,
    overlay: Overlay,
    wave: Wave,
    time: f32,
    travel: f32,
    beat: u32,
    since_beat: f32,
}

/// One for each visual, and one that brings the result onto the screen.
struct Pipelines {
    visuals: Vec<wgpu::RenderPipeline>,
    last: wgpu::RenderPipeline,
}

/// Two pictures. Each frame is drawn into one of them while looking at the other, which
/// still shows the frame before.
struct Canvas {
    size: [u32; 2],
    views: [wgpu::TextureView; 2],
    /// For looking at each of them.
    groups: [wgpu::BindGroup; 2],
    newest: usize,
}

impl Painter {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target: wgpu::TextureFormat,
        size: [u32; 2],
        shaders: &Shaders,
    ) -> Result<Self, String> {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let music = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("music"),
            size: size_of::<Music>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let overlay = Overlay::new(&device, &queue);
        let layouts = [&group_layout, &overlay.layout];
        Ok(Self {
            pipelines: Pipelines::new(&device, layouts, target, shaders)?,
            overlay,
            canvas: Canvas::new(&device, &group_layout, &music, size),
            device,
            queue,
            target,
            group_layout,
            music,
            wave: Wave::default(),
            time: 0.0,
            travel: 0.0,
            beat: 0,
            since_beat: f32::MAX,
        })
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Uses other shaders from now on. If one has a mistake, nothing changes.
    pub fn change_shaders(&mut self, shaders: &Shaders) -> Result<(), String> {
        self.pipelines = Pipelines::new(
            &self.device,
            [&self.group_layout, &self.overlay.layout],
            self.target,
            shaders,
        )?;
        Ok(())
    }

    pub fn resize(&mut self, size: [u32; 2]) {
        if size != self.canvas.size {
            self.canvas = Canvas::new(&self.device, &self.group_layout, &self.music, size);
        }
    }

    /// Draws one frame. `scene` must have `BARS` bars for each channel.
    pub fn paint(&mut self, scene: &Scene, visual: usize, target: &wgpu::TextureView) {
        let music = self.describe(scene);
        self.queue
            .write_buffer(&self.music, 0, bytemuck::bytes_of(&music));

        let old = self.canvas.newest;
        let new = 1 - old;
        self.canvas.newest = new;
        let mut commands = self.device.create_command_encoder(&Default::default());
        for (pipeline, look_at, draw_into) in [
            (
                &self.pipelines.visuals[visual],
                old,
                &self.canvas.views[new],
            ),
            (&self.pipelines.last, new, target),
        ] {
            let mut pass = commands.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: draw_into,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.canvas.groups[look_at], &[]);
            pass.set_bind_group(1, &self.overlay.group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([commands.finish()]);
    }

    fn describe(&mut self, scene: &Scene) -> Music {
        // After a long break, such as a suspended computer, don't leap.
        let passed = scene.passed.as_secs_f32().min(0.1);
        // Starting over after an hour keeps the numbers exact.
        self.time = (self.time + passed) % 3600.0;
        self.since_beat += passed;
        if self.beat != scene.beat.count {
            self.beat = scene.beat.count;
            self.since_beat = 0.0;
        }
        let mut bars = [0.0; 2 * BARS];
        for (height, bar) in bars.iter_mut().zip(scene.motion.bars()) {
            *height = bar.height;
        }
        let mut waves = [0.0; WAVES];
        waves.copy_from_slice(self.wave.line(scene, WAVES));
        let loudness = bars.iter().sum::<f32>() / bars.len() as f32;
        let calm = f32::from(u8::from(scene.calm));
        let speed = (0.35 + 2.2 * loudness + 1.6 * scene.beat.pulse) * (1.0 - 0.7 * calm);
        // The panels in the tunnel are numbered, so it starts over after many of them.
        self.travel = (self.travel + speed * passed) % 4096.0;
        let [cover, caption] = self.overlay.update(
            &self.device,
            &self.queue,
            scene.song,
            self.canvas.size,
            passed,
        );
        Music {
            size: self.canvas.size.map(|side| side as f32),
            time: self.time,
            passed,
            pulse: scene.beat.pulse,
            since_beat: self.since_beat,
            loudness,
            calm,
            colors: scene.theme.as_light(),
            bars,
            waves,
            travel: self.travel,
            cover,
            caption,
            unused: 0.0,
        }
    }
}

impl Pipelines {
    fn new(
        device: &wgpu::Device,
        layouts: [&wgpu::BindGroupLayout; 2],
        target: wgpu::TextureFormat,
        shaders: &Shaders,
    ) -> Result<Self, String> {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &layouts.map(Some),
            immediate_size: 0,
        });
        let [halo, aurora, tunnel, last, common] = &shaders.0;
        let build = |file: &str, text: &str, target: wgpu::TextureFormat| {
            // Mistakes in shaders are found here, not when this program is built.
            let mistakes = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(file),
                // The shared part comes last, so line numbers in messages are right.
                source: wgpu::ShaderSource::Wgsl(format!("{text}\n{common}").into()),
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(file),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("cover"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("picture"),
                    compilation_options: Default::default(),
                    targets: &[Some(target.into())],
                }),
                multiview_mask: None,
                cache: None,
            });
            match pollster::block_on(mistakes.pop()) {
                Some(mistake) => Err(explain(file, &module, &mistake)),
                None => Ok(pipeline),
            }
        };
        Ok(Self {
            visuals: vec![
                build(FILES[0], halo, Canvas::FORMAT)?,
                build(FILES[1], aurora, Canvas::FORMAT)?,
                build(FILES[2], tunnel, Canvas::FORMAT)?,
            ],
            last: build(FILES[3], last, target)?,
        })
    }
}

/// Says where a mistake in a shader is.
fn explain(file: &str, module: &wgpu::ShaderModule, mistake: &wgpu::Error) -> String {
    let info = pollster::block_on(module.get_compilation_info());
    let messages: Vec<String> = info
        .messages
        .iter()
        .map(|message| {
            let line = message.location.map_or(0, |place| place.line_number);
            format!("{file}, line {line}:\n{}", message.message.trim())
        })
        .collect();
    if messages.is_empty() {
        format!("{file}: {mistake}")
    } else {
        messages.join("\n")
    }
}

impl Canvas {
    /// Can hold light that is much brighter than the screen.
    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        music: &wgpu::Buffer,
        size: [u32; 2],
    ) -> Self {
        let views = [(); 2].map(|()| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("canvas"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: Self::FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            texture.create_view(&Default::default())
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let groups = views.each_ref().map(|view| {
            let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout,
                entries: &[
                    entry(0, music.as_entire_binding()),
                    entry(1, wgpu::BindingResource::TextureView(view)),
                    entry(2, wgpu::BindingResource::Sampler(&sampler)),
                ],
            })
        });
        Self {
            size,
            views,
            groups,
            newest: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{
        analysis::Analyzer,
        beat::Beat,
        motion::Motion,
        signal::{Drums, SAMPLE_RATE},
        song::{Cover, Song},
        theme::{self, Theme},
    };

    const SIZE: [u32; 2] = [320, 200];
    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

    /// Draws without a window. There is none on a computer without a graphics card.
    fn painter() -> Option<Painter> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()));
        let Ok(adapter) = adapter else {
            println!("skipped: no graphics card");
            return None;
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        Some(Painter::new(device, queue, FORMAT, SIZE, &Shaders::built_in()).unwrap())
    }

    /// Draws a frame and returns its red, green, blue and opaque values.
    fn picture(painter: &mut Painter, scene: &Scene, visual: usize) -> Vec<u8> {
        let [width, height] = painter.canvas.size;
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = painter.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        painter.paint(scene, visual, &texture.create_view(&Default::default()));
        // Rows in a buffer have to start at a multiple of 256 bytes.
        let row = (4 * width).next_multiple_of(256);
        let buffer = painter.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut commands = painter.device.create_command_encoder(&Default::default());
        commands.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            size,
        );
        painter.queue.submit([commands.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |result| result.unwrap());
        painter
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let bytes = buffer.get_mapped_range(..).unwrap();
        bytes
            .chunks(row as usize)
            .flat_map(|line| &line[..4 * width as usize])
            .copied()
            .collect()
    }

    /// Made-up music for the painter.
    struct Band {
        sound: Vec<f32>,
        analyzer: Analyzer,
        motion: Motion,
        beat: Beat,
        theme: Theme,
        calm: bool,
        song: Option<Song>,
    }

    impl Band {
        const FRAME: usize = SAMPLE_RATE as usize / 60;

        fn new(sound: impl Iterator<Item = f32>) -> Self {
            Self {
                sound: sound.take(10 * SAMPLE_RATE as usize).collect(),
                analyzer: Analyzer::new(SAMPLE_RATE),
                motion: Motion::default(),
                beat: Beat::default(),
                // Built in, so the result doesn't depend on the desktop.
                theme: theme::for_tests().swap_remove(0),
                calm: false,
                song: None,
            }
        }

        fn scene(&mut self, frame: usize) -> Scene<'_> {
            let sound = &self.sound[frame * Self::FRAME..][..Self::FRAME];
            self.analyzer.hear(sound.iter().copied());
            let silent = sound.iter().all(|sample| *sample == 0.0);
            let strengths = self.analyzer.strengths(BARS);
            let passed = Duration::from_micros(16_667);
            Scene {
                source: "Test",
                song: self.song.as_ref(),
                motion: self.motion.update([&strengths, &strengths], silent, passed),
                sound: [self.analyzer.recent(); 2],
                beat: self.beat,
                theme: &self.theme,
                calm: self.calm,
                passed,
            }
        }
    }

    fn brightness(picture: &[u8]) -> f32 {
        let sum: u32 = picture
            .chunks(4)
            .flat_map(|p| &p[..3])
            .map(|v| u32::from(*v))
            .sum();
        sum as f32 / 255.0 / (picture.len() / 4 * 3) as f32
    }

    #[test]
    fn visuals_glow_with_music_and_rest_in_silence() {
        let Some(mut painter) = painter() else { return };
        for (visual, name) in VISUALS.iter().enumerate() {
            let mut band = Band::new(Drums::new(120.0).map(|frame| frame[0]));
            let loud: Vec<f32> = (0..120)
                .map(|i| brightness(&picture(&mut painter, &band.scene(i), visual)))
                .collect();
            let loudest = loud.iter().fold(0.0_f32, |a, b| a.max(*b));
            assert!((0.03..0.6).contains(&loudest), "{name}: {loudest}");

            let mut band = Band::new(std::iter::repeat(0.0));
            for i in 0..400 {
                let scene = band.scene(i);
                picture(&mut painter, &scene, visual);
            }
            let first = picture(&mut painter, &band.scene(400), visual);
            let quiet = brightness(&first);
            assert!(quiet > 0.001 && quiet < loudest, "{name}: {quiet}");
            assert_ne!(first, picture(&mut painter, &band.scene(401), visual));
        }
    }

    /// A tenth is what the web accessibility guidelines count as a flash.
    #[test]
    fn a_beat_is_not_a_flash() {
        let Some(mut painter) = painter() else { return };
        let themes = theme::for_tests();
        for (theme, (visual, name)) in themes.iter().flat_map(|theme| {
            VISUALS
                .iter()
                .enumerate()
                .map(move |visual| (theme, visual))
        }) {
            let tone = (0..).map(|i| 0.3 * (i as f32 * 0.02).sin() + 0.1 * (i as f32 * 0.3).sin());
            let mut band = Band::new(tone);
            band.theme = theme.clone();
            let mut before = 0.0;
            for i in 0..240 {
                before = brightness(&picture(&mut painter, &band.scene(i), visual));
            }
            (band.beat.pulse, band.beat.count) = (1.0, 1);
            for i in 240..260 {
                let now = brightness(&picture(&mut painter, &band.scene(i), visual));
                assert!(
                    (now - before).abs() < 0.1,
                    "{name}, {}: {before} to {now}",
                    theme.name
                );
                band.beat.pulse *= 0.87;
            }
        }
    }

    #[test]
    fn the_halo_has_the_cover_in_its_middle() {
        let Some(mut painter) = painter() else { return };
        for theme in theme::for_tests() {
            let mut band = Band::new(std::iter::repeat(0.0));
            band.theme = theme;
            let mut middle = |painter: &mut Painter, cover: Option<[u8; 3]>, frames| {
                band.song = Some(Song {
                    title: "Yor-yor".into(),
                    artist: String::new(),
                    cover: cover.map(Cover::plain),
                });
                // The same cover has to stay the same thing.
                let pictures = (0..frames).map(|i| picture(painter, &band.scene(i), 0));
                let last = pictures.last().unwrap();
                let at = 4 * (SIZE[0] * (SIZE[1] / 2) + SIZE[0] / 2) as usize;
                [last[at], last[at + 1], last[at + 2]]
            };
            let without = middle(&mut painter, None, 60);
            // Dark colors must not get lost on a bright background either.
            for color in [[200, 40, 60], [20, 60, 30]] {
                let shown = middle(&mut painter, Some(color), 120);
                let off = (0..3).map(|i| shown[i].abs_diff(color[i])).max();
                assert!(off < Some(20), "{color:?} became {shown:?}");
            }
            let after = middle(&mut painter, None, 120);
            let off = (0..3).map(|i| after[i].abs_diff(without[i])).max();
            assert!(off < Some(20), "{without:?} became {after:?}");
        }
    }

    #[test]
    fn a_folder_may_have_only_some_shaders() {
        let folder = std::env::temp_dir().join(format!("mv-shaders-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert!(Shaders::read(&folder).is_err());
        fs::write(folder.join("halo.wgsl"), "mine").unwrap();
        let shaders = Shaders::read(&folder).unwrap();
        assert_eq!(shaders.0[0], "mine");
        assert_eq!(shaders.0[1..], Shaders::built_in().0[1..]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_mistake_in_a_shader_is_explained_and_changes_nothing() {
        let Some(mut painter) = painter() else { return };
        let mut shaders = Shaders::built_in();
        shaders.0[1] = "@fragment\nfn picture() -> @location(0) vec4f { return oops; }".into();
        let error = painter.change_shaders(&shaders).unwrap_err();
        assert!(
            error.contains("aurora.wgsl, line 2:") && error.contains("oops"),
            "{error}"
        );
        painter.change_shaders(&Shaders::built_in()).unwrap();
        let mut band = Band::new(Drums::new(120.0).map(|frame| frame[0]));
        picture(&mut painter, &band.scene(0), 1);
    }

    #[test]
    fn any_size_is_safe() {
        let Some(mut painter) = painter() else { return };
        let mut band = Band::new(Drums::new(120.0).map(|frame| frame[0]));
        for (i, size) in [[1, 1], [3, 900], [1500, 2], [640, 360]]
            .into_iter()
            .enumerate()
        {
            painter.resize(size);
            for visual in 0..VISUALS.len() {
                let picture = picture(&mut painter, &band.scene(2 * i + visual), visual);
                assert_eq!(picture.len() as u32, 4 * size[0] * size[1]);
            }
        }
    }

    /// Saves pictures to look at: `PICTURES=folder cargo test --features window save`.
    #[test]
    fn save_pictures() {
        let Some(folder) = std::env::var_os("PICTURES") else {
            return;
        };
        let Some(mut painter) = painter() else { return };
        painter.resize([960, 600]);
        let clip = std::env::var_os("CLIP").map(|path| {
            let bytes = fs::read(path).unwrap();
            let samples = bytes.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b));
            samples.collect::<Vec<_>>()
        });
        for (visual, name) in VISUALS.iter().enumerate() {
            for theme in theme::all() {
                let mut band = match &clip {
                    Some(clip) => Band::new(clip.iter().copied()),
                    None => Band::new(Drums::new(120.0).map(|frame| frame[0])),
                };
                band.theme = theme;
                band.song = std::env::var("COVER").ok().map(|path| Song {
                    title: "Quyosh botishi".into(),
                    artist: "Sinov guruhi".into(),
                    #[cfg(target_os = "linux")]
                    cover: crate::cover::read(&path),
                    #[cfg(not(target_os = "linux"))]
                    cover: Some(Cover::plain([path.len() as u8; 3])),
                });
                for i in 0..200 {
                    if i % 30 == 0 {
                        band.beat.count += 1;
                        band.beat.pulse = 1.0;
                    }
                    let picture = picture(&mut painter, &band.scene(i), visual);
                    band.beat.pulse *= 0.87;
                    if [181, 192].contains(&i) {
                        let mut image = b"P6 960 600 255\n".to_vec();
                        image.extend(picture.chunks(4).flat_map(|p| &p[..3]));
                        let file = format!("{name}-{}-{i}.ppm", band.theme.name);
                        fs::write(Path::new(&folder).join(file), image).unwrap();
                    }
                }
            }
        }
    }
}
