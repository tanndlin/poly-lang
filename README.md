# poly-lang

Compiles a programming language to OBJ files

```
cargo run --release -- shape.poly
```

To see a shape in a window that updates each time you save, without writing a mesh:

```
cargo run --release --features preview -- shape.poly --preview
```

Drag to turn, scroll to zoom, and press Tab to switch between objects.
