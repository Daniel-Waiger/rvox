use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Projection {
    #[default]
    Perspective,
    Orthographic,
}

/// Orbit camera state. The eye sits at `target + rotation * (0, 0, distance)`
/// and looks at `target`; `rotation * Y` is up.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraState {
    /// Point the camera orbits around (world space).
    pub target: Vec3,
    /// Camera orientation (camera-to-world rotation).
    pub rotation: Quat,
    /// Eye-to-target distance in world units (> 0).
    pub distance: f32,
    /// Vertical field of view in degrees (perspective); also defines the
    /// orthographic frustum height so both projections frame the same view.
    pub fov_y_deg: f32,
    pub projection: Projection,
}

impl Default for CameraState {
    /// Three-quarter view that frames a unit-sized volume.
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            rotation: Quat::from_rotation_y(0.6) * Quat::from_rotation_x(-0.4),
            distance: 2.6,
            fov_y_deg: 30.0,
            projection: Projection::Perspective,
        }
    }
}

impl CameraState {
    pub const NEAR: f32 = 0.01;
    pub const FAR: f32 = 100.0;

    /// Eye position in world space.
    pub fn eye(&self) -> Vec3 {
        self.target + self.rotation * Vec3::new(0.0, 0.0, self.distance)
    }
    /// Unit vector from the eye towards the target.
    pub fn forward(&self) -> Vec3 {
        self.rotation * Vec3::NEG_Z
    }
    pub fn up(&self) -> Vec3 {
        self.rotation * Vec3::Y
    }
    pub fn right(&self) -> Vec3 {
        self.rotation * Vec3::X
    }
    /// World -> view matrix.
    pub fn view_matrix(&self) -> Mat4 {
        Mat4::from_rotation_translation(self.rotation, self.eye()).inverse()
    }
    /// Height of the orthographic frustum in world units at the target.
    pub fn ortho_height(&self) -> f32 {
        2.0 * self.distance * (self.fov_y_deg.to_radians() * 0.5).tan()
    }
    /// View -> clip matrix (right-handed, depth 0..1) for `aspect = w / h`.
    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 };
        match self.projection {
            Projection::Perspective => {
                perspective_rh(self.fov_y_deg.clamp(1.0, 170.0).to_radians(), aspect, Self::NEAR, Self::FAR)
            }
            Projection::Orthographic => {
                let h = self.ortho_height() * 0.5;
                let w = h * aspect;
                orthographic_rh(-w, w, -h, h, Self::NEAR, Self::FAR)
            }
        }
    }
    /// World -> clip matrix.
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.projection_matrix(aspect) * self.view_matrix()
    }
}

/// Right-handed perspective projection, depth 0..1 (glam 0.34 no longer
/// ships projection constructors, so RVox defines its own here).
pub fn perspective_rh(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = 1.0 / (fov_y_rad * 0.5).tan();
    let r = far / (near - far);
    Mat4::from_cols_array(&[f / aspect, 0.0, 0.0, 0.0, 0.0, f, 0.0, 0.0, 0.0, 0.0, r, -1.0, 0.0, 0.0, r * near, 0.0])
}

/// Right-handed orthographic projection, depth 0..1.
pub fn orthographic_rh(left: f32, right: f32, bottom: f32, top: f32, near: f32, far: f32) -> Mat4 {
    let rw = 1.0 / (right - left);
    let rh = 1.0 / (top - bottom);
    let r = 1.0 / (near - far);
    Mat4::from_cols_array(&[
        2.0 * rw, 0.0, 0.0, 0.0,
        0.0, 2.0 * rh, 0.0, 0.0,
        0.0, 0.0, r, 0.0,
        -(left + right) * rw, -(top + bottom) * rh, r * near, 1.0,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_projects_to_centre() {
        for projection in [Projection::Perspective, Projection::Orthographic] {
            let c = CameraState { projection, ..Default::default() };
            let p = c.view_proj(1.5).project_point3(c.target);
            assert!(p.x.abs() < 1e-5 && p.y.abs() < 1e-5, "{p:?}");
            assert!(p.z > 0.0 && p.z < 1.0);
            assert!(((c.eye() - c.target).length() - c.distance).abs() < 1e-5);
            // +X world is to the right, +Y up on screen for an unrotated camera.
            let u = CameraState { rotation: Quat::IDENTITY, projection, ..Default::default() };
            let q = u.view_proj(1.0).project_point3(Vec3::new(0.2, 0.1, 0.0));
            assert!(q.x > 0.0 && q.y > 0.0, "{q:?}");
            // Nearer points get smaller depth.
            let near = u.view_proj(1.0).project_point3(Vec3::new(0.0, 0.0, 0.4)).z;
            let far = u.view_proj(1.0).project_point3(Vec3::new(0.0, 0.0, -0.4)).z;
            assert!(near < far);
        }
    }
}
