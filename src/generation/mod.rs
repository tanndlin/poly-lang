mod object;
mod simplify;
mod tri_table;
mod vertex;

pub use object::Object;
pub use simplify::simplify;
use tri_table::TRI_TABLE;
pub use vertex::{Vertex, sin_cos_degrees};

use std::mem;

use rayon::prelude::*;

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

// (lower corner, axis)
const EDGES: [(usize, usize); 12] = [
    (0, 0),
    (1, 1),
    (3, 0),
    (0, 1),
    (4, 0),
    (5, 1),
    (7, 0),
    (4, 1),
    (0, 2),
    (1, 2),
    (2, 2),
    (3, 2),
];

/// Marks a grid edge that has no vertex yet
const NONE: usize = usize::MAX;

/// The points that the shape is sampled at
pub struct Grid {
    min: Vertex,
    cell_size: f32,
    nx: usize,
    ny: usize,
    nz: usize,
    /// The distance to the shape from each point
    dist: Vec<f32>,
}

impl Grid {
    fn idx(&self, [x, y, z]: [usize; 3]) -> usize {
        x + self.nx * (y + self.ny * z)
    }

    #[allow(clippy::cast_precision_loss)]
    fn position(&self, [x, y, z]: [usize; 3]) -> Vertex {
        Vertex {
            x: self.min.x + x as f32 * self.cell_size,
            y: self.min.y + y as f32 * self.cell_size,
            z: self.min.z + z as f32 * self.cell_size,
        }
    }

    /// Where the surface crosses `edge`
    fn crossing(&self, edge: GridEdge) -> Vertex {
        let a = edge.point;
        let mut b = a;
        b[edge.axis] += 1;
        lerp_edge(
            self.position(a),
            self.position(b),
            self.dist[self.idx(a)],
            self.dist[self.idx(b)],
        )
    }
}

/// The edge of the grid going from `point` to the next point along `axis`
#[derive(Clone, Copy)]
struct GridEdge {
    point: [usize; 3],
    axis: usize,
}

/// Samples the distance to the shape on a grid. `cell_size` is the distance between samples and
/// must be positive. Smaller is more detailed, but slower
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
#[must_use]
pub fn sample(prog: &SDFProgram, cell_size: f32) -> Grid {
    // Pad by a cell so that there are always points outside the shape
    let mut bounds = prog.bounds.clone();
    bounds.min -= Vertex::one().scale(cell_size);
    bounds.max += Vertex::one().scale(cell_size);

    let nx = ((bounds.max.x - bounds.min.x) / cell_size).ceil() as usize + 1;
    let ny = ((bounds.max.y - bounds.min.y) / cell_size).ceil() as usize + 1;
    let nz = ((bounds.max.z - bounds.min.z) / cell_size).ceil() as usize + 1;

    let mut grid = Grid {
        min: bounds.min,
        cell_size,
        nx,
        ny,
        nz,
        dist: vec![],
    };
    grid.dist = (0..nx * ny * nz)
        .into_par_iter()
        .map(|i| {
            // The inverse of `Grid::idx`
            let Vertex { x, y, z } = grid.position([i % nx, i / nx % ny, i / (nx * ny)]);
            eval_distance(prog, [x, y, z])
        })
        .collect();

    grid
}

/// Meshes the surface of the shape that `grid` was sampled from, using marching cubes
#[must_use]
pub fn march(grid: &Grid) -> Object {
    let &Grid { nx, ny, nz, .. } = grid;

    // Goes along x first, then y, then z, to read the distances in the order they're stored.
    // Collected in order, so that the mesh is the same every time
    let layers: Vec<Vec<[GridEdge; 3]>> = (0..nz - 1)
        .into_par_iter()
        .map(|z| {
            (0..ny - 1)
                .flat_map(|y| (0..nx - 1).flat_map(move |x| march_cell(grid, [x, y, z])))
                .collect()
        })
        .collect();

    let mut verts = vec![];
    let mut faces = Vec::with_capacity(layers.iter().map(Vec::len).sum());
    // The index in `verts` of the vertex on each grid edge, so that cells can share them.
    // Each point owns three edges, going from it along x, y and z. A layer of cells only uses
    // edges owned by the points below and above it, so those are all that's kept
    let mut below = vec![NONE; 3 * nx * ny];
    let mut above = below.clone();
    for (z, tris) in layers.into_iter().enumerate() {
        for tri in tris {
            let face = tri.map(|edge| {
                let [px, py, pz] = edge.point;
                let vert_at = if pz == z { &mut below } else { &mut above };
                let slot = &mut vert_at[3 * (px + nx * py) + edge.axis];
                if *slot == NONE {
                    *slot = verts.len();
                    verts.push(grid.crossing(edge));
                }
                *slot
            });
            faces.push(face.to_vec());
        }
        mem::swap(&mut below, &mut above);
        above.fill(NONE);
    }

    Object { verts, faces }
}

/// The triangles of the surface inside the cell whose lowest corner is `[x, y, z]`. Each corner of
/// a triangle is given as the grid edge it lies on, so that cells don't depend on each other
fn march_cell(grid: &Grid, [x, y, z]: [usize; 3]) -> impl Iterator<Item = [GridEdge; 3]> {
    let corners = CORNERS.map(|[cx, cy, cz]| [x + cx, y + cy, z + cz]);

    let mut case = 0;
    for (i, corner) in corners.iter().enumerate() {
        if grid.dist[grid.idx(*corner)] < 0.0 {
            case |= 1 << i;
        }
    }

    // Last two swapped so that the faces point outwards
    TRI_TABLE[case]
        .as_chunks::<3>()
        .0
        .iter()
        .map(move |&[a, b, c]| {
            [a, c, b].map(|edge| {
                let (corner, axis) = EDGES[edge];
                GridEdge {
                    point: corners[corner],
                    axis,
                }
            })
        })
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
        evaluation::{Cuboid, Cylinder, Primitive, Shape, Sphere},
    };

    fn sphere(radius: f32) -> Object {
        let Ok(prog) = codegen::generate(&Primitive::Sphere(Sphere { radius }).into());
        march(&sample(&prog, 0.25))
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

        assert_eq!(prog.bounds.to_string(), "(-2, -2, -4) to (2, 2, 4)");
        assert!(eval_distance(&prog, [-1.5, 0.0, 0.0]) < 0.0); // only in the sphere
        assert!(eval_distance(&prog, [0.0, 0.0, 3.0]) < 0.0); // only in the cuboid
        assert!(eval_distance(&prog, [-1.5, 0.0, 3.0]) > 0.0); // in neither
    }

    #[test]
    fn intersection_is_only_shared_part() {
        let sphere = Primitive::Sphere(Sphere { radius: 2.0 }).into();
        let cuboid = Primitive::Cuboid(Cuboid::new(2.0, 2.0, 8.0)).into();
        let shared = Shape::Intersection(Box::new(sphere), Box::new(cuboid));
        let Ok(prog) = codegen::generate(&shared);

        assert_eq!(prog.bounds.to_string(), "(-1, -1, -2) to (1, 1, 2)");
        assert!(eval_distance(&prog, [0.5, 0.5, 0.5]) < 0.0); // in both
        assert!(eval_distance(&prog, [-1.5, 0.0, 0.0]) > 0.0); // only in the sphere
        assert!(eval_distance(&prog, [0.0, 0.0, 3.0]) > 0.0); // only in the cuboid
    }

    #[test]
    fn difference_cuts_second_from_first() {
        let cuboid = Primitive::Cuboid(Cuboid::new(4.0, 4.0, 4.0)).into();
        let sphere = Primitive::Sphere(Sphere { radius: 2.5 }).into();
        let Ok(prog) = codegen::generate(&Shape::Difference(Box::new(cuboid), Box::new(sphere)));

        assert_eq!(prog.bounds.to_string(), "(-2, -2, -2) to (2, 2, 2)");
        assert!(eval_distance(&prog, [1.8, 1.8, 1.8]) < 0.0); // only in the cuboid
        assert!(eval_distance(&prog, [0.5, 0.5, 0.5]) > 0.0); // in both
        assert!(eval_distance(&prog, [2.2, 0.0, 0.0]) > 0.0); // only in the sphere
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

        assert_eq!(prog.bounds.to_string(), "(9, -7, -2) to (11, -3, 4)");
        assert!((eval_distance(&prog, [10.0, -5.0, 1.0]) + 1.0).abs() < 1e-5); // new center
        assert!(eval_distance(&prog, [0.0, 0.0, 0.0]) > 0.0); // old center
    }

    fn rotate(shape: impl Into<Shape>, x: f32, y: f32, z: f32) -> Shape {
        Shape::Rotation {
            shape: Box::new(shape.into()),
            degrees: Vertex { x, y, z },
        }
    }

    #[test]
    fn quarter_turns_are_exact() {
        let cuboid = Primitive::Cuboid(Cuboid::new(2.0, 4.0, 6.0));
        for ([x, y, z], expected) in [
            ([90.0, 0.0, 0.0], "(-1, -3, -2) to (1, 3, 2)"),
            ([0.0, -90.0, 0.0], "(-3, -2, -1) to (3, 2, 1)"),
            ([0.0, 0.0, 450.0], "(-2, -1, -3) to (2, 1, 3)"),
        ] {
            let Ok(prog) = codegen::generate(&rotate(cuboid.clone(), x, y, z));
            assert_eq!(prog.bounds.to_string(), expected);
        }
    }

    #[test]
    fn rotation_is_counterclockwise_around_each_axis() {
        let sphere_at = |x, y, z| Shape::Translation {
            shape: Box::new(Primitive::Sphere(Sphere { radius: 1.0 }).into()),
            offset: Vertex { x, y, z },
        };
        let diagonal = 50.0f32.sqrt();
        for (shape, center) in [
            (
                rotate(sphere_at(0.0, 10.0, 0.0), 45.0, 0.0, 0.0),
                [0.0, diagonal, diagonal],
            ),
            (
                rotate(sphere_at(0.0, 0.0, 10.0), 0.0, 45.0, 0.0),
                [diagonal, 0.0, diagonal],
            ),
            (
                rotate(sphere_at(10.0, 0.0, 0.0), 0.0, 0.0, 45.0),
                [diagonal, diagonal, 0.0],
            ),
            // y to z, then z to x, then x to y
            (
                rotate(sphere_at(0.0, 10.0, 0.0), 90.0, 90.0, 90.0),
                [0.0, 10.0, 0.0],
            ),
        ] {
            let Ok(prog) = codegen::generate(&shape);
            let distance = eval_distance(&prog, center);
            assert!((distance + 1.0).abs() < 1e-5, "{center:?}: {distance}");
        }
    }

    #[test]
    fn rotated_mesh_stays_inside_bounds() {
        let cuboid = Primitive::Cuboid(Cuboid::new(2.0, 4.0, 6.0));
        let degrees = Vertex {
            x: 20.0,
            y: 35.0,
            z: -50.0,
        };
        let Ok(prog) = codegen::generate(&rotate(cuboid, degrees.x, degrees.y, degrees.z));

        // The corners of the box are on the surface, and touch the bounds
        let corner = Vertex {
            x: 1.0,
            y: -2.0,
            z: 3.0,
        }
        .rotate(degrees);
        let distance = eval_distance(&prog, [corner.x, corner.y, corner.z]);
        assert!(distance.abs() < 1e-5, "{distance}");

        let object = march(&sample(&prog, 0.25));
        assert_ne!(object.verts, []);
        for vert in object.verts {
            assert_eq!(vert.min(prog.bounds.min), prog.bounds.min);
            assert_eq!(vert.max(prog.bounds.max), prog.bounds.max);
        }
    }

    #[test]
    fn intersection_of_shapes_far_apart_is_empty() {
        let sphere: Shape = Primitive::Sphere(Sphere { radius: 1.0 }).into();
        let moved = Shape::Translation {
            shape: Box::new(sphere.clone()),
            offset: Vertex::one().scale(10.0),
        };
        let Ok(prog) = codegen::generate(&Shape::Intersection(Box::new(sphere), Box::new(moved)));

        let object = march(&sample(&prog, 0.25));
        assert!(object.verts.is_empty() && object.faces.is_empty());
    }

    #[test]
    fn cylinder_distances() {
        let cylinder = Primitive::Cylinder(Cylinder {
            radius: 2.0,
            length: 10.0,
        });
        let Ok(prog) = codegen::generate(&cylinder.into());

        assert_eq!(prog.bounds.to_string(), "(-5, -2, -2) to (5, 2, 2)");
        for (point, expected) in [
            ([0.0, 0.0, 0.0], -2.0), // center
            ([4.5, 0.0, 0.0], -0.5), // inside, near an end
            ([0.0, 1.2, 1.6], 0.0),  // on the curved side
            ([0.0, 3.0, -4.0], 3.0), // outside the curved side
            ([-7.0, 0.0, 0.0], 2.0), // outside an end
            ([8.0, 3.6, 4.8], 5.0),  // outside a rim
        ] {
            let actual = eval_distance(&prog, point);
            assert!((actual - expected).abs() < 1e-5, "{point:?}: {actual}");
        }
    }

    #[test]
    fn cuboid_distances() {
        let cuboid = Primitive::Cuboid(Cuboid::new(2.0, 4.0, 6.0)).into();
        let Ok(prog) = codegen::generate(&cuboid);
        for (point, expected) in [
            ([0.0, 0.0, 0.0], -1.0),   // center
            ([0.0, -1.5, 0.0], -0.5),  // inside, near a face
            ([1.0, 0.0, 0.0], 0.0),    // on a face
            ([0.0, 0.0, 5.0], 2.0),    // outside a face
            ([4.0, 6.0, 0.0], 5.0),    // outside an edge
            ([-2.0, -4.0, -5.0], 3.0), // outside a corner
        ] {
            let actual = eval_distance(&prog, point);
            assert!((actual - expected).abs() < 1e-5, "{point:?}: {actual}");
        }
    }
}
