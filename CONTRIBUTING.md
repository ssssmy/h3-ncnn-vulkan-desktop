# Contributing to H3 Studio

Thanks for helping improve this beginner-friendly desktop client for
[h3-ncnn-vulkan](https://github.com/nihui/h3-ncnn-vulkan).

## Ground rules

- Keep changes focused. Prefer small pull requests over large mixed patches.
- Do not commit secrets, tokens, API keys, or personal model/cache paths.
- Do not vendor MiniMax-H3 model weights in this repository.
- Match existing module boundaries: UI stays in `src/`, native logic in `src-tauri/`.
- Document user-visible behavior changes in `README.md` when needed.

## Development setup

1. Install [Node.js](https://nodejs.org/) 20+ and [Rust](https://rustup.rs/) stable.
2. On Windows, install Visual Studio Build Tools with the MSVC C++ workload.
3. Install frontend dependencies:

```bash
npm install
```

4. Run the desktop app in development mode:

```bash
npm run tauri dev
```

## Code style

### Rust

- Format with `cargo fmt`.
- Lint with `cargo clippy --all-targets -- -D warnings` before opening a PR.
- Prefer explicit error types (`thiserror` / `anyhow`) over panics in library code.
- Keep command construction and process spawning in dedicated modules.
- Never shell out with unsanitized user input concatenated into a single string.

### TypeScript / React

- Prefer TypeScript strict mode.
- Keep renderer code free of Node/Tauri internals; talk through `@tauri-apps/api`.
- Avoid introducing heavy UI frameworks unless there is a clear maintenance win.

### Commits

Use concise, imperative commit messages:

```text
feat: add T2VA generation form
fix: surface engine download failures
docs: clarify model license boundaries
```

## Pull request checklist

- [ ] `npm run typecheck` passes
- [ ] `cargo fmt --check` passes in `src-tauri`
- [ ] `cargo clippy --all-targets -- -D warnings` passes in `src-tauri`
- [ ] README / NOTICE updated if dependencies or licensing changed
- [ ] No model weights, large binaries, or secrets included

## Security reports

Please see [SECURITY.md](SECURITY.md).
