# Development conventions

## Architecture

- Keep Tauri commands focused on IPC, state access, background execution and events.
- Put reusable behavior in the existing feature crates. Those crates must not depend on Tauri.
- Extract modules around responsibilities, rather than adding generic repository/service layers or traits with only one implementation.
- Keep filesystem and process work off the UI thread. Do not hold locks across awaits or external operations.
- Use enums for meaningful state transitions and keep ownership explicit. Introduce abstractions when they solve an existing problem.

## Comments

- Prefer clear names and straightforward code over comments narrating statements.
- Keep comments explaining invariants, concurrency, platform workarounds, safety and non-obvious decisions.
- Keep useful public API documentation: purpose, usage, errors, panics and safety contracts. Do not document every private helper just to meet a quota.
- Remove stale comments and commented-out code. Read comments in context before deleting them.
- Lint exceptions need a concrete reason. Linters cannot judge whether prose adds useful context; review that manually.

## Interface text

- Use sentence case for UI labels and headings. Preserve product names, acronyms and necessary technical notation.
- Do not force labels to uppercase with CSS or string transformations for decoration.
- Keep Rust and TypeScript identifiers in their language's normal conventions.
- Preserve visible keyboard focus when fixing mouse focus artifacts.

## Tests and checks

- Test critical behavior, regressions, data integrity, cancellation, failure recovery and important external boundaries.
- Do not add tests for trivial helpers, static wording, styling or implementation details solely to raise coverage.
- Keep existing tests unless they are redundant, obsolete or actively obstruct a better design; assess them individually.
- Run relevant checks for each change. `make check` is the repository's full validation command; live tests contact real services and are separate.
- Use rustfmt, Clippy, ESLint, Prettier and TypeScript checks for mechanical rules.

References: [Google code review guidance](https://google.github.io/eng-practices/review/reviewer/looking-for.html), [Rust API documentation guidelines](https://rust-lang.github.io/api-guidelines/documentation.html), [Tauri state management](https://v2.tauri.app/develop/state-management/).
