# ADR-001: Choose Argument Parsing Library for CLI Interface

## Status
Accepted

## Date
2025-05-02

## Context
This project exposes functionality that can be used both as a CLI application and as a library (e.g., via FFI bindings).
The CLI interface is responsible for accepting input such as a directory path to scan files and may support additional flags or options in the future (e.g., toggling between modes, printing results to screen).

While the CLI interface is relatively minimal at this stage, it is expected to grow gradually.

We need a reliable and ergonomic argument parsing library to:
- Support current and future CLI input requirements.
- Provide a consistent and maintainable developer experience.
- Keep the CLI interface separate from the core application logic, which will also be reused via library bindings.

## Decision
We chose to use [`clap`](https://github.com/clap-rs/clap) as the argument parsing library.

### Alternatives Considered

- **[`argh`](https://github.com/google/argh)**: Minimal, fast compile times, derive-based. However, it lacks advanced features like subcommands or flexible validation. Better suited for very small tools.
- **[`gumdrop`](https://github.com/murarth/gumdrop)**: Lightweight and ergonomic, but less widely adopted and not as actively maintained.
- **[`structopt`](https://github.com/TeXitoi/structopt)**: Deprecated; functionality has been merged into `clap`.

`clap` is the most widely adopted option in the Rust ecosystem.
It provides powerful argument parsing, easy derive macros, and is battle-tested in many production-grade tools.
Its strong documentation, ongoing maintenance, and compatibility with related libraries like `indicatif` and `console` make it the best fit.

## Consequences
- We add a dependency on `clap`, which is slightly heavier than minimal alternatives but brings significant benefits in return.
- CLI argument parsing will be robust and maintainable even as the interface expands.
- If we later add a full-screen TUI (e.g., with [`ratatui`](https://ratatui.rs)), `clap` will remain the CLI parser — the two libraries are complementary, not conflicting.

## Related
- [https://github.com/clap-rs/clap](https://github.com/clap-rs/clap)