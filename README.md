# symx

`symx` is a **TypeScript symbol extractor** for installed npm libraries or local packages.

It answers three practical questions about a package:

- What does it export (with documentation)?
- What is the canonical declaration of one symbol?
- How well documented is the public surface, and where is a symbol implemented?

## Get Started

```
symx list <pkg>              # discovers all public surface
symx read <pkg> <symbol>...  # prints canonical declaration
symx path <pkg> [symbol...]  # locate package or symbols
symx scan <pkg> [--min <n>]  # --min: integer 0-100
```

## Development

```
cargo +nightly fmt
cargo clippy
cargo test
```
