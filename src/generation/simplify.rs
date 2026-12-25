use std::collections::{BTreeMap, HashMap};

use meshopt::{SimplifyOptions, simplify_decoder};
use rayon::prelude::*;

use crate::generation::{Object, Vertex};

/// Roughly how far each pass may move the surface, as a fraction of the cell size
const MAX_ERROR: f32 = 0.1;

/// The width of the first pass's chunks, in cells
const CHUNK_CELLS: f32 = 32.0;

/// How much wider the chunks get after each pass
const CHUNK_GROWTH: f32 = 1.5;

type Triangle = [u32; 3];

/// Removes the triangles that aren't needed to describe the surface, such as those splitting up
/// flat areas. The faces must be triangles, made from a grid with cells of `cell_size`
#[must_use]
pub fn simplify(object: &Object, cell_size: f32) -> Object {
    let (positions, mut tris) = weld(object);
    let max_error = cell_size * MAX_ERROR;

    // meshopt's rounding errors grow with the size of the mesh and the number of triangles merged.
    // On a big mesh they go over `max_error`, which stops it from simplifying even flat areas. So
    // start with small chunks, leaving few triangles by the time that the chunks are big
    let size = size(&positions);
    let mut chunk_size = cell_size * CHUNK_CELLS;
    let mut offset = 0.0;
    while chunk_size < size {
        tris = simplify_chunks(&positions, &tris, chunk_size, offset, max_error);
        chunk_size *= CHUNK_GROWTH;
        // The edges of chunks can't be simplified, so move them somewhere else each time
        offset = 0.5 - offset;
    }
    tris = simplify_chunk(&positions, &tris, max_error);

    // Most vertices are now unused, so only keep the ones that aren't
    let mut verts = vec![];
    let mut new_index = vec![None; positions.len()];
    let faces = tris
        .iter()
        .map(|tri| {
            tri.iter()
                .map(|&i| {
                    *new_index[i as usize].get_or_insert_with(|| {
                        let [x, y, z] = positions[i as usize];
                        verts.push(Vertex { x, y, z });
                        verts.len() - 1
                    })
                })
                .collect()
        })
        .collect();

    Object { verts, faces }
}

/// The length of the longest side of the box around `positions`
fn size(positions: &[[f32; 3]]) -> f32 {
    (0..3)
        .map(|axis| {
            let along_axis = positions.iter().map(|position| position[axis]);
            let max = along_axis.clone().fold(f32::NEG_INFINITY, f32::max);
            max - along_axis.fold(f32::INFINITY, f32::min)
        })
        .fold(0.0, f32::max)
}

/// Splits the mesh into cubes that are `chunk_size` wide, and simplifies each one on its own.
/// `offset` moves the cubes along every axis, as a fraction of their size
fn simplify_chunks(
    positions: &[[f32; 3]],
    tris: &[Triangle],
    chunk_size: f32,
    offset: f32,
    max_error: f32,
) -> Vec<Triangle> {
    // Sorted, so that the mesh is the same every time
    let mut chunks: BTreeMap<[i32; 3], Vec<Triangle>> = BTreeMap::new();
    for tri in tris {
        let [a, b, c] = tri.map(|i| positions[i as usize]);
        #[allow(clippy::cast_possible_truncation)]
        let chunk = [0, 1, 2].map(|axis| {
            let center = (a[axis] + b[axis] + c[axis]) / 3.0;
            (center / chunk_size + offset).floor() as i32
        });
        chunks.entry(chunk).or_default().push(*tri);
    }

    let chunks: Vec<_> = chunks.into_values().collect();
    chunks
        .par_iter()
        .flat_map_iter(|tris| simplify_chunk(positions, tris, max_error))
        .collect()
}

/// Simplifies part of a mesh. Vertices on its border stay in place, so that it still lines up with
/// the parts around it
fn simplify_chunk(positions: &[[f32; 3]], tris: &[Triangle], max_error: f32) -> Vec<Triangle> {
    // Only give meshopt the vertices in this chunk, since it goes through all that it's given
    let mut used = vec![];
    let mut new_index = HashMap::new();
    let indices: Vec<u32> = tris
        .as_flattened()
        .iter()
        .map(|&i| {
            *new_index.entry(i).or_insert_with(|| {
                used.push(i);
                u32::try_from(used.len() - 1).expect("too many vertices")
            })
        })
        .collect();
    let used_positions: Vec<_> = used.iter().map(|&i| positions[i as usize]).collect();

    // Aims for no triangles at all, so that only the error limits how many are removed
    let simplified = simplify_decoder(
        &indices,
        &used_positions,
        0,
        max_error,
        SimplifyOptions::ErrorAbsolute | SimplifyOptions::LockBorder,
        None,
    );
    simplified
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| tri.map(|i| used[i as usize]))
        .collect()
}

/// Merges vertices at the same position, and drops the triangles that this leaves without an area.
/// Marching cubes makes these when the surface goes exactly through a grid point, and they would
/// otherwise look like seams that can't be simplified
fn weld(object: &Object) -> (Vec<[f32; 3]>, Vec<Triangle>) {
    let mut positions = vec![];
    let mut seen = HashMap::new();
    let welded: Vec<u32> = object
        .verts
        .iter()
        .map(|&Vertex { x, y, z }| {
            // Adding 0 turns -0 into 0, so that they have the same bits
            let position = [x, y, z].map(|v| v + 0.0);
            *seen.entry(position.map(f32::to_bits)).or_insert_with(|| {
                positions.push(position);
                u32::try_from(positions.len() - 1).expect("too many vertices")
            })
        })
        .collect();

    let tris = object
        .faces
        .iter()
        .map(|face| [welded[face[0]], welded[face[1]], welded[face[2]]])
        .filter(|[a, b, c]| a != b && b != c && c != a)
        .collect();

    (positions, tris)
}
