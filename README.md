# poly-lang

A small language for describing 3D shapes in code, which compiles to OBJ files.

```
use parts::peg;

// A box with a hole through it
def block(size: number, hole: number): solid {
    box(size, size, size) - peg(hole, size + 1)
}

let size = 10;
export block(size, 3);
export pin = peg(2.5, size) => move(15, 0, 0);
```

With `parts.poly` in the same folder:

```
def peg(radius: number, length: number): solid {
    cylinder(radius, length) => rotate(0, 90, 0)
}
```

## Usage

```
cargo run --release -- shape.poly
```

This writes `shape.obj` next to the source file. Named exports get their own file, like `shape.pin.obj`.

Use `--cell-size` to set the level of detail. Smaller is more detailed but slower, and the default is 0.25.

### Preview

To see a shape in a window that updates each time you save, without writing a mesh:

```
cargo run --release --features preview -- shape.poly --preview
```

Drag to turn, scroll to zoom, and press Tab to switch between objects.

## Language

| Shape | |
| --- | --- |
| `sphere(radius)` | |
| `box(x, y, z)` | Takes the full side lengths |
| `cylinder(radius, length)` | Runs along the x axis |

Shapes start out centered on the origin.

| Operation | |
| --- | --- |
| `move(shape, x, y, z)` | |
| `rotate(shape, x, y, z)` | In degrees, around x, then y, then z |
| `a \| b` | Union |
| `a & b` | Intersection |
| `a - b` | Difference |

`a => f(b)` is the same as `f(a, b)`, so operations can be chained.

Functions can't use variables from outside their body, so pass in what they need.

Structs, enums, loops, `if` and `match` are parsed, but can't be run yet.

## How it works

The program is evaluated into a signed distance function, which is sampled on a grid, turned into triangles with marching cubes, and simplified with [meshoptimizer](https://github.com/zeux/meshoptimizer).
