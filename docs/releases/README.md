# 版本与发布

当前稳定版为 **0.2.17**，见 [v0.2.17 发布说明](v0.2.17.md)。对应预发行版见 [v0.2.17-beta.1](v0.2.17-beta.1.md)。

从 0.2.13 起，安装包、签名更新清单和发布说明统一发布在公开源码仓库 [`2716190547/zmark` 的 Releases](https://github.com/2716190547/zmark/releases)。历史版本的发行位置和旧客户端的升级路径见 [ADR 0038](../adr/0038-move-releases-into-the-source-repository.md)。`dev` 是当前开发分支，Release 标签由 `scripts/release.sh` 固定到实际构建的已推送 source commit。

## 版本来源

- `crates/zmark_app/Cargo.toml`、`crates/zmark_core/Cargo.toml`、`crates/release_tool/Cargo.toml` 和对应的 `Cargo.lock` 项使用同一版本。
- About 从 app 的 `CARGO_PKG_VERSION` 读取；macOS `Info.plist`、CI 安装包名和 Windows NSIS `VERSION` 从 app manifest 生成，无需另改常量。
- 同步中英文 README 的当前版本和说明链接；新增 `docs/releases/v<version>.md`。历史计划、历史测量和第三方依赖版本不随应用版本替换。
- `rust-toolchain.toml` 与 CI 固定 Rust 1.100.0；使用 rustup 的 Cargo，避免 PATH 中旧 Cargo 覆盖工具链选择。

## 验证与推送

本机体验迭代按用户约定直接构建安装。准备推送构建更新时，完成自行审查、提交最终候选，并运行一次完整门禁。

```sh
./scripts/full_gate.sh
```

门禁覆盖 workspace 测试、串行的 Phase H/I 六目标及 rename 检查。需要本机验收包时可加 `--bundle`。脚本通过后记录当前提交，供同一工作区的发布命令复用。门禁通过后推送至 `dev`（按用户指令同步合入 `master`）。GitHub Actions `build-desktop` 生成一份覆盖三个平台的第三方许可证声明，原生文件系统检查和打包分别运行并各自缓存，所有任务通过后该 run 才可用于发布。

## 公开发行

在该提交的工作区运行发布命令，传入成功的 `build-desktop` run ID。

```sh
./scripts/release.sh <version> <build-desktop-run-id>
```

脚本核对 CI 提交和本地 `HEAD`，自动下载三平台产物并复用该提交的门禁记录。缺少有效记录时，脚本会运行完整门禁。macOS ZIP 的签名和版本在本机核验，DMG 由 CI 打包和校验。脚本直接使用 CI 生成的 DMG、Linux 软件包及其公开校验文件，在本机计算 macOS ZIP 和 Windows 安装包的 SHA-256 并签名两份更新清单。创建 GitHub Release 后，用 API 按名称确认全部九个资产已经上传。

默认发布到 `2716190547/zmark`。发布说明默认读取 `docs/releases/v<version>.md`，可用 `ZMARK_RELEASE_NOTES` 指定文件。签名密钥保留在仓库外，禁止输出或提交。

Beta 版本号采用 `X.Y.Z-beta.N`。发布命令将其标记为 GitHub 预发行版，并更新 `beta` 标签下的 `beta.json` 和 `beta-windows.json`。已开启「接收 Beta 测试版更新」的 macOS 和 Windows 客户端会检查 Beta 和稳定版并选择较新的可用版本。Gitee 镜像同步稳定版。

GitHub Release 公开后，`.github/workflows/mirror-gitee.yml` 使用仓库 Secret `GITEE_RELEASE_TOKEN` 同步 `zeng_sc/zmark-releases`。工作流只下载镜像缺失的文件，并行上传 macOS ZIP 和 Windows 安装包，经 Gitee API 确认两份安装包到齐后再上传两份签名更新清单。上传日志记录每次尝试的耗时，持续低速时会提前重试。DMG 与 Linux 包由 GitHub 提供。发布记录须分别写明 source commit、CI run、各测试结果、GitHub 资产条目和 Gitee 镜像结果。Windows/Linux 桌面体验需在对应平台实机验收。

### Gitee 镜像提速计划（待实施）

`v0.2.17` 从 GitHub 正式版公开到确认 Gitee 四项资产齐全约 21 分钟。Actions 从 GitHub 取齐文件到开始上传约 3 秒，Windows 安装包上传耗时 4 分 40 秒，macOS ZIP 首次上传在 15 分钟后超时。取消远端任务后，本机补传同一份 ZIP 耗时 15 秒，两份清单各约 1 秒。现有日志只能确认请求超时，仍需区分文件传输慢和 Gitee 响应慢。[Actions 日志](https://github.com/2716190547/zmark/actions/runs/46365723768) · [Gitee 正式版](https://gitee.com/zeng_sc/zmark-releases/releases/tag/v0.2.17)

1. **发布机优先同步。** 稳定版在 GitHub 公开且资产核对通过后，由 `scripts/release.sh` 在清理临时目录前复用本地的 macOS ZIP、Windows 安装包、`latest.json` 和 `latest-windows.json`。先通过 Gitee API 确认两个安装包齐全，再上传两份原始签名清单。同步结束后核对 Gitee 最新版的标签和四项资产。
2. **Actions 负责补偿。** 当发布机缺少 Gitee 凭据或上传失败时，由延迟补偿、定时任务或手动触发补传缺失文件。协调本机与 Actions 的上传时段，避免同时写入同一版本。上传失败后先查 API，确认文件仍缺失再重试。GitHub 发布结果与 Gitee 同步结果分别记录。
3. **按文件记录上传指标。** 记录上传字节数、平均上传速率、首字节响应时间、总耗时和重试原因。用下一次稳定版的结果校准何时重试，分别观察传输停滞与等待服务端响应。两份清单继续在安装包齐全后上传。

验收时记录从 GitHub 公开到 Gitee 四项资产齐全的总耗时，以及两个安装包各自的上传耗时。核对四项资产齐全、补偿只处理缺失文件，并验证在发布机中断或缺少凭据时可恢复同步。本机 15 秒是单次 macOS ZIP 的实测值，Windows 和整条链路的提速幅度待下一次稳定版验证。
