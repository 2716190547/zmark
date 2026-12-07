---
title: Build from source
description: Build and run ZMark with Cargo.
tableOfContents: false
---

`rust-toolchain.toml` pins Rust `1.100.0`, so `rustup` selects it automatically.

```sh
git clone https://github.com/2716190547/zmark.git
cd zmark
cargo run -p zmark_app
```

Linux needs the Wayland, X11, and fontconfig development libraries. The exact package list is in [`build-desktop.yml`](https://github.com/2716190547/zmark/blob/dev/.github/workflows/build-desktop.yml).

Install a local macOS bundle into `/Applications`:

```sh
./scripts/bundle_macos.sh --install
```

ZMark is dual-licensed under MIT or Apache-2.0.
