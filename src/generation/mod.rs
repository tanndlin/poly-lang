mod object;
mod tri_table;
mod vertex;

pub use object::Object;
use tri_table::TRI_TABLE;
pub use vertex::Vertex;

use crate::codegen::{Op, SDFProgram, Val};

const CORNERS: [[usize; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [1, 1, 0],
    [0, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [1, 1, 1],
    [0, 1, 1],
];

// (lower corner, upper corner, axis)
const EDGES: [(usize, usize, usize); 12] = [
    (0, 1, 0),
    (1, 2, 1),
    (3, 2, 0),
    (0, 3, 1),
    (4, 5, 0),
    (5, 6, 1),
    (7, 6, 0),
    (4, 7, 1),
    (0, 4, 2),
    (1, 5, 2),
    (2, 6, 2),
    (3, 7, 2),
];

/// Marks a grid edge that has no vertex yet
const NONE: usize = usize::MAX;

/// Meshes the shape's surface by sampling it on a grid. `cell_size` is the distance between
/// samples and must be positive. Smaller is more detailed, but slower
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
#[must_use]
pub fn generate(prog: &SDFProgram, cell_size: f32) -> Object {
    // Pad by a cell so that there are always points outside the shape
    let mut bounds = prog.bounds.clone();
    bounds.min -= Vertex::one().scale(cell_size);
    bounds.max += Vertex::one().scale(cell_size);

    let nx = ((bounds.max.x - bounds.min.x) / cell_size).ceil() as usize + 1;
    let ny = ((bounds.max.y - bounds.min.y) / cell_size).ceil() as usize + 1;
    let nz = ((bounds.max.z - bounds.min.z) / cell_size).ceil() as usize + 1;

    let idx = |x: usize, y: usize, z: usize| x + nx * (y + ny * z);
    let position = |x: usize, y: usize, z: usize| Vertex {
        x: bounds.min.x + x as f32 * cell_size,
        y: bounds.min.y + y as f32 * cell_size,
        z: bounds.min.z + z as f32 * cell_size,
    };

    let mut dist = vec![0.0f32; nx * ny * nz];
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let Vertex {
                    x: px,
                    y: py,
                    z: pz,
                } = position(x, y, z);
                dist[idx(x, y, z)] = eval_distance(prog, [px, py, pz]);
            }
        }
    }

    let mut verts = vec![];
    let mut faces = vec![];
    // The index in `verts` of the vertex on each grid edge, so that cells can share them.
    // Each point owns three edges, going from it along x, y and z
    let mut vert_at = vec![NONE; 3 * nx * ny * nz];

    for x in 0..nx - 1 {
        for y in 0..ny - 1 {
            for z in 0..nz - 1 {
                // Get distance of each corner
                let d = CORNERS.map(|[cx, cy, cz]| dist[idx(x + cx, y + cy, z + cz)]);

                let mut case = 0;
                for (i, d) in d.iter().enumerate() {
                    if *d < 0.0 {
                        case |= 1 << i;
                    }
                }

                let edges = TRI_TABLE[case];
                for tri in edges.as_chunks::<3>().0 {
                    // Last two swapped so that the faces point outwards
                    let face = [tri[0], tri[2], tri[1]].map(|edge| {
                        let (a, b, axis) = EDGES[edge];
                        let [ax, ay, az] = CORNERS[a];
                        let [bx, by, bz] = CORNERS[b];

                        let slot = &mut vert_at[3 * idx(x + ax, y + ay, z + az) + axis];
                        if *slot == NONE {
                            *slot = verts.len();
                            verts.push(lerp_edge(
                                position(x + ax, y + ay, z + az),
                                position(x + bx, y + by, z + bz),
                                d[a],
                                d[b],
                            ));
                        }
                        *slot
                    });
                    faces.push(face.to_vec());
                }
            }
        }
    }

    Object { verts, faces }
}

fn lerp_edge(a: Vertex, b: Vertex, da: f32, db: f32) -> Vertex {
    let t = da / (da - db);
    a + (b - a).scale(t)
}

#[allow(clippy::many_single_char_names)]
fn eval_distance(prog: &SDFProgram, [x, y, z]: [f32; 3]) -> f32 {
    let mut vals: Vec<f32> = Vec::with_capacity(prog.ops.len());
    for op in &prog.ops {
        let get = |v: Val| vals[v.0 as usize];
        let out = match *op {
            Op::X => x,
            Op::Y => y,
            Op::Z => z,
            Op::Const(bits) => f32::from_bits(bits),
            Op::Add(a, b) => get(a) + get(b),
            Op::Sub(a, b) => get(a) - get(b),
            Op::Mul(a, b) => get(a) * get(b),
            Op::Min(a, b) => get(a).min(get(b)),
            Op::Max(a, b) => get(a).max(get(b)),
            Op::Neg(a) => -get(a),
            Op::Abs(a) => get(a).abs(),
            Op::Sqrt(a) => get(a).sqrt(),
        };
        vals.push(out);
    }

    vals[prog.result.0 as usize]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::{
        codegen,
        evaluation::{Cuboid, Primitive, Shape, Sphere},
    };

    fn sphere(radius: f32) -> Object {
        let Ok(prog) = codegen::generate(&Primitive::Sphere(Sphere { radius }).into());
        generate(&prog, 0.25)
    }

    #[test]
    fn sphere_vertices_are_near_surface() {
        let object = sphere(5.0);
        assert_ne!(object.verts, []);
        for Vertex { x, y, z } in object.verts {
            let len = (x * x + y * y + z * z).sqrt();
            assert!((len - 5.0).abs() < 0.1, "{len}");
        }
    }

    #[test]
    fn sphere_is_watertight() {
        let mut edges = HashSet::new();
        for face in sphere(5.0).faces {
            for i in 0..3 {
                let edge = (face[i], face[(i + 1) % 3]);
                assert!(edges.insert(edge), "{edge:?} is used twice");
            }
        }
        // Each edge must be shared with a neighbour that goes along it the other way
        assert!(edges.iter().all(|&(a, b)| edges.contains(&(b, a))));
    }

    #[test]
    fn sphere_faces_point_outwards() {
        let Object { verts, faces } = sphere(5.0);
        // The signed volume is only positive if the faces point outwards
        let volume: f32 = faces
            .iter()
            .map(|face| {
                let [a, b, c] = [verts[face[0]], verts[face[1]], verts[face[2]]];
                (a.x * (b.y * c.z - b.z * c.y)
                    + a.y * (b.z * c.x - b.x * c.z)
                    + a.z * (b.x * c.y - b.y * c.x))
                    / 6.0
            })
            .sum();
        let expected = 4.0 / 3.0 * std::f32::consts::PI * 125.0;
        assert!((volume / expected - 1.0).abs() < 0.1, "{volume}");
    }

    #[test]
    fn union_contains_both_shapes() {
        let sphere = Primitive::Sphere(Sphere { radius: 2.0 }).into();
        let cuboid = Primitive::Cuboid(Cuboid::new(2.0, 2.0, 8.0)).into();
        let union = Shape::Union(Box::new(sphere), Box::new(cuboid));
        let Ok(prog) = codegen::generate(&union);

        assert_eq!(prog.bounds.to_string(), "(-2, -2, -2) to (2, 2, 8)");
        assert!(eval_distance(&prog, [-1.0, -1.0, -1.0]) < 0.0); // only in the sphere
        assert!(eval_distance(&prog, [1.0, 1.0, 6.0]) < 0.0); // only in the cuboid
        assert!(eval_distance(&prog, [-1.0, -1.0, 6.0]) > 0.0); // in neither
    }

    #[test]
    fn intersection_is_only_shared_part() {
        let sphere = Primitive::Sphere(Sphere { radius: 2.0 }).into();
        let cuboid = Primitive::Cuboid(Cuboid::new(2.0, 2.0, 8.0)).into();
        let shared = Shape::Intersection(Box::new(sphere), Box::new(cuboid));
        let Ok(prog) = codegen::generate(&shared);

        assert_eq!(prog.bounds.to_string(), "(0, 0, 0) to (2, 2, 2)");
        assert!(eval_distance(&prog, [0.5, 0.5, 0.5]) < 0.0); // in both
        assert!(eval_distance(&prog, [-1.0, -1.0, -1.0]) > 0.0); // only in the sphere
        assert!(eval_distance(&prog, [1.0, 1.0, 6.0]) > 0.0); // only in the cuboid
    }

    #[test]
    fn difference_cuts_second_from_first() {
        let cuboid = Primitive::Cuboid(Cuboid::new(4.0, 4.0, 4.0)).into();
        let sphere = Primitive::Sphere(Sphere { radius: 2.0 }).into();
        let Ok(prog) = codegen::generate(&Shape::Difference(Box::new(cuboid), Box::new(sphere)));

        assert_eq!(prog.bounds.to_string(), "(0, 0, 0) to (4, 4, 4)");
        assert!(eval_distance(&prog, [3.0, 3.0, 3.0]) < 0.0); // only in the cuboid
        assert!(eval_distance(&prog, [0.5, 0.5, 0.5]) > 0.0); // in both
        assert!(eval_distance(&prog, [-1.0, -0.5, -0.5]) > 0.0); // only in the sphere
    }

    #[test]
    fn translation_moves_shape() {
        let cuboid = Primitive::Cuboid(Cuboid::new(2.0, 4.0, 6.0)).into();
        let moved = Shape::Translation {
            shape: Box::new(cuboid),
            offset: Vertex {
                x: 10.0,
                y: -5.0,
                z: 1.0,
            },
        };
        let Ok(prog) = codegen::generate(&moved);

        assert_eq!(prog.bounds.to_string(), "(10, -5, 1) to (12, -1, 7)");
        assert!((eval_distance(&prog, [11.0, -3.0, 4.0]) + 1.0).abs() < 1e-5); // new center
        assert!(eval_distance(&prog, [1.0, 2.0, 3.0]) > 0.0); // old center
    }

    #[test]
    fn intersection_of_shapes_far_apart_is_empty() {
        let sphere: Shape = Primitive::Sphere(Sphere { radius: 1.0 }).into();
        let moved = Shape::Translation {
            shape: Box::new(sphere.clone()),
            offset: Vertex::one().scale(10.0),
        };
        let Ok(prog) = codegen::generate(&Shape::Intersection(Box::new(sphere), Box::new(moved)));

        let object = generate(&prog, 0.25);
        assert!(object.verts.is_empty() && object.faces.is_empty());
    }

    #[test]
    fn cuboid_distances() {
        let cuboid = Primitive::Cuboid(Cuboid::new(2.0, 4.0, 6.0)).into();
        let Ok(prog) = codegen::generate(&cuboid);
        for (point, expected) in [
            ([1.0, 2.0, 3.0], -1.0),   // center
            ([1.0, 0.5, 3.0], -0.5),   // inside, near a face
            ([2.0, 2.0, 3.0], 0.0),    // on a face
            ([1.0, 2.0, 8.0], 2.0),    // outside a face
            ([5.0, 8.0, 3.0], 5.0),    // outside an edge
            ([-1.0, -2.0, -2.0], 3.0), // outside a corner
        ] {
            let actual = eval_distance(&prog, point);
            assert!((actual - expected).abs() < 1e-5, "{point:?}: {actual}");
        }
    }
}
