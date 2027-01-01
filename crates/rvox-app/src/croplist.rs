//! The crop regions of the loaded dataset: the list, the selected region, undo, and the regions
//! that were put aside when another dataset was opened. GUI-free.

use crate::crophandles::{depth_of_box, shortest_edge};
use rvox_core::glam::DVec3;
use rvox_core::{ClipBox, CropRegion, CropShape, Volume};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Changes that can be taken back.
const UNDO_STEPS: usize = 50;

/// What the 3-D picture shows of the voxels outside of the selected region.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CropLook {
    #[default]
    All,
    Dim,
    Inside,
}

type Snapshot = (Vec<CropRegion>, Option<usize>);

pub struct CropList {
    regions: Vec<CropRegion>,
    selected: Option<usize>,
    /// Draw the regions and their handles.
    pub show: bool,
    pub look: CropLook,
    /// The side handles of a cylinder keep the two diameters equal.
    pub circular: bool,
    undo: Vec<Snapshot>,
    /// The field that made the last change: more changes of it belong to the same undo step.
    field: Option<&'static str>,
    /// Corner of the loaded volume in the scan, in micrometres: not 0 when only a region of
    /// interest was loaded.
    corner_um: DVec3,
    /// Regions of datasets that were open before, measured from the corner of the scan.
    aside: Vec<(Option<PathBuf>, Vec<CropRegion>)>,
}

impl Default for CropList {
    fn default() -> Self {
        Self { regions: Vec::new(), selected: None, show: true, look: CropLook::All, circular: true, undo: Vec::new(), field: None, corner_um: DVec3::ZERO, aside: Vec::new() }
    }
}

impl CropList {
    pub fn regions(&self) -> &[CropRegion] {
        &self.regions
    }
    pub fn selected_index(&self) -> Option<usize> {
        self.selected.filter(|i| *i < self.regions.len())
    }
    pub fn selected(&self) -> Option<&CropRegion> {
        self.regions.get(self.selected?)
    }
    pub fn select(&mut self, i: usize) {
        if i < self.regions.len() {
            self.selected = Some(i);
            self.field = None;
        }
    }

    /// Remember the list as it is, before a change.
    fn remember(&mut self) {
        if self.undo.len() >= UNDO_STEPS {
            self.undo.remove(0);
        }
        self.undo.push((self.regions.clone(), self.selected));
        self.field = None;
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn undo(&mut self) {
        if let Some((regions, selected)) = self.undo.pop() {
            (self.regions, self.selected, self.field) = (regions, selected, None);
        }
    }

    /// The first free name "Region 1", "Region 2" and so on.
    pub fn next_name(&self) -> String {
        (1..).map(|n| format!("Region {n}")).find(|n| self.regions.iter().all(|r| r.name != *n)).unwrap_or_default()
    }
    /// Add a region and select it.
    pub fn add(&mut self, region: CropRegion) {
        self.remember();
        self.regions.push(region);
        self.selected = Some(self.regions.len() - 1);
        self.show = true;
    }
    pub fn remove_selected(&mut self) {
        if let Some(i) = self.selected_index() {
            self.remember();
            self.regions.remove(i);
            self.selected = (!self.regions.is_empty()).then(|| i.min(self.regions.len() - 1));
        }
    }

    /// Change the selected region. Changes of one `field` that follow each other are one undo step
    /// until [`CropList::end_field`]. A region that cannot be used is not taken.
    pub fn change(&mut self, field: &'static str, region: CropRegion) {
        let Some(i) = self.selected_index() else { return };
        if self.regions[i] == region || !region.is_valid(0.0) {
            return;
        }
        if self.field != Some(field) {
            self.remember();
            self.field = Some(field);
        }
        self.regions[i] = region;
    }
    /// The user let go of a control: the next change is a new undo step.
    pub fn end_field(&mut self) {
        self.field = None;
    }

    /// The dataset changes from `from` to `to`: its regions are put aside, and those of the new
    /// dataset come back.
    pub fn switch_dataset(&mut self, from: Option<PathBuf>, to: Option<PathBuf>) {
        if from == to {
            return;
        }
        let old = self.from_scan_corner();
        self.aside.retain(|(p, _)| *p != from);
        if !old.is_empty() {
            self.aside.push((from, old));
        }
        let back = self.aside.iter().position(|(p, _)| *p == to).map(|i| self.aside.remove(i).1);
        self.replace(back.unwrap_or_default());
    }

    /// The regions, measured from the corner of the scan and not of the loaded volume.
    pub fn from_scan_corner(&self) -> Vec<CropRegion> {
        self.regions.iter().map(|r| CropRegion { centre_um: (r.centre() + self.corner_um).into(), ..r.clone() }).collect()
    }

    /// A volume was loaded whose first voxel is at `corner_um` in the scan. The regions stay in
    /// their place in the scan.
    pub fn volume_at(&mut self, corner_um: DVec3) {
        if (corner_um - self.corner_um).length() > 1e-6 {
            let regions = self.from_scan_corner();
            self.corner_um = corner_um;
            for (r, from_scan) in self.regions.iter_mut().zip(regions) {
                r.centre_um = (from_scan.centre() - corner_um).into();
            }
            // The steps before hold positions in the other volume.
            self.undo.clear();
            self.field = None;
        }
    }

    /// Take regions of a project file or of a dataset that was open before, measured from the
    /// corner of the scan.
    pub fn replace(&mut self, regions: Vec<CropRegion>) {
        self.corner_um = DVec3::ZERO;
        self.regions = regions.into_iter().filter(|r| r.is_valid(0.0)).collect();
        self.selected = (!self.regions.is_empty()).then_some(0);
        self.undo.clear();
        self.field = None;
        if self.regions.is_empty() {
            self.look = CropLook::All;
        }
    }
}

/// The corner of a loaded volume in its scan.
pub fn corner_um(volume: &Volume) -> DVec3 {
    let step = f64::from(volume.meta.decimation.max(1));
    volume.meta.roi.map_or(DVec3::ZERO, |r| DVec3::new(f64::from(r.x0), f64::from(r.y0), f64::from(r.z0)) * DVec3::from(volume.spacing_um()) / step)
}

/// The clip box in micrometres.
pub fn clip_um(clip: &ClipBox, volume: &Volume) -> (DVec3, DVec3) {
    let (c, size) = (clip.normalized(), DVec3::from(volume.physical_size_um()));
    (c.min.as_dvec3() * size, c.max.as_dvec3() * size)
}

/// Make a region fill a box of the volume. A box and a cylinder lose their turn; a freeform region
/// keeps its outline and gets the depth of the box.
pub fn fit(region: &mut CropRegion, lo: DVec3, hi: DVec3, voxel_um: DVec3, circular: bool) {
    if matches!(region.shape, CropShape::Freeform(_)) {
        let (near, far) = depth_of_box(region, lo, hi);
        region.set_ends(near, far.max(near + shortest_edge(voxel_um)));
        return;
    }
    // Whole voxels.
    let (lo, hi) = ((lo / voxel_um).round() * voxel_um, (hi / voxel_um).round() * voxel_um);
    region.angles_deg = [0.0; 3];
    region.centre_um = ((lo + hi) * 0.5).into();
    let mut size = (hi - lo).max(voxel_um * 2.0);
    if region.shape == CropShape::Cylinder && circular {
        size.x = size.x.min(size.y);
        size.y = size.x;
    }
    region.size_um = size.into();
}

/// A new box or cylinder: as large as the clip box, or half of the volume when nothing is clipped.
pub fn new_region(name: String, shape: CropShape, volume: &Volume, clip: &ClipBox) -> CropRegion {
    let size = DVec3::from(volume.physical_size_um());
    let (lo, hi) = if clip.is_full() { (size * 0.25, size * 0.75) } else { clip_um(clip, volume) };
    let mut r = CropRegion { name, shape, centre_um: [0.0; 3], size_um: [1.0; 3], angles_deg: [0.0; 3] };
    fit(&mut r, lo, hi, volume.spacing_um().into(), true);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use rvox_core::Dims;

    fn volume() -> Volume {
        let d = Dims::new(40, 30, 21);
        Volume::from_u8(d, [2.0; 3], vec![0; d.voxels()]).unwrap()
    }
    fn a_box(l: &CropList) -> CropRegion {
        new_region(l.next_name(), CropShape::Box, &volume(), &ClipBox::default())
    }

    #[test]
    fn new_regions_fill_the_clip_box() {
        let r = new_region("a".into(), CropShape::Box, &volume(), &ClipBox::default());
        assert_eq!((r.centre_um, r.size_um), ([40.0, 31.0, 21.0], [40.0, 30.0, 22.0]), "whole voxels");
        let clip = ClipBox { min: Vec3::new(0.5, 0.0, 0.0), max: Vec3::ONE };
        let r = new_region("a".into(), CropShape::Cylinder, &volume(), &clip);
        assert_eq!((r.centre_um, r.size_um), ([60.0, 30.0, 21.0], [40.0, 40.0, 42.0]));
    }

    #[test]
    fn list_names_and_selection() {
        let mut l = CropList::default();
        for _ in 0..3 {
            l.add(a_box(&l));
        }
        assert_eq!(l.regions().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Region 1", "Region 2", "Region 3"]);
        l.select(1);
        l.remove_selected();
        assert_eq!((l.selected_index(), l.selected().unwrap().name.as_str()), (Some(1), "Region 3"));
        assert_eq!(l.next_name(), "Region 2");
        l.remove_selected();
        l.remove_selected();
        assert!(l.selected().is_none() && l.regions().is_empty());
        l.remove_selected();
        for n in [1, 2, 3] {
            l.undo();
            assert_eq!(l.regions().len(), n);
        }
    }

    #[test]
    fn one_drag_is_one_undo_step() {
        let mut l = CropList::default();
        l.add(a_box(&l));
        let start = l.selected().unwrap().clone();
        let moved = |x: f64| CropRegion { centre_um: [x, 30.0, 20.0], ..start.clone() };
        l.change("drag", moved(10.0));
        l.change("drag", moved(11.0));
        l.end_field();
        l.change("drag", moved(12.0));
        l.change("angle", CropRegion { angles_deg: [5.0, 0.0, 0.0], ..moved(12.0) });
        // A change that changes nothing, and numbers that cannot be used.
        l.change("size", l.selected().unwrap().clone());
        l.change("size", CropRegion { size_um: [f64::NAN; 3], ..start.clone() });
        for x in [12.0, 11.0] {
            l.undo();
            assert_eq!(l.selected(), Some(&moved(x)));
        }
        l.undo();
        assert_eq!(l.selected(), Some(&start));
        l.undo();
        assert!(!l.can_undo() && l.regions().is_empty());
        l.undo();
        for _ in 0..200 {
            l.add(a_box(&l));
        }
        assert_eq!(l.undo.len(), UNDO_STEPS);
    }

    #[test]
    fn regions_stay_with_their_dataset() {
        let (a, b) = (Some(PathBuf::from("a")), Some(PathBuf::from("b")));
        let mut l = CropList::default();
        l.add(a_box(&l));
        l.look = CropLook::Inside;
        l.switch_dataset(a.clone(), a.clone());
        assert_eq!(l.regions().len(), 1, "loaded again");
        l.switch_dataset(a.clone(), b.clone());
        assert!(l.regions().is_empty() && !l.can_undo() && l.look == CropLook::All);
        l.add(a_box(&l));
        l.add(a_box(&l));
        l.switch_dataset(b.clone(), a.clone());
        assert_eq!((l.regions().len(), l.selected_index()), (1, Some(0)));
        l.switch_dataset(a, b);
        assert_eq!(l.regions().len(), 2);
        l.replace(vec![CropRegion { size_um: [0.0; 3], ..l.regions()[0].clone() }]);
        assert!(l.regions().is_empty(), "a damaged project file");
    }

    #[test]
    fn regions_stay_in_the_scan_when_a_part_is_loaded() {
        let mut l = CropList::default();
        l.add(a_box(&l));
        let whole = l.regions().to_vec();
        // Voxels 10.. of the scan, at half the resolution.
        let mut part = volume();
        part.meta.decimation = 2;
        part.meta.roi = Some(rvox_core::Roi { x0: 10, y0: 0, z0: 4, x1: 90, y1: 60, z1: 46 });
        assert_eq!(corner_um(&part), DVec3::new(10.0, 0.0, 4.0));
        l.volume_at(corner_um(&part));
        assert_eq!(l.regions()[0].centre_um, [30.0, 31.0, 17.0]);
        assert_eq!(l.from_scan_corner(), whole, "what a project file gets");
        let (a, b) = (Some(PathBuf::from("a")), Some(PathBuf::from("b")));
        l.switch_dataset(a.clone(), b.clone());
        l.switch_dataset(b, a);
        l.volume_at(corner_um(&volume()));
        assert_eq!(l.regions(), whole);
    }

    #[test]
    fn a_freeform_region_fits_in_depth_only() {
        let points = [DVec3::new(10.0, 10.0, 0.0), DVec3::new(30.0, 10.0, 0.0), DVec3::new(10.0, 40.0, 0.0)];
        let mut r = CropRegion::from_outline("f", rvox_core::glam::DMat3::IDENTITY, &points, None, DVec3::ZERO, DVec3::Z * 10.0).unwrap();
        fit(&mut r, DVec3::ZERO, DVec3::new(80.0, 60.0, 42.0), DVec3::splat(2.0), true);
        assert_eq!((r.centre_um, r.size_um), ([20.0, 25.0, 21.0], [20.0, 30.0, 42.0]));
    }
}
