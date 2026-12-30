//! The label overlay and its colour table. A mask stores eight labels per byte.
//!
//! The labels live in an `R8Uint` 3-D texture, read with `textureLoad` for discrete labels.
//! Class overlays store one byte per voxel. The colours live in a 256 x 1 sRGB texture:
//! texel `k` is the colour of label `k`. It is a texture and not a part of the uniform block
//! because it is written only when the colours change (the uniform block is written for every
//! frame) and because the texture converts the sRGB colours to linear light by itself.
//!
//! When the card has no room for the full texture, the texture is made smaller by a
//! whole factor per axis ([`rvox_core::LabelReduction`] says which label a block takes). The
//! callers still give boxes and labels of the volume; this module reduces them, so it is the
//! one place that knows the factor. (A run that writes the texture itself asks for the factor.)
//!
//! This module holds the GPU objects; the public methods are on
//! [`VolumeRenderer`](crate::VolumeRenderer), and the drawing is in `shader.wgsl`.

use rvox_core::{Dims, Error, LabelReduction, Result, VoxelBox};

/// The largest factor per axis that the label texture is reduced by.
pub const MAX_OVERLAY_FACTOR: u32 = 8;

/// For tests and tours: the label texture is reduced by at least this factor.
pub const OVERLAY_FACTOR_VAR: &str = "RVOX_OVERLAY_FACTOR";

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

/// Write all labels of a volume into a label texture, reduced when the texture is, and say when
/// the card does not take them.
fn write_checked(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    target: &OverlayTexture,
    all: VoxelBox,
    data: &[u8],
    rank: [u8; 256],
) -> Result<()> {
    let reduced;
    let (at, data) = if target.factor == 1 {
        (all, data)
    } else {
        reduced = LabelReduction { factor: target.factor, rank }.apply(all, data);
        (reduced.0, reduced.1.as_slice())
    };
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let val = device.push_error_scope(wgpu::ErrorFilter::Validation);
    write_box(queue, &target.texture, BoxUpload { origin: at.origin, size: at.size }, data, || {
        queue.submit(std::iter::empty());
        let _ = device.poll(wgpu::PollType::Poll);
    });
    let e_val = pollster::block_on(val.pop());
    let e_oom = pollster::block_on(oom.pop());
    match e_oom.or(e_val) {
        Some(e) => Err(texture_error(target.dims.decimated(target.factor), e)),
        None => Ok(()),
    }
}

/// The logical overlay dimensions reduced by `factor`, with eight mask voxels per x texel.
fn storage_dims(dims: Dims, factor: u32, packed: bool) -> Dims {
    let mut size = dims.decimated(factor);
    if packed {
        size.x = size.x.div_ceil(8);
    }
    size
}

/// Plan against a fraction of current headroom, leaving the rest for rendering, GPU
/// classification, driver texture padding, and transfers. Use a fixed cap as well: the
/// adapter's estimate can include shared memory or vary between allocation and first use.
pub(crate) fn preview_budget(free: Option<u64>, packed: bool) -> u64 {
    let cap = if packed { 4 << 30 } else { 1 << 30 };
    free.map_or(256 << 20, |bytes| (bytes / 4).min(cap))
}

fn preview_plan(dims: Dims, min_factor: u32, limit: u32, packed: bool, budget: u64) -> Option<(u32, bool)> {
    let fitting_dims = (min_factor..=MAX_OVERLAY_FACTOR).find(|&factor| storage_dims(dims, factor, packed).max_dim() <= limit)?;
    let fitting_budget = (fitting_dims..=MAX_OVERLAY_FACTOR).find(|&factor| {
        let size = storage_dims(dims, factor, packed);
        let slice_bytes = u64::from(size.x) * u64::from(size.y);
        slice_bytes.checked_mul(u64::from(size.z)).is_some_and(|bytes| bytes <= budget)
    })?;
    Some((fitting_budget, fitting_budget > fitting_dims))
}

/// The label texture of an overlay. A copy of this value keeps the texture alive, so that a
/// thread can go on filling it while the renderer shows another overlay.
#[derive(Clone, Debug)]
pub struct OverlayTexture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// The size of the volume that the labels belong to.
    dims: Dims,
    /// Voxels of the volume per logical overlay voxel, on each axis.
    factor: u32,
    packed: bool,
    budget_limited: bool,
}

impl OverlayTexture {
    /// `R8Uint` with the usage `COPY_DST`. Dense class overlays have one label per
    /// block of [`factor`](Self::factor) voxels per axis.
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// The size of the volume that the labels belong to.
    pub fn dims(&self) -> Dims {
        self.dims
    }

    /// Voxels of the volume per logical overlay voxel, on each axis. 1 means full resolution.
    pub fn factor(&self) -> u32 {
        self.factor
    }

    /// Dimensions of the stored texels. Binary masks pack eight voxels along x into each texel.
    pub fn storage_dims(&self) -> Dims {
        storage_dims(self.dims, self.factor, self.packed)
    }

    /// The preview budget required a higher factor than the texture size and minimum factor.
    pub fn budget_limited(&self) -> bool {
        self.budget_limited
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
    /// Which label a block of a reduced texture takes; the factor comes from the texture.
    rank: [u8; 256],
    /// The smallest factor that is tried.
    min_factor: u32,
}

/// The factor that [`OVERLAY_FACTOR_VAR`] asks for.
fn forced_factor() -> u32 {
    let asked = std::env::var(OVERLAY_FACTOR_VAR).ok().and_then(|v| v.trim().parse::<u32>().ok());
    asked.map_or(1, |f| f.clamp(1, MAX_OVERLAY_FACTOR))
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
            rank: LabelReduction::new(1).rank,
            min_factor: forced_factor(),
        }
    }

    pub(crate) fn set_min_factor(&mut self, factor: u32) {
        // The variable of the tests goes before a setting of the user.
        self.min_factor = factor.clamp(1, MAX_OVERLAY_FACTOR).max(forced_factor());
    }

    pub(crate) fn set_rank(&mut self, rank: [u8; 256]) {
        self.rank = rank;
    }

    /// How labels are reduced for the texture that there is (factor 1 without one).
    pub(crate) fn reduction(&self) -> LabelReduction {
        LabelReduction { factor: self.labels.as_ref().map_or(1, |l| l.factor), rank: self.rank }
    }

    /// Make a zeroed label texture with the smallest usable reduction factor.
    fn create(&self, device: &wgpu::Device, dims: Dims, packed: bool, budget: u64) -> Result<OverlayTexture> {
        if dims.as_array().contains(&0) {
            return Err(Error::invalid("the overlay needs at least one voxel per axis"));
        }
        let limit = device.limits().max_texture_dimension_3d;
        let Some((min_factor, budget_limited)) = preview_plan(dims, self.min_factor, limit, packed, budget) else {
            return Err(Error::Gpu(format!(
                "the overlay needs to fit {limit} texels per axis and {budget} bytes at a reduction factor of up to {MAX_OVERLAY_FACTOR}"
            )));
        };
        let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let mut first = None;
        for factor in min_factor..=MAX_OVERLAY_FACTOR {
            let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
            let val = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let size = storage_dims(dims, factor, packed);
            let texture = label_texture(device, size.as_array(), usage);
            let e_val = pollster::block_on(val.pop());
            let e_oom = pollster::block_on(oom.pop());
            match e_oom.or(e_val) {
                None => {
                    if let Some(e) = first {
                        log::warn!("{e}; the colours of the 3-D view are reduced by {factor} per axis");
                    }
                    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                    return Ok(OverlayTexture { texture, view, dims, factor, packed, budget_limited });
                }
                Some(e) => {
                    first.get_or_insert_with(|| texture_error(size, e));
                }
            }
        }
        Err(first.unwrap_or_else(|| Error::Gpu("no overlay texture was tried".into())))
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

    pub(crate) fn packed(&self) -> bool {
        self.labels.as_ref().is_some_and(|l| l.packed)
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
        let all = VoxelBox::of_dims(dims);
        box_upload(dims, all, data.len())?;
        // A texture of the right size is used again: no new memory, no new bind group.
        let old = self.labels.as_ref().filter(|l| !l.packed && l.dims == dims && l.factor >= self.min_factor).cloned();
        let new = old.is_none();
        let target = match old {
            Some(t) => t,
            None => self.create(device, dims, false, u64::MAX)?,
        };
        if let Err(e) = write_checked(device, queue, &target, all, data, self.rank) {
            if !new {
                self.labels = None; // partly written
            }
            return Err(e);
        }
        if new {
            self.labels = Some(target);
        }
        Ok(new)
    }

    /// Make a label texture of `dims` with no labels in it (all 0), to be filled box by box.
    /// Nothing is sent: wgpu clears a new texture on the graphics card. After an error the old
    /// labels stay.
    pub(crate) fn make_empty(&mut self, device: &wgpu::Device, dims: Dims, packed: bool, budget: u64) -> Result<()> {
        self.labels = Some(self.create(device, dims, packed, budget)?);
        Ok(())
    }

    /// Replace the labels of one box of the volume. On a reduced texture the box must be made
    /// of whole blocks ([`LabelReduction::whole_blocks`]).
    pub(crate) fn update_labels(&mut self, queue: &wgpu::Queue, at: VoxelBox, data: &[u8]) -> Result<()> {
        let reduction = self.reduction();
        let Some(l) = &self.labels else {
            return Err(Error::invalid("there is no overlay to change; set the whole overlay first"));
        };
        if l.packed {
            return Err(Error::invalid("a packed mask needs packed texel bytes"));
        }
        box_upload(l.dims, at, data.len())?;
        if reduction.whole_blocks(at, l.dims.as_array()) != at {
            return Err(Error::invalid(format!(
                "the box {at:?} is not made of whole blocks of the overlay, which is reduced by {}",
                l.factor
            )));
        }
        if reduction.factor == 1 {
            write_box(queue, &l.texture, BoxUpload { origin: at.origin, size: at.size }, data, || {
                queue.submit(std::iter::empty());
            });
            return Ok(());
        }
        let (out, data) = reduction.apply(at, data);
        self.write_reduced(queue, out, &data)
    }

    /// Replace a box in texture coordinates with its stored texels.
    pub(crate) fn write_reduced(&mut self, queue: &wgpu::Queue, at: VoxelBox, data: &[u8]) -> Result<()> {
        let Some(l) = &self.labels else {
            return Err(Error::invalid("there is no overlay to change; set the whole overlay first"));
        };
        let b = box_upload(l.storage_dims(), at, data.len())?;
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
    fn preview_fits_texture_limits_and_memory_before_allocation() {
        let dims = Dims::new(2049, 2047, 2045);
        let free = Some(8 << 30);
        assert_eq!(preview_budget(free, false), 1 << 30);
        assert_eq!(preview_budget(free, true), 2 << 30);
        assert_eq!(preview_budget(None, false), 256 << 20);
        assert_eq!(preview_budget(Some(3), false), 0);

        assert_eq!(preview_plan(dims, 1, 4096, false, preview_budget(free, false)), Some((2, true)));
        assert_eq!(preview_plan(dims, 1, 2048, true, preview_budget(free, true)), Some((1, false)));
        assert_eq!(preview_plan(dims, 1, 1024, false, preview_budget(free, false)), Some((3, false)));
        assert_eq!(preview_plan(dims, 4, 4096, true, preview_budget(free, true)), Some((4, false)));
        assert_eq!(preview_plan(dims, 1, 4096, false, 1), None);

        let large_scan = Dims::new(3712, 3712, 2511);
        let reported = Some(9 << 30);
        assert_eq!(preview_plan(large_scan, 1, 4096, false, preview_budget(reported, false)), Some((4, true)));
        assert_eq!(preview_plan(large_scan, 1, 4096, true, preview_budget(reported, true)), Some((2, true)));
        assert_eq!(preview_plan(large_scan, 1, 4096, false, preview_budget(None, false)), Some((6, true)));
        assert_eq!(preview_plan(large_scan, 1, 4096, true, preview_budget(None, true)), Some((3, true)));
    }

    #[test]
    fn packed_rows_round_up_after_spatial_reduction() {
        let dims = Dims::new(129, 9, 7);
        assert_eq!(storage_dims(dims, 1, true), Dims::new(17, 9, 7));
        assert_eq!(storage_dims(dims, 2, true), Dims::new(9, 5, 4));
        assert_eq!(storage_dims(dims, 2, false), Dims::new(65, 5, 4));
    }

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
