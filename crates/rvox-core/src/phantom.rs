//! Deterministic synthetic test volume with asymmetric landmarks, so that
//! axis flips and orientation mistakes are visible in renders and tests.
//!
//! Landmarks (volume coordinates `u,v,w` in `[0,1]`):
//!
//! | Feature                    | Where                               | Value |
//! |----------------------------|-------------------------------------|-------|
//! | air                        | outside the body sphere             | 0     |
//! | body                       | sphere, centre 0.5, radius 0.40     | 60    |
//! | skin shell                 | radius 0.40..0.43                   | 140   |
//! | dense ball (+X marker)     | centre (0.74, 0.50, 0.50), r 0.09   | 250   |
//! | rod along Y (+Y marker)    | axis u=0.32, w=0.36, v 0.2..0.8, r 0.035 | 200 |
//! | cube (+Z marker)           | centre (0.50, 0.50, 0.76), half 0.06 | 180  |
//! | cavity                     | centre (0.36, 0.62, 0.62), r 0.07   | 0     |

use crate::volume::{Dims, Volume, VolumeMeta};

/// Analytic phantom value at volume coordinates `(u, v, w)`.
pub fn value(u: f32, v: f32, w: f32) -> u8 {
    let d2 = |cu: f32, cv: f32, cw: f32| (u - cu).powi(2) + (v - cv).powi(2) + (w - cw).powi(2);
    let r = d2(0.5, 0.5, 0.5).sqrt();
    if r > 0.43 {
        return 0;
    }
    if r > 0.40 {
        return 140;
    }
    if d2(0.36, 0.62, 0.62) < 0.07 * 0.07 {
        return 0;
    }
    if d2(0.74, 0.50, 0.50) < 0.09 * 0.09 {
        return 250;
    }
    if (0.2..=0.8).contains(&v) && (u - 0.32).powi(2) + (w - 0.36).powi(2) < 0.035 * 0.035 {
        return 200;
    }
    if (u - 0.50).abs() < 0.06 && (v - 0.50).abs() < 0.06 && (w - 0.76).abs() < 0.06 {
        return 180;
    }
    60
}

/// Phantom sampled at voxel centres into an 8-bit volume.
pub fn generate(dims: Dims, spacing_um: [f64; 3]) -> Volume {
    let mut data = vec![0u8; dims.voxels()];
    let (nx, ny, nz) = (dims.x as usize, dims.y as usize, dims.z as usize);
    for z in 0..nz {
        let w = (z as f32 + 0.5) / nz as f32;
        for y in 0..ny {
            let v = (y as f32 + 0.5) / ny as f32;
            let row = &mut data[(z * ny + y) * nx..(z * ny + y + 1) * nx];
            for (x, out) in row.iter_mut().enumerate() {
                *out = value((x as f32 + 0.5) / nx as f32, v, w);
            }
        }
    }
    Volume::from_u8(dims, spacing_um, data)
        .expect("phantom dims are valid")
        .with_meta(VolumeMeta { name: "phantom".into(), decimation: 1, spacing_known: true, ..Default::default() })
}

/// Cubic `n^3` phantom with 10 µm voxels.
pub fn cube(n: u32) -> Volume {
    generate(Dims::new(n, n, n), [10.0; 3])
}

/// 16-bit variant: same landmarks, values scaled by 257 (255 -> 65535).
pub fn cube_u16(n: u32) -> Volume {
    let v8 = cube(n);
    let data: Vec<u16> = v8.as_u8().unwrap().iter().map(|&v| v as u16 * 257).collect();
    Volume::from_u16(v8.dims(), v8.spacing_um(), data).unwrap().with_meta(v8.meta.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landmarks() {
        assert_eq!(value(0.02, 0.02, 0.02), 0);
        assert_eq!(value(0.5, 0.5, 0.5), 60);
        assert_eq!(value(0.74, 0.5, 0.5), 250);
        assert_eq!(value(0.32, 0.5, 0.36), 200);
        assert_eq!(value(0.5, 0.5, 0.76), 180);
        assert_eq!(value(0.36, 0.62, 0.62), 0);
        let v = cube(32);
        assert_eq!(v.dims().voxels(), 32 * 32 * 32);
        assert_eq!(cube_u16(8).get(0, 0, 0), 0);
    }
}
