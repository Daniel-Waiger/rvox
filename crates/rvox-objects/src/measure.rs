//! Size, shape, position and grey values of every object.

use crate::check_block;
use rayon::prelude::*;
use rvox_core::{BlockU32, BorderNote, CancelToken, Error, ObjectRecord, ObjectState, Result, Volume, VoxelBox};
use std::collections::HashMap;
use std::f64::consts::PI;

/// Running sums of one object. All integers, so the order of adding does not matter.
/// Positions are relative to the id block.
#[derive(Clone)]
struct Sums {
    n: u64,
    /// Sum of x, y, z.
    pos: [u64; 3],
    /// Sum of xx, yy, zz, xy, xz, yz.
    prod: [u128; 6],
    min: [u32; 3],
    max: [u32; 3],
    /// Exposed voxel faces that look along x, y, z.
    faces: [u64; 3],
    value_sum: u64,
    value_min: u32,
    value_max: u32,
}

impl Default for Sums {
    fn default() -> Self {
        Self {
            n: 0,
            pos: [0; 3],
            prod: [0; 6],
            min: [u32::MAX; 3],
            max: [0; 3],
            faces: [0; 3],
            value_sum: 0,
            value_min: u32::MAX,
            value_max: 0,
        }
    }
}

impl Sums {
    fn merge(&mut self, o: &Sums) {
        self.n += o.n;
        self.value_sum += o.value_sum;
        self.value_min = self.value_min.min(o.value_min);
        self.value_max = self.value_max.max(o.value_max);
        for a in 0..3 {
            self.pos[a] += o.pos[a];
            self.faces[a] += o.faces[a];
            self.min[a] = self.min[a].min(o.min[a]);
            self.max[a] = self.max[a].max(o.max[a]);
        }
        for a in 0..6 {
            self.prod[a] += o.prod[a];
        }
    }
}

/// Sums of the objects that have voxels in slice `z` of the id block. Only the voxels inside
/// `region` (in block indices) are summed; the neighbour test of the faces looks at the whole
/// block.
fn slice_sums(
    ids: &BlockU32,
    count: u32,
    z: u32,
    region: VoxelBox,
    volume: &Volume,
    origin: [u32; 3],
    value: &(impl Fn(usize) -> u32 + Sync),
) -> Result<HashMap<u32, Sums>> {
    let [nx, ny, nz] = ids.size;
    let (row, plane) = (nx as usize, nx as usize * ny as usize);
    let dims = volume.dims();
    let mut out: HashMap<u32, Sums> = HashMap::new();
    let end = region.end();
    for y in region.origin[1]..end[1] {
        let base = plane * z as usize + row * y as usize;
        for x in region.origin[0]..end[0] {
            let i = base + x as usize;
            let id = ids.data[i];
            if id == 0 {
                continue;
            }
            if id > count {
                return Err(Error::invalid(format!("id {id} in the block, but the count is {count}")));
            }
            let s = out.entry(id).or_default();
            s.n += 1;
            for (a, v) in [x, y, z].into_iter().enumerate() {
                s.pos[a] += v as u64;
                s.min[a] = s.min[a].min(v);
                s.max[a] = s.max[a].max(v);
            }
            let (px, py, pz) = (x as u128, y as u128, z as u128);
            for (sum, v) in s.prod.iter_mut().zip([px * px, py * py, pz * pz, px * py, px * pz, py * pz]) {
                *sum += v;
            }
            // A face is exposed when the neighbour behind it is not this object.
            s.faces[0] += u64::from(x == 0 || ids.data[i - 1] != id) + u64::from(x + 1 == nx || ids.data[i + 1] != id);
            s.faces[1] += u64::from(y == 0 || ids.data[i - row] != id) + u64::from(y + 1 == ny || ids.data[i + row] != id);
            s.faces[2] +=
                u64::from(z == 0 || ids.data[i - plane] != id) + u64::from(z + 1 == nz || ids.data[i + plane] != id);
            let v = value(dims.index(origin[0] + x, origin[1] + y, origin[2] + z));
            s.value_sum += v as u64;
            s.value_min = s.value_min.min(v);
            s.value_max = s.value_max.max(v);
        }
    }
    Ok(out)
}

/// Eigenvalues of a symmetric 3x3 matrix by Jacobi rotations: the matrix is turned, one pair
/// of axes at a time, until the numbers off the diagonal vanish; the diagonal is then the
/// answer. For a covariance matrix these are the spreads (variances) of the object along its
/// own main axes, whatever direction it points in.
fn eigenvalues(mut m: [[f64; 3]; 3]) -> [f64; 3] {
    for _sweep in 0..32 {
        let off = m[0][1].abs() + m[0][2].abs() + m[1][2].abs();
        let diag = m[0][0].abs() + m[1][1].abs() + m[2][2].abs();
        if off <= 1e-15 * diag {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if m[p][q] == 0.0 {
                continue;
            }
            // Angle that makes m[p][q] zero: t = tan(angle), c = cos, s = sin.
            let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
            let t = theta.signum() / (theta.abs() + theta.hypot(1.0));
            let c = 1.0 / t.hypot(1.0);
            let s = t * c;
            for row in &mut m {
                let (a, b) = (row[p], row[q]);
                row[p] = c * a - s * b;
                row[q] = s * a + c * b;
            }
            let (rp, rq) = (m[p], m[q]);
            for k in 0..3 {
                m[p][k] = c * rp[k] - s * rq[k];
                m[q][k] = s * rp[k] + c * rq[k];
            }
        }
    }
    [m[0][0], m[1][1], m[2][2]]
}

fn record(id: u32, s: &Sums, spacing: [f64; 3], origin: [u32; 3]) -> ObjectRecord {
    let mut r = ObjectRecord {
        id,
        class: String::new(),
        state: ObjectState::Found,
        voxels: s.n,
        volume_um3: 0.0,
        bbox: VoxelBox::default(),
        centroid_vox: [0.0; 3],
        centroid_um: [0.0; 3],
        equiv_diameter_um: 0.0,
        sphericity: 0.0,
        elongation: 1.0,
        mean: 0.0,
        min: 0,
        max: 0,
        confidence: 0.0,
        count: 1,
        region: String::new(),
        border: BorderNote::Inside,
    };
    if s.n == 0 {
        return r;
    }
    let n = s.n as f64;

    // Volume V = number of voxels * sx * sy * sz (um^3): every voxel is a small box with the
    // edge lengths sx, sy, sz. Example: 100 voxels of 2 x 2 x 2 um = 800 um^3.
    r.volume_um3 = n * spacing[0] * spacing[1] * spacing[2];

    // Equivalent diameter d = (6 V / pi)^(1/3): the diameter of the ball with the same
    // volume V (a ball has V = pi d^3 / 6). Example: V = 4189 um^3 gives d = 20 um.
    r.equiv_diameter_um = (6.0 * r.volume_um3 / PI).cbrt();

    // Surface area A = (faces_x * sy*sz + faces_y * sx*sz + faces_z * sx*sy) / 1.5.
    // faces_x is the number of exposed voxel faces that look along x, each of area sy*sz.
    // Why divide by 1.5: the faces only point along the three axes, so a round surface
    // becomes a staircase. On a digital ball of radius R the exposed faces add up to about
    // 6 pi R^2, while the true area is 4 pi R^2: 1.5 times less. The factor is right on
    // average for round shapes; a flat face that lies along the axes comes out 1.5 times
    // too small, so boxy shapes look rounder than they are.
    let face_area = [spacing[1] * spacing[2], spacing[0] * spacing[2], spacing[0] * spacing[1]];
    let area = (0..3).map(|a| s.faces[a] as f64 * face_area[a]).sum::<f64>() / 1.5;

    // Sphericity = pi^(1/3) * (6 V)^(2/3) / A, at most 1: the area of the ball with volume V
    // divided by the area A of the object. A ball has the smallest area for its volume, so
    // it gets 1; long, flat or ragged objects have more area and get less.
    r.sphericity = (PI.cbrt() * (6.0 * r.volume_um3).powf(2.0 / 3.0) / area).min(1.0);

    for a in 0..3 {
        // Centroid = mean of the voxel positions (sum / number).
        // The positions are relative to the block, so `origin * n` moves the sum into the
        // volume first. The division is then the same for every block that holds the
        // object. Example: voxels 1 and 2 of a block at 10: (10 * 2 + 3) / 2 = 11.5.
        r.centroid_vox[a] = (origin[a] as u64 * s.n + s.pos[a]) as f64 / n;
        // In um, from the outer corner of the volume: voxel i has its centre at
        // (i + 0.5) * voxel size.
        r.centroid_um[a] = (r.centroid_vox[a] + 0.5) * spacing[a];
        r.bbox.origin[a] = origin[a] + s.min[a];
        r.bbox.size[a] = s.max[a] - s.min[a] + 1;
    }

    // Covariance matrix of the voxel positions in um:
    //     C[a][b] = (mean of a*b - mean a * mean b) * s_a * s_b, plus s_a^2 / 12 if a = b,
    // where a and b are two of x, y, z. It says how widely the object spreads in each
    // direction. The extra s^2 / 12 is the spread of matter inside one voxel (a voxel is a
    // small box, not a point); it also keeps a single voxel from having zero width.
    // The difference is computed with whole numbers (n * sum ab - sum a * sum b) / n^2,
    // so that no precision is lost far from the origin.
    let mut c = [[0.0; 3]; 3];
    for (k, (a, b)) in [(0, 0), (1, 1), (2, 2), (0, 1), (0, 2), (1, 2)].into_iter().enumerate() {
        let diff = (s.n as u128 * s.prod[k]) as i128 - (s.pos[a] as u128 * s.pos[b] as u128) as i128;
        let v = diff as f64 / (n * n) * spacing[a] * spacing[b];
        c[a][b] = v;
        c[b][a] = v;
    }
    for a in 0..3 {
        c[a][a] += spacing[a] * spacing[a] / 12.0;
    }

    // Elongation = sqrt(largest eigenvalue / smallest eigenvalue): the eigenvalues are the
    // squared spreads along the longest and the shortest axis of the object, so the square
    // root is a ratio of lengths. A ball gives 1; a box of 30 x 3 x 3 voxels gives 10.
    let e = eigenvalues(c);
    let large = e.iter().copied().fold(0.0, f64::max);
    let small = e.iter().copied().fold(f64::INFINITY, f64::min);
    // No spread is smaller than that of one voxel; this only guards against rounding.
    let floor = spacing.iter().copied().fold(f64::INFINITY, f64::min).powi(2) / 12.0;
    r.elongation = (large.max(floor) / small.max(floor)).sqrt();

    // Mean grey value = sum of the raw values / number of voxels.
    r.mean = s.value_sum as f64 / n;
    r.min = s.value_min;
    r.max = s.value_max;
    r
}

/// One record per id `1..=count`. `ids` covers the box of `volume` that starts at `origin`
/// (voxel indices of the volume); intensities and the voxel size come from `volume`.
///
/// Fills: id, voxels, `volume_um3`, bbox (volume coordinates), `centroid_vox` (volume
/// coordinates, mean of the voxel indices), `centroid_um` (`(centroid_vox + 0.5) * voxel size`),
/// `equiv_diameter_um`, sphericity, elongation, mean / min / max (raw values). Leaves class
/// empty, state Found, confidence 0, count 1, region empty.
///
/// An id without any voxel gives a record with 0 voxels and zero measurements (elongation 1).
/// An id above `count`, a box that leaves the volume, or a count larger than the number of
/// voxels of the block is an error.
pub fn measure_objects(
    ids: &BlockU32,
    count: u32,
    volume: &Volume,
    origin: [u32; 3],
    cancel: &CancelToken,
) -> Result<Vec<ObjectRecord>> {
    measure_region(ids, count, volume, origin, VoxelBox::new([0; 3], ids.size), cancel)
}

/// [`measure_objects`], but only the voxels inside `region` (block indices, inside the block)
/// belong to the records. A face towards a voxel with the same id outside the region is not
/// surface: the object goes on there. The tiled run measures the pieces of a too large
/// object with this.
pub(crate) fn measure_region(
    ids: &BlockU32,
    count: u32,
    volume: &Volume,
    origin: [u32; 3],
    region: VoxelBox,
    cancel: &CancelToken,
) -> Result<Vec<ObjectRecord>> {
    let n = check_block(ids, "ids")?;
    let dims = volume.dims().as_array();
    if (0..3).any(|a| origin[a] as u64 + ids.size[a] as u64 > dims[a] as u64) {
        return Err(Error::invalid(format!(
            "block of size {:?} at {origin:?} does not fit in the volume {dims:?}",
            ids.size
        )));
    }
    if count as usize > n {
        return Err(Error::invalid(format!("count {count} is larger than the {n} voxels of the block")));
    }
    cancel.check()?;

    let slices: Vec<HashMap<u32, Sums>> = if n == 0 {
        Vec::new()
    } else if let Some(data) = volume.as_u8() {
        let value = |i: usize| data[i] as u32;
        (region.origin[2]..region.end()[2])
            .into_par_iter()
            .map(|z| {
                cancel.check()?;
                slice_sums(ids, count, z, region, volume, origin, &value)
            })
            .collect::<Result<_>>()?
    } else {
        let data = volume.as_u16().ok_or_else(|| Error::unsupported("voxel type of the volume"))?;
        let value = |i: usize| data[i] as u32;
        (region.origin[2]..region.end()[2])
            .into_par_iter()
            .map(|z| {
                cancel.check()?;
                slice_sums(ids, count, z, region, volume, origin, &value)
            })
            .collect::<Result<_>>()?
    };

    let mut sums = vec![Sums::default(); count as usize];
    for slice in &slices {
        cancel.check()?;
        for (&id, s) in slice {
            sums[id as usize - 1].merge(s);
        }
    }
    let spacing = volume.spacing_um();
    Ok(sums.iter().enumerate().map(|(i, s)| record(i as u32 + 1, s, spacing, origin)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{ball, cuboid};
    use crate::{Connectivity, label_components};
    use rvox_core::{Block, BlockU8, Dims};

    fn flat_volume(size: [u32; 3], spacing: [f64; 3]) -> Volume {
        let dims = Dims::new(size[0], size[1], size[2]);
        Volume::from_u8(dims, spacing, vec![10; dims.voxels()]).unwrap()
    }

    fn measure(mask: &BlockU8, spacing: [f64; 3]) -> Vec<ObjectRecord> {
        let cancel = CancelToken::new();
        let (ids, count) = label_components(mask, Connectivity::TwentySix, &cancel).unwrap();
        measure_objects(&ids, count, &flat_volume(mask.size, spacing), [0; 3], &cancel).unwrap()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn digital_ball() {
        let mut m: BlockU8 = Block::new([24, 24, 24]);
        ball(&mut m, [12.0, 12.0, 12.0], 8.0);
        let o = &measure(&m, [1.0; 3])[0];
        let volume = 4.0 / 3.0 * PI * 512.0;
        assert!((o.volume_um3 / volume - 1.0).abs() < 0.03, "{}", o.volume_um3);
        assert!((o.equiv_diameter_um / 16.0 - 1.0).abs() < 0.02, "{}", o.equiv_diameter_um);
        assert!(o.sphericity > 0.9 && o.sphericity <= 1.0, "{}", o.sphericity);
        assert!(o.elongation < 1.1, "{}", o.elongation);
        assert_eq!(o.centroid_vox, [12.0; 3]);
        assert_eq!(o.centroid_um, [12.5; 3]);
        assert_eq!(o.bbox, VoxelBox::new([4; 3], [17; 3]));
        assert_eq!((o.id, o.count, o.confidence, o.state), (1, 1, 0.0, ObjectState::Found));
        assert!(o.class.is_empty() && o.region.is_empty());
    }

    #[test]
    fn rod_is_long_and_not_round() {
        let mut m: BlockU8 = Block::new([40, 8, 8]);
        cuboid(&mut m, [3, 2, 2], [30, 3, 3]);
        let o = &measure(&m, [1.0; 3])[0];
        // For a box the elongation is exactly the ratio of the edges.
        assert!(close(o.elongation, 10.0), "{}", o.elongation);
        // V = 270, faces 180 + 180 + 18 = 378, A = 378 / 1.5 = 252.
        let want = PI.cbrt() * 1620f64.powf(2.0 / 3.0) / 252.0;
        assert!(close(o.sphericity, want) && o.sphericity < 0.81, "{}", o.sphericity);

        // A thinner and longer rod (1 x 1 x 40) is clearly below the sphericity limit.
        let mut m: BlockU8 = Block::new([4, 4, 48]);
        cuboid(&mut m, [1, 1, 2], [1, 1, 40]);
        let o = &measure(&m, [1.0; 3])[0];
        assert!(o.sphericity < 0.6 && close(o.elongation, 40.0), "{} {}", o.sphericity, o.elongation);
    }

    #[test]
    fn diagonal_rod_is_elongated_too() {
        let mut m: BlockU8 = Block::new([24, 24, 24]);
        for i in 2..22 {
            m.set(i, i, i, 1);
        }
        assert!(measure(&m, [1.0; 3])[0].elongation > 15.0);
    }

    #[test]
    fn anisotropic_voxels() {
        let mut m: BlockU8 = Block::new([8, 8, 8]);
        cuboid(&mut m, [1, 1, 1], [4, 3, 2]);
        let o = &measure(&m, [2.0, 3.0, 4.0])[0];
        assert_eq!(o.voxels, 24);
        assert!(close(o.volume_um3, 24.0 * 24.0));
        assert!(close(o.equiv_diameter_um, (6.0 * 576.0 / PI).cbrt()));
        assert_eq!(o.centroid_vox, [2.5, 2.0, 1.5]);
        assert_eq!(o.centroid_um, [6.0, 7.5, 8.0]);
        // Edges in um: 8, 9, 8.
        assert!(close(o.elongation, 9.0 / 8.0), "{}", o.elongation);

        // A flat plate of 10 x 10 x 1 voxels of 1 x 1 x 2 um: V = 200.
        // Faces: x 20 of area 2, y 20 of area 2, z 200 of area 1: (40 + 40 + 200) / 1.5.
        let mut m: BlockU8 = Block::new([12, 12, 3]);
        cuboid(&mut m, [1, 1, 1], [10, 10, 1]);
        let o = &measure(&m, [1.0, 1.0, 2.0])[0];
        let want = PI.cbrt() * 1200f64.powf(2.0 / 3.0) / (280.0 / 1.5);
        assert!(close(o.sphericity, want), "{}", o.sphericity);
        assert!(close(o.elongation, 5.0), "{}", o.elongation);
    }

    #[test]
    fn single_voxel_at_the_block_border() {
        let mut m: BlockU8 = Block::new([1, 1, 1]);
        m.set(0, 0, 0, 1);
        let o = &measure(&m, [2.0; 3])[0];
        assert_eq!((o.voxels, o.volume_um3, o.sphericity, o.elongation), (1, 8.0, 1.0, 1.0));
        assert_eq!(o.bbox, VoxelBox::new([0; 3], [1; 3]));
    }

    #[test]
    fn origin_and_intensities_u8_and_u16() {
        let dims = Dims::new(10, 9, 8);
        let data8: Vec<u8> = (0..dims.voxels()).map(|i| (i % 251) as u8).collect();
        let data16: Vec<u16> = data8.iter().map(|&v| v as u16 * 200).collect();
        let v8 = Volume::from_u8(dims, [1.0; 3], data8).unwrap();
        let v16 = Volume::from_u16(dims, [1.0; 3], data16).unwrap();
        // Two voxels of one object in a block that starts at (3, 4, 5).
        let mut ids: BlockU32 = Block::new([4, 4, 3]);
        ids.set(1, 0, 0, 1);
        ids.set(2, 0, 0, 1);
        let cancel = CancelToken::new();
        for (volume, scale) in [(&v8, 1u32), (&v16, 200)] {
            let o = &measure_objects(&ids, 1, volume, [3, 4, 5], &cancel).unwrap()[0];
            let a = volume.get(4, 4, 5);
            let b = volume.get(5, 4, 5);
            assert_eq!(a, (4 + 10 * (4 + 9 * 5)) % 251 * scale);
            assert_eq!((o.min, o.max, o.mean), (a.min(b), a.max(b), (a + b) as f64 / 2.0));
            assert_eq!(o.bbox, VoxelBox::new([4, 4, 5], [2, 1, 1]));
            assert_eq!(o.centroid_vox, [4.5, 4.0, 5.0]);
            assert_eq!(o.centroid_um, [5.0, 4.5, 5.5]);
        }
    }

    #[test]
    fn touching_objects_and_missing_ids() {
        // Two ids that share a face each have 6 exposed faces.
        let mut ids: BlockU32 = Block::new([4, 1, 1]);
        ids.data = vec![1, 3, 0, 0];
        let o = measure_objects(&ids, 3, &flat_volume([4, 1, 1], [1.0; 3]), [0; 3], &CancelToken::new()).unwrap();
        assert_eq!(o.len(), 3);
        assert_eq!(o.iter().map(|r| r.id).collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!((o[1].voxels, o[1].volume_um3, o[1].sphericity, o[1].elongation), (0, 0.0, 0.0, 1.0));
        assert!(o[1].bbox.is_empty());
        assert_eq!(o[0].sphericity, o[2].sphericity);
    }

    #[test]
    fn eigenvalues_of_known_matrix() {
        // Eigenvalues 1, 3, 5.
        let mut e = eigenvalues([[2.0, 1.0, 0.0], [1.0, 2.0, 0.0], [0.0, 0.0, 5.0]]);
        e.sort_by(f64::total_cmp);
        for (a, b) in e.iter().zip([1.0, 3.0, 5.0]) {
            assert!((a - b).abs() < 1e-12, "{e:?}");
        }
    }

    #[test]
    fn errors() {
        let cancel = CancelToken::new();
        let volume = flat_volume([8, 8, 8], [1.0; 3]);
        let ids: BlockU32 = Block::new([4, 4, 4]);
        assert!(measure_objects(&ids, 0, &volume, [4, 4, 4], &cancel).unwrap().is_empty());
        assert!(measure_objects(&ids, 0, &volume, [5, 0, 0], &cancel).is_err());
        assert!(measure_objects(&ids, 0, &volume, [u32::MAX, 0, 0], &cancel).is_err());
        assert!(measure_objects(&ids, 65, &volume, [0; 3], &cancel).is_err());
        let bad = Block { size: [4, 4, 4], data: vec![0u32; 5] };
        assert!(measure_objects(&bad, 0, &volume, [0; 3], &cancel).is_err());
        let mut high = ids.clone();
        high.set(0, 0, 0, 2);
        assert!(measure_objects(&high, 1, &volume, [0; 3], &cancel).is_err());
        let none: BlockU32 = Block::new([0, 4, 4]);
        assert!(measure_objects(&none, 0, &volume, [0; 3], &cancel).unwrap().is_empty());
        cancel.cancel();
        assert!(matches!(measure_objects(&ids, 0, &volume, [0; 3], &cancel), Err(Error::Cancelled)));
    }
}
