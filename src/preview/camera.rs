use bytemuck::{Pod, Zeroable};

use crate::{codegen::Aabb, generation::Vertex};

/// Half of the angle that the camera sees from top to bottom, in radians
const HALF_FOV: f32 = 0.35;

/// How far a drag of one pixel turns the camera, in radians
const TURN_SPEED: f32 = 0.008;

/// How much closer the camera gets with each step of the scroll wheel
const ZOOM_SPEED: f32 = 0.88;

/// Just short of straight up or down
const MAX_PITCH: f32 = 1.55;

/// Orbits around the middle of the shape, with z pointing up
pub struct Camera {
    yaw: f32,
    pitch: f32,
    distance: f32,
}

/// Matches `View` in `shader.wgsl`
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct View {
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    bounds_min: [f32; 4],
    bounds_max: [f32; 4],
    pixel_size: f32,
    radius: f32,
    padding: [f32; 2],
}

/// The radius of a sphere around the bounds. Never 0, even if the shape is empty
fn radius(bounds: &Aabb) -> f32 {
    let Vertex { x, y, z } = (bounds.max - bounds.min).scale(0.5);
    (x * x + y * y + z * z).sqrt().max(1e-3)
}

impl Camera {
    /// A camera that can see all of the shape
    pub fn new(bounds: &Aabb) -> Self {
        Self {
            yaw: -1.0,
            pitch: 0.5,
            distance: radius(bounds) / HALF_FOV.sin(),
        }
    }

    /// Turns the shape along with a drag of the mouse, in pixels
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * TURN_SPEED;
        self.pitch = (self.pitch + dy * TURN_SPEED).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Moves closer by a number of scroll wheel steps, or away if it's negative
    pub fn zoom(&mut self, steps: f32, bounds: &Aabb) {
        let radius = radius(bounds);
        self.distance =
            (self.distance * ZOOM_SPEED.powf(steps)).clamp(radius * 0.05, radius * 50.0);
    }

    #[allow(clippy::cast_precision_loss)]
    pub fn view(&self, bounds: &Aabb, width: u32, height: u32) -> View {
        let (yaw_sin, yaw_cos) = self.yaw.sin_cos();
        let (pitch_sin, pitch_cos) = self.pitch.sin_cos();
        let vertex = |x, y, z| Vertex { x, y, z };

        // From the middle of the shape towards the camera
        let back = vertex(pitch_cos * yaw_cos, pitch_cos * yaw_sin, pitch_sin);
        let right = vertex(-yaw_sin, yaw_cos, 0.0);
        let up = vertex(-pitch_sin * yaw_cos, -pitch_sin * yaw_sin, pitch_cos);

        let middle = (bounds.min + bounds.max).scale(0.5);
        let radius = radius(bounds);
        // Leaves some room, so that faces on the edge of the bounds aren't cut off
        let padding = Vertex::one().scale(radius * 0.01);
        let top = HALF_FOV.tan();
        let aspect = width as f32 / height as f32;

        let vec4 = |Vertex { x, y, z }| [x, y, z, 0.0];
        View {
            eye: vec4(middle + back.scale(self.distance)),
            right: vec4(right.scale(top * aspect)),
            up: vec4(up.scale(top)),
            forward: vec4(back.scale(-1.0)),
            bounds_min: vec4(bounds.min - padding),
            bounds_max: vec4(bounds.max + padding),
            pixel_size: 2.0 * top / height as f32,
            radius,
            padding: [0.0; 2],
        }
    }
}
