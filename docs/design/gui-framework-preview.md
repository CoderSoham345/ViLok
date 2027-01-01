# ViLok GUI framework: first interactive slice

**Experimental, not released:** this is a Rust implementation of the window model in the [desktop design](desktop-apps.md), with an interactive browser host. Ordinary ViLok files still cannot open a window. The example descriptor is Rust, not a second parser disguised as the language.

## Try the calculator

Use the repository's pinned wasm-bindgen CLI (0.2.131) and Rust wasm32-unknown-unknown target, as for the playground. From the repository root:

```sh
cargo run --locked --bin vilok-web -- gui-preview-build
cargo run --locked --bin vilok-web -- gui-preview-serve
```

Open http://127.0.0.1:4175/ on the same machine. Enter 0.1 and 0.2 and press **Add**: the result should be 0.3, not a rounded binary float. Press **Subtract**: -0.1. Replace an input with letters: the next press should identify the invalid box and leave the previous answer intact. Tab to a button and press Enter or Space. Shrink the window: controls wrap in reading order. Use the Greeter link to try a second scene with text input and a text-bound greeting, or the Unit converter link to try exact-decimal length and temperature conversions executed directly by approved ViLok source (`examples/unit-converter-app.vilok`); all three scenes share the same host unchanged. Stop the local server with Ctrl+C. This does not publish or modify the playground.

## What application authors own

A scene has a typed window description (controls, names and actions) and a vertical list of rows of control IDs. Put one control in a row for a column entry, or several for a horizontal group. Use the calculator or unit converter in `src/gui_layout_prototype.rs` as complete descriptors powered by the bounded, reusable `Action::RunVilok` bridge (`examples/calculator-app.vilok` and `examples/unit-converter-app.vilok`). A control appears exactly once, in declaration order. Binding uses IDs rather than rendered label text. The reusable browser mount consumes a scene; checked ViLok source executes under fixed host budgets with no new runtime privileges.

The frame pass takes a logical viewport width and returns one rectangle per control and total height. The synthetic metrics are 56 units high with a caller-specified 0–64 gap. Minimum widths are 144 for inputs, 96 for outputs, 88 for buttons. Within a row, cells share the available width; surplus units go to earlier cells. When the next control cannot fit, start the next line. Width must be 1–8192 and large enough for each control individually. Empty/missing, duplicate or reordered controls are rejected. The existing 32-control event model bounds the description. For long text or zoom, the browser treats calculated line heights as minimums, not a clipping boundary.

Tab and accessibility order come from DOM declaration order. Inputs and outputs have explicit labels; validation names the field, sets aria-invalid and uses an alert region. The page uses the browser's buttons, text inputs, focus indicator and system colours, not canvas hit targets. Keyboard and browser accessibility-tree checks are useful but aren't equivalent to testing with Narrator.

## Windows backend and language integration

Keep **public API ownership** in ViLok and let a host implement the actual controls. A Windows adapter should translate the *same* control IDs and typed events to native edit boxes, buttons and a readable output. Before choosing a Rust toolkit, prove keyboard order, system scaling, high contrast, accessibility names and output announcements with Narrator, packaged footprint, and clean shutdown. Do not choose a toolkit solely because it can draw a button. A native toolkit and its transitive dependencies need separate review and approval.

Next: settle the proposed `window`/`when` wording; lower approved source to an owned checked descriptor with source diagnostics; then connect an explicitly enabled Windows host. Keep ordinary run/check and untrusted web execution free of desktop capabilities. Neither the current preview nor #205 grants windows, files, network, clipboard, subprocesses or arbitrary callbacks to ViLok scripts. No interpreter or package changes are needed to experiment with the browser host.

## Checks

```sh
cargo test --locked --test gui_layout_prototype --test window_prototype
cargo clippy --manifest-path web-ui/Cargo.toml --locked --features gui-preview --target wasm32-unknown-unknown -- -D warnings
```

With the preview server running, optionally install Python Playwright separately and run `python scripts/check-gui-preview.py` with an installed Chrome browser. The smoke test uses an isolated headless browser, synthetic input and loopback requests only.
