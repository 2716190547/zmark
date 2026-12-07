---
title: 从源码构建
description: 使用 Cargo 构建并运行 ZMark。
tableOfContents: false
---

`rust-toolchain.toml` 固定了 Rust `1.100.0`，`rustup` 会自动选用。

```sh
git clone https://github.com/2716190547/zmark.git
cd zmark
cargo run -p zmark_app
```

Linux 需要安装 Wayland、X11 和 fontconfig 开发库，完整包列表见 [`build-desktop.yml`](https://github.com/2716190547/zmark/blob/dev/.github/workflows/build-desktop.yml)。

在 macOS 上构建并安装到 `/Applications`：

```sh
./scripts/bundle_macos.sh --install
```

ZMark 以 MIT 或 Apache-2.0 双许可证发布。
