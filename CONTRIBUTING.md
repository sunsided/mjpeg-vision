# Contributing

Run `task ci` before you propose a change. It needs [Task](https://taskfile.dev/), `cargo-deny`, `typos` and `uvx`. `task` alone lists every command.

## Code style

- Every item has a doc comment, private items included.
- No `mod.rs`: use `foo.rs` plus `foo/`.
- No `// ----` separator comments. Split the file into modules instead.
- Functions stay small. `clippy::pedantic` must pass. If a lint is wrong in one place, use `#[expect(lint, reason = "...")]` there, never `#[allow]`.
- No unsafe code.

## Numerics

- Check equations against the cited paper, not a secondary source.
- Tests compare with analytic ground truth first. A result that misses its tolerance by orders of magnitude is a bug; do not loosen the tolerance.
- Every linear operator has a test that its adjoint is exact.

## Patents

Every method has an entry in `PATENTS.md`. Add one before you implement a new method. Nothing with the status "Review required" or "On hold" is released.

## Commits

Subjects use the imperative mood ("Add the angular spectrum propagator"), up to 72 characters. The body explains why.

## License

Contributions are licensed under EUPL-1.2 OR MIT OR Apache-2.0, the same terms as the project.
