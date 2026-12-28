# 版本与发布

当前稳定版为 **0.2.23**，升级至官方 GPUI 0.3.0 / `gpui-component` 1.1.0，新增侧边栏与分屏比例记忆、可选自动滚动、显示帧驱动的滚动动画、跨平台正文辅助功能与第三方划词取词支持、本地 SVG 现代 CSS 归一化，并优化图文混排选区、编辑器局部更新、后台磁盘检查提示与 Windows 路径显示。详见 [v0.2.23 发布说明](v0.2.23.md)。

本版已包含 [v0.2.23-beta.4](v0.2.23-beta.4.md)、[v0.2.23-beta.3](v0.2.23-beta.3.md)、[v0.2.23-beta.2](v0.2.23-beta.2.md) 与 [v0.2.23-beta.1](v0.2.23-beta.1.md) 的功能。历史稳定版见 [v0.2.22](v0.2.22.md) 和 [v0.2.21](v0.2.21.md)。

当前测试版 [v0.2.24-beta.2](v0.2.24-beta.2.md) 改善大尺寸 SVG 在灯箱中的清晰度，拖动和缩放时定时更新可见区域。包含 [v0.2.24-beta.1](v0.2.24-beta.1.md) 的大图、draw.io 和侧边栏改进。

从 0.2.13 起，安装包、签名更新清单和发布说明统一发布在公开源码仓库 [`2716190547/zmark` 的 Releases](https://github.com/2716190547/zmark/releases)。历史版本的发行位置和旧客户端的升级路径见 [ADR 0038](../adr/0038-move-releases-into-the-source-repository.md)。`dev` 是当前开发分支，Release 标签由 `scripts/release.sh` 固定到实际构建的已推送 source commit。

## 版本来源

- `crates/zmark_app/Cargo.toml`、`crates/zmark_core/Cargo.toml`、`crates/release_tool/Cargo.toml` 和对应的 `Cargo.lock` 项使用同一版本。
- About 从 app 的 `CARGO_PKG_VERSION` 读取；macOS `Info.plist`、CI 安装包名和 Windows NSIS `VERSION` 从 app manifest 生成，无需另改常量。
- 同步中英文 README 的当前版本和说明链接；新增 `docs/releases/v<version>.md`。历史计划、历史测量和第三方依赖版本不随应用版本替换。
- **官网（GitHub Pages）**：`website/src/lib/release.ts` 在 Astro 构建期自动读取 `crates/zmark_app/Cargo.toml` 的版本号生成默认标签与各平台安装包直链，客户端再通过 GitHub Latest API 渐进增强；`website/` 仅在合并推送到 `master` 时部署。
- `rust-toolchain.toml` 与 CI 固定 Rust 1.100.0；使用 rustup 的 Cargo，避免 PATH 中旧 Cargo 覆盖工具链选择。

## 验证与推送

本机体验迭代按用户约定直接构建安装。准备推送构建更新时，完成自行审查、提交最终候选，并运行一次完整门禁。

```sh
./scripts/full_gate.sh
```

门禁覆盖 rustfmt 格式检查、workspace 测试、串行的 Phase H/I 六目标及 rename 检查。需要本机验收包时可加 `--bundle`。脚本通过后记录当前提交，供同一工作区的发布命令复用。门禁通过后推送至 `dev`（按用户指令同步合入 `master`）。GitHub Actions `build-desktop` 生成一份覆盖三个平台的第三方许可证声明，原生文件系统检查和打包分别运行并各自缓存，所有任务通过后该 run 才可用于发布。

## 公开发行

在该提交的工作区运行发布命令，传入成功的 `build-desktop` run ID。

```sh
# 三平台均取自 CI run
./scripts/release.sh <version> <build-desktop-run-id>

# macOS 由本机 arm64 直接构建（复用 CI 的 ZMark-licenses），Linux 与 Windows 取自 CI run
./scripts/release.sh --local-macos <version> <build-desktop-run-id>
```

脚本核对 CI 提交和本地 `HEAD`，复用该提交的门禁记录（缺少有效记录时自动运行完整门禁）。默认模式下载三平台单一构建产物（`macos.zip`、`setup.exe`、`linux-x86_64.deb`）；`--local-macos` 模式要求本机为 macOS `arm64`，在确认 CI 的 `licenses`、Linux 与 Windows 任务全部通过且没有任何任务失败后（无需等待仍在排队或运行中的 macOS CI 任务），下载 `ZMark-licenses`、`setup.exe` 与 `linux-x86_64.deb`，再用 `ZMARK_PACKAGED_LICENSES` 调用 `scripts/bundle_macos.sh` 生成 `target/bundle/ZMark.app` 并打包 `macos.zip`，保证三平台内置完全一致的第三方许可证声明。`build-desktop.yml` 默认仍保留三平台 CI 构建，确保日常推送 `dev` 继续覆盖 macOS 校验。macOS ZIP 的签名和版本在本机核验后，由本机从已验签的 `ZMark.app` 打包并校验 DMG（若复用旧 CI run 中已存在的 DMG 则直接沿用）；Linux `.tar.gz` 与 `SHA256SUMS-linux` 在本机由 `scripts/deb_to_tarball.py` 从 `.deb` 无损拆包生成（旧 CI run 已存在时直接复用）。脚本在本机计算 macOS ZIP 和 Windows 安装包的 SHA-256 并签名两份更新清单。创建 GitHub Release 后，用 API 按名称确认全部九个资产已经上传。

默认发布到 `2716190547/zmark`。发布说明默认读取 `docs/releases/v<version>.md`，可用 `ZMARK_RELEASE_NOTES` 指定文件。签名密钥保留在仓库外，禁止输出或提交。

Beta 版本号采用 `X.Y.Z-beta.N`。发布命令将其标记为 GitHub 预发行版，并更新 `beta` 标签下的 `beta.json` 和 `beta-windows.json`。已开启「接收 Beta 测试版更新」的 macOS 和 Windows 客户端会检查 Beta 和稳定版并选择较新的可用版本。Gitee 镜像同步稳定版。

DMG 与 Linux 包由 GitHub 提供。发布记录须分别写明 source commit、CI run、各测试结果、GitHub 资产条目和 Gitee 镜像结果。Windows/Linux 桌面体验需在对应平台实机验收。

### Gitee 镜像发布规范

从下一次稳定版起，由发布机优先同步 `zeng_sc/zmark-releases`，GitHub Actions 负责补传缺失文件。

1. **发布机接手。** GitHub 正式版公开且资产核对通过后，等 `.github/workflows/mirror-gitee.yml` 的发布触发任务出现。发布机具备上传条件时，若同一版本的任务正在排队或运行，先取消并确认它已结束，再开始本机上传。若任务已完成，先用 Gitee API 核对现有资产。
2. **只上传缺失资产。** 优先使用发布机上已有的 GitHub 发布原件。如果发布脚本的临时目录已清理，确认 GitHub 最新稳定版就是本次发布的版本后，可在发布机凭 `GITEE_TOKEN` 运行 `python3 -u .github/scripts/mirror-gitee.py`，由脚本下载并补传缺失文件。先通过 Gitee API 确认 macOS ZIP 和 Windows 安装包齐全，再上传原始的 `latest.json` 和 `latest-windows.json`。请求报错后先查 API，确认文件仍缺失再重试。
3. **由 Actions 补传。** 发布机缺少凭据时，交给发布触发的镜像任务。若本机中断或上传失败，等本机上传结束后再手动触发工作流补传，定时任务也会补齐缺失文件。工作流使用仓库 Secret `GITEE_RELEASE_TOKEN`。
4. **核对并记录耗时。** 以 Gitee 最新版 API 返回正式版标签和四项资产齐全为同步完成。记录从 GitHub 公开到镜像齐全的总耗时、两个安装包各自的上传耗时和重试原因。排查慢上传时同时记录上传字节数、平均上传速率和首字节响应时间，以区分传输停滞与等待响应。GitHub 发布结果与 Gitee 同步结果分别记录。

`v0.2.17` 从 GitHub 正式版公开到确认 Gitee 四项资产齐全约 21 分钟。Actions 从开始下载到开始上传约 3 秒，Windows 安装包上传耗时 4 分 40 秒，macOS ZIP 首次上传在 15 分钟后超时。取消远端任务后，本机补传同一份 ZIP 耗时 15 秒，两份清单各约 1 秒。下一次稳定版会记录两个安装包的本机耗时和整条链路耗时。[Actions 日志](https://github.com/2716190547/zmark/actions/runs/46365723768) · [Gitee 正式版](https://gitee.com/zeng_sc/zmark-releases/releases/tag/v0.2.17)

### 官网（GitHub Pages）同步规范

官网源代码位于 `website/`，由 `.github/workflows/website.yml` 在推送到 `master` 分支且命中 `website/**`、`crates/zmark_app/Cargo.toml` 或 `.github/workflows/website.yml` 时自动构建并部署到 [`https://2716190547.github.io/zmark/`](https://2716190547.github.io/zmark/)。

1. **构建期自动同步版本号**：`website/src/lib/release.ts` 直接读取 `crates/zmark_app/Cargo.toml` 的 `version` 写入首页版本徽章、更新日志链接和下载页各平台直链，客户端再用 GitHub Latest API 渐进刷新，无需手工修改官网中的版本号常量。
2. **发布前文案与本地构建检查**：正式版发布前，若本版新增或调整了用户可见功能，先核对 `website/src/components/LandingPage.astro` 与 `website/src/content/docs/` 中的中英文介绍及指南文案，并运行 `cd website && npm run build` 确认静态构建成功且输出中的版本号与目标版本一致。
3. **正式版发布后合并 `dev` 到 `master`**：GitHub 正式版与 Gitee 镜像核验完成后，将 `dev` 合入 `master` 并推送 `origin/master`，自动触发 `Deploy website` 工作流；等待工作流通过后，核对线上首页与下载页已展示新版本号（`v<version>`）及对应下载链接。
