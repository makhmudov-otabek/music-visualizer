//! What is known about the song, for the shaders: its cover and its title.

use std::sync::Arc;

use super::caption::{Caption, Order, Writer};
use crate::song::{Cover, Song};

/// The binding numbers in common.wgsl.
const COVER: u32 = 0;
const CAPTION: u32 = 1;

pub struct Overlay {
    pub layout: wgpu::BindGroupLayout,
    pub group: wgpu::BindGroup,
    views: [wgpu::TextureView; 2],
    cover: Fade<Cover>,
    caption: Fade<Caption>,
    writer: Option<Writer>,
    /// The last order that was given to the writer, and the last one it finished.
    order: Option<Order>,
    written: Option<(Order, Arc<Caption>)>,
}

impl Overlay {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("song"),
            entries: &[entry(COVER), entry(CAPTION)],
        });
        let views = [(); 2].map(|()| upload(device, queue, [1, 1], &[0; 4]));
        Self {
            group: group(device, &layout, &views),
            layout,
            views,
            cover: Fade::default(),
            caption: Fade::default(),
            writer: None,
            order: None,
            written: None,
        }
    }

    /// Returns how visible the cover and the caption are, from 0 to 1. `size` is the one
    /// of the window.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        song: Option<&Song>,
        size: [u32; 2],
        passed: f32,
    ) -> [f32; 2] {
        let cover = song.and_then(|song| song.cover.as_ref());
        let new_cover = self.cover.follow(cover, passed);
        let caption = song.and_then(|song| self.caption_of(song, size));
        let new_caption = self.caption.follow(caption.as_ref(), passed);
        if new_cover && let Some(cover) = &self.cover.shown {
            let size = [Cover::SIDE; 2];
            self.views[COVER as usize] = upload(device, queue, size, &cover.picture);
        }
        if new_caption && let Some(caption) = &self.caption.shown {
            self.views[CAPTION as usize] = upload(device, queue, caption.size, &caption.pixels);
        }
        if new_cover || new_caption {
            self.group = group(device, &self.layout, &self.views);
        }
        [self.cover.part, self.caption.part]
    }

    /// The caption, once it is written.
    fn caption_of(&mut self, song: &Song, [width, height]: [u32; 2]) -> Option<Arc<Caption>> {
        let order = Order {
            title: song.title.clone(),
            artist: song.artist.clone(),
            width: width * 4 / 5,
            height: (width.min(height) / 28).clamp(12, 60),
        };
        if self.writer.is_none() {
            self.writer = Writer::start();
        }
        let writer = self.writer.as_ref()?;
        if self.order.as_ref() != Some(&order) {
            let _ = writer.orders.send(order.clone());
            self.order = Some(order.clone());
        }
        if let Some(written) = writer.done.try_iter().last() {
            self.written = Some(written);
        }
        // While only the size changes, the old one is good enough.
        let (written, caption) = self.written.as_ref()?;
        let same = written.title == order.title && written.artist == order.artist;
        same.then(|| caption.clone())
    }
}

/// Shows one thing after the other, with a fade in between.
struct Fade<T> {
    shown: Option<Arc<T>>,
    /// How visible it is.
    part: f32,
}

impl<T> Default for Fade<T> {
    fn default() -> Self {
        Self {
            shown: None,
            part: 0.0,
        }
    }
}

impl<T> Fade<T> {
    /// Seconds to fade in or out.
    const TAKES: f32 = 0.6;

    /// Returns true when something else is shown now, which is invisible at first.
    fn follow(&mut self, wanted: Option<&Arc<T>>, passed: f32) -> bool {
        let step = passed / Self::TAKES;
        let same = match (&self.shown, wanted) {
            (Some(shown), Some(wanted)) => Arc::ptr_eq(shown, wanted),
            (None, None) => return false,
            _ => false,
        };
        if same {
            self.part = (self.part + step).min(1.0);
            return false;
        }
        self.part = (self.part - step).max(0.0);
        if self.part > 0.0 {
            return false;
        }
        self.shown = wanted.cloned();
        true
    }
}

/// Brings a picture to the graphics card.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    [width, height]: [u32; 2],
    pixels: &[u8],
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("song"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(4 * width),
        rows_per_image: None,
    };
    queue.write_texture(texture.as_image_copy(), pixels, layout, size);
    texture.create_view(&Default::default())
}

fn group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    views: &[wgpu::TextureView; 2],
) -> wgpu::BindGroup {
    let entry = |binding| wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(&views[binding as usize]),
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("song"),
        layout,
        entries: &[entry(COVER), entry(CAPTION)],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_out_before_the_next_one_fades_in() {
        let (first, second) = (Arc::new(1), Arc::new(2));
        let mut fade = Fade::default();
        assert!(!fade.follow(None, 0.1));
        assert!(fade.follow(Some(&first), 0.1));
        assert_eq!(fade.part, 0.0);
        fade.follow(Some(&first), 10.0);
        assert_eq!(fade.part, 1.0);
        assert!(!fade.follow(Some(&second), 0.3));
        assert!(fade.shown == Some(first) && (0.1..0.9).contains(&fade.part));
        assert!(fade.follow(Some(&second), 0.4));
        assert!(fade.shown == Some(second) && fade.part == 0.0);
        assert!(fade.follow(None, 0.1));
    }
}
