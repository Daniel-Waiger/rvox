//! The label overlay: a second volume with one byte per voxel and a small colour table.
//!
//! The labels live in an `R8Uint` 3-D texture (one byte per voxel, read with `textureLoad`, so
//! two labels are never blended into a third one). The colours live in a 256 x 1 sRGB texture:
//! texel `k` is the colour of label `k`. It is a texture and not a part of the uniform block
//! because it is written only when the colours change (the uniform block is written for every
//! frame) and because the texture converts the sRGB colours to linear light by itself.
//!
//! This module holds the GPU objects; the public methods are on
//! [`VolumeRenderer`](crate::VolumeRenderer), and the drawing is in `shader.wgsl`.

use rvox_core::{Dims, Error, Result, VoxelBox};

/// The colours of the overlay labels.
///
/// The default has no colours, so nothing is drawn until colours are set.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayStyle {
    /// Entry `k - 1` is the straight-alpha sRGB colour of label `k` (255 entries at most; more
    /// are not used). A label without an entry, or with alpha 0, is not drawn.
    pub colors: Vec<[u8; 4]>,
    /// Opacity over all labels, 0..=1 (not a number counts as 0).
    pub opacity: f32,
    /// False hides the overlay and keeps it in the GPU memory.
    pub enabled: bool,
    /// True: draw only the voxels whose label is drawn. All other voxels (label 0, and labels
    /// without a colour) are left out of the picture, as if they were air.
    pub labelled_only: bool,
}

impl Default for OverlayStyle {
    fn default() -> Self {
        Self { colors: Vec::new(), opacity: 1.0, enabled: true, labelled_only: false }
    }
}

/// Entries of the colour table: one for each value of a byte. Entry 0 is "no label".
const TABLE_LEN: usize = 256;

type ColorTable = [[u8; 4]; TABLE_LEN];

/// The texels of the colour table: texel `k` is `colors[k - 1]`; texel 0 and the texels without a
/// colour are transparent black, which the shader does not draw.
fn color_table(colors: &[[u8; 4]]) -> ColorTable {
    let mut table = [[0u8; 4]; TABLE_LEN];
    for (texel, color) in table.iter_mut().skip(1).zip(colors) {
        *texel = *color;
    }
    table
}

/// Where and how the bytes of a box of labels go into the texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BoxUpload {
    origin: [u32; 3],
    size: [u32; 3],
}

/// Check that the box `at` is inside a volume of `dims` and that `len` bytes fill it.
///
/// The bytes of the box are in the volume layout of the box itself (x fastest): one row is
/// `size.x` bytes, one slice is `size.x * size.y` bytes.
fn box_upload(dims: Dims, at: VoxelBox, len: usize) -> Result<BoxUpload> {
    let d = dims.as_array();
    let inside = (0..3).all(|a| at.origin[a].checked_add(at.size[a]).is_some_and(|end| end <= d[a]));
    if !inside {
        return Err(Error::invalid(format!(
            "overlay box at {:?} with size {:?} is not inside the volume of {}x{}x{} voxels",
            at.origin, at.size, d[0], d[1], d[2]
        )));
    }
    if len != at.voxels() {
        return Err(Error::invalid(format!("overlay box of {} voxels was given {len} label bytes", at.voxels())));
    }
    Ok(BoxUpload { origin: at.origin, size: at.size })
}

/// Write the labels of a box in slabs of at most about `SLAB_BYTES`, and call `after_slab` after
/// each one (to hand the slab to the GPU before the next one is staged).
fn write_box(queue: &wgpu::Queue, texture: &wgpu::Texture, b: BoxUpload, labels: &[u8], mut after_slab: impl FnMut()) {
    if b.size.contains(&0) {
        return;
    }
    let [nx, ny, nz] = b.size;
    let slice = nx as usize * ny as usize;
    let slab = (crate::renderer::SLAB_BYTES / slice).clamp(1, nz as usize);
    for (i, data) in labels.chunks(slab * slice).enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: b.origin[0], y: b.origin[1], z: b.origin[2] + (i * slab) as u32 },
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(nx), rows_per_image: Some(ny) },
            wgpu::Extent3d { width: nx, height: ny, depth_or_array_layers: (data.len() / slice) as u32 },
        );
        after_slab();
    }
}

/// The label texture of an overlay. A copy of this value keeps the texture alive, so that a
/// thread can go on filling it while the renderer shows another overlay.
#[derive(Clone, Debug)]
pub struct OverlayTexture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    dims: Dims,
}

impl OverlayTexture {
    /// `R8Uint`, one label per voxel, with the usage `COPY_DST`.
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }
}

fn label_texture(device: &wgpu::Device, dims: [u32; 3], usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rvox overlay labels"),
        size: wgpu::Extent3d { width: dims[0], height: dims[1], depth_or_array_layers: dims[2] },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::R8Uint,
        usage,
        view_formats: &[],
    })
}

/// An overlay texture must have a voxel on each axis and fit into a 3-D texture of the card.
fn check_size(device: &wgpu::Device, dims: Dims) -> Result<()> {
    let limit = device.limits().max_texture_dimension_3d;
    if dims.voxels() == 0 || dims.max_dim() > limit {
        return Err(Error::Gpu(format!(
            "cannot make an overlay of {}x{}x{} voxels: this GPU supports 1 to {limit} voxels per axis",
            dims.x, dims.y, dims.z
        )));
    }
    Ok(())
}

fn texture_error(dims: Dims, e: wgpu::Error) -> Error {
    Error::Gpu(format!(
        "could not make the overlay texture of {}x{}x{} voxels ({} MB): {e}",
        dims.x,
        dims.y,
        dims.z,
        dims.voxels() >> 20
    ))
}

/// The overlay part of the renderer.
pub(crate) struct Overlay {
    labels: Option<OverlayTexture>,
    /// 1x1x1 texture with label 0, bound while there is no overlay.
    empty_view: wgpu::TextureView,
    table_texture: wgpu::Texture,
    table_view: wgpu::TextureView,
    /// A copy of what is in `table_texture`.
    table: ColorTable,
    opacity: f32,
    enabled: bool,
    labelled_only: bool,
}

impl Overlay {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        // wgpu fills new textures with zeros: label 0, and a table of transparent colours.
        let empty = label_texture(device, [1; 3], wgpu::TextureUsages::TEXTURE_BINDING);
        let table_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rvox overlay colours"),
            size: wgpu::Extent3d { width: TABLE_LEN as u32, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        Self {
            labels: None,
            empty_view: empty.create_view(&wgpu::TextureViewDescriptor::default()),
            table_view: table_texture.create_view(&wgpu::TextureViewDescriptor::default()),
            table_texture,
            table: [[0; 4]; TABLE_LEN],
            opacity: 1.0,
            enabled: true,
            labelled_only: false,
        }
    }

    pub(crate) fn has_labels(&self) -> bool {
        self.labels.is_some()
    }

    /// Forget the labels if they do not have the size `dims`. True when they were dropped.
    pub(crate) fn keep_only(&mut self, dims: Dims) -> bool {
        let drop = self.labels.as_ref().is_some_and(|l| l.dims != dims);
        if drop {
            self.labels = None;
        }
        drop
    }

    pub(crate) fn labels(&self) -> Option<&OverlayTexture> {
        self.labels.as_ref()
    }

    pub(crate) fn use_labels(&mut self, labels: OverlayTexture) {
        self.labels = Some(labels);
    }

    /// Forget the labels and free their texture.
    pub(crate) fn clear(&mut self) {
        self.labels = None;
    }

    /// True when a picture has to show the overlay: there are labels, they are switched on, and
    /// at least one of them can be seen, or the voxels without a drawn label are left out.
    pub(crate) fn visible(&self) -> bool {
        let coloured = self.opacity > 0.0 && self.table.iter().any(|c| c[3] > 0);
        self.labels.is_some() && self.enabled && (coloured || self.labelled_only)
    }

    pub(crate) fn labelled_only(&self) -> bool {
        self.labelled_only
    }

    pub(crate) fn opacity(&self) -> f32 {
        self.opacity
    }

    /// The label texture and the colour table for the bind group.
    pub(crate) fn views(&self) -> (&wgpu::TextureView, &wgpu::TextureView) {
        (self.labels.as_ref().map_or(&self.empty_view, |l| &l.view), &self.table_view)
    }

    /// Set all labels of a volume of `dims` voxels. True when the texture is a new one (the bind
    /// group must then be made again). After an error there are no labels or the old ones.
    pub(crate) fn set_labels(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, dims: Dims, data: &[u8]) -> Result<bool> {
        let all = box_upload(dims, VoxelBox::of_dims(dims), data.len())?;
        check_size(device, dims)?;
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let val = device.push_error_scope(wgpu::ErrorFilter::Validation);
        // A texture of the right size is used again: no new memory, no new bind group.
        let old = self.labels.as_ref().filter(|l| l.dims == dims).map(|l| l.texture.clone());
        let new = old.is_none();
        let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let texture = old.unwrap_or_else(|| label_texture(device, dims.as_array(), usage));
        write_box(queue, &texture, all, data, || {
            queue.submit(std::iter::empty());
            let _ = device.poll(wgpu::PollType::Poll);
        });
        let e_val = pollster::block_on(val.pop());
        let e_oom = pollster::block_on(oom.pop());
        if let Some(e) = e_oom.or(e_val) {
            if !new {
                self.labels = None; // partly written
            }
            return Err(texture_error(dims, e));
        }
        if new {
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            self.labels = Some(OverlayTexture { texture, view, dims });
        }
        Ok(new)
    }

    /// Make a label texture of `dims` with no labels in it (all 0), to be filled box by box.
    /// Nothing is sent: wgpu clears a new texture on the graphics card. After an error the old
    /// labels stay.
    pub(crate) fn make_empty(&mut self, device: &wgpu::Device, dims: Dims) -> Result<()> {
        check_size(device, dims)?;
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let val = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let texture = label_texture(device, dims.as_array(), usage);
        let e_val = pollster::block_on(val.pop());
        let e_oom = pollster::block_on(oom.pop());
        if let Some(e) = e_oom.or(e_val) {
            return Err(texture_error(dims, e));
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.labels = Some(OverlayTexture { texture, view, dims });
        Ok(())
    }

    /// Replace the labels of one box.
    pub(crate) fn update_labels(&mut self, queue: &wgpu::Queue, at: VoxelBox, data: &[u8]) -> Result<()> {
        let Some(l) = &self.labels else {
            return Err(Error::invalid("there is no overlay to change; set the whole overlay first"));
        };
        let b = box_upload(l.dims, at, data.len())?;
        write_box(queue, &l.texture, b, data, || {
            queue.submit(std::iter::empty());
        });
        Ok(())
    }

    pub(crate) fn set_style(&mut self, queue: &wgpu::Queue, style: &OverlayStyle) {
        self.enabled = style.enabled;
        self.labelled_only = style.labelled_only;
        self.opacity = if style.opacity.is_finite() { style.opacity.clamp(0.0, 1.0) } else { 0.0 };
        let table = color_table(&style.colors);
        if table == self.table {
            return;
        }
        self.table = table;
        queue.write_texture(
            self.table_texture.as_image_copy(),
            bytemuck::cast_slice(&self.table),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(TABLE_LEN as u32 * 4), rows_per_image: Some(1) },
            wgpu::Extent3d { width: TABLE_LEN as u32, height: 1, depth_or_array_layers: 1 },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_table_has_label_k_at_texel_k() {
        let t = color_table(&[[1, 2, 3, 4], [5, 6, 7, 8]]);
        assert_eq!(t[0], [0; 4], "0 is no label");
        assert_eq!((t[1], t[2]), ([1, 2, 3, 4], [5, 6, 7, 8]));
        assert!(t[3..].iter().all(|c| *c == [0; 4]));
        let bytes: &[u8] = bytemuck::cast_slice(&t);
        assert_eq!(bytes.len(), 1024);
        assert_eq!(bytes[..12], [0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(color_table(&[]), [[0; 4]; TABLE_LEN]);
        // More than 255 colours: the table has no room for them, label 255 is the last one.
        let many: Vec<[u8; 4]> = (0..300).map(|i| [(i % 251) as u8, 0, 0, 255]).collect();
        let t = color_table(&many);
        assert_eq!((t[0], t[255]), ([0; 4], many[254]));
    }

    #[test]
    fn box_upload_checks_the_box_and_the_length() {
        let d = Dims::new(8, 6, 4);
        let b = box_upload(d, VoxelBox::new([1, 2, 3], [4, 3, 1]), 12).unwrap();
        assert_eq!(b, BoxUpload { origin: [1, 2, 3], size: [4, 3, 1] });
        assert_eq!(box_upload(d, VoxelBox::of_dims(d), 192).unwrap().size, [8, 6, 4]);
        // An empty box has no bytes.
        assert!(box_upload(d, VoxelBox::new([8, 6, 4], [0, 0, 0]), 0).is_ok());
        for at in [
            VoxelBox::new([5, 0, 0], [4, 1, 1]),
            VoxelBox::new([0, 6, 0], [1, 1, 1]),
            VoxelBox::new([0, 0, 2], [1, 1, 3]),
            VoxelBox::new([u32::MAX, 0, 0], [2, 1, 1]),
        ] {
            let e = box_upload(d, at, at.voxels()).unwrap_err();
            assert!(matches!(e, Error::Invalid(_)), "{at:?}: {e}");
        }
        for len in [11, 13, 0] {
            assert!(box_upload(d, VoxelBox::new([0, 0, 0], [4, 3, 1]), len).is_err(), "{len}");
        }
    }
}
