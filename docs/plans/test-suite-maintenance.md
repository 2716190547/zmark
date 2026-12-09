# 测试套件精简与分阶段验证

> 当前代理约定（2026-11-16）：herdr-triad 已弃用；由当前代理自行审查，不向其他 pane 派任务。本文跨窗格与独立代理审查要求仅作历史记录，现行规则见 [代理工作约定](../agent-workflow.md)。

状态：用户于 2026-11-03 确认方向；独立 Reviewer 已对 c60d521 明确给出“无未解决实质异议”。协调者将已批准运行规则同步至 AGENTS.md；实际测试清理待独立阶段实施。当前 I1/I2 返工继续使用已派发的原门槛，不因本计划回溯减免。

## 已确认的取舍

- 同时减少运行等待与测试维护负担，不以测试数量下降或通过数量上升为目标。
- 开发及中间提交聚焦当前改动及受影响功能；每个可独立交付阶段提审、打包前跑完整回归。
- 保留历史关键行为保护，不按工单日期删除旧测试。近期任务涉及共享编辑、预览或主题链路时，历史回归仍属于相关范围。

## 当前证据与待测项

仓库在候选 3a542fc 下有 42 个 `crates/*/tests/*.rs` 集成测试文件，另有模块内测试；文件数量本身不证明成本过高。Reviewer 回调报告实测 42 个测试二进制约有 13 秒进程/链接开销；这不是清理后的收益，也不是每个用例的耗时。实施时仍需按下文分离编译、链接与执行进行前后比较，不声称删用例一定显著提速。

- `topbar_icons_optical_balance_test.rs::test_topbar_settings_button_active_state_is_false` 搜索生产源码的字符串片段来判定行为，是脆弱断言候选；同文件的真实注册资产检查不能据此一起删除。
- `stage_b_preview_interaction_test.rs` 仍直接调用旧 `calculate_block_click_char_offset`，已有历史独立审查证明生产回退时旧套件仍绿。逐用例核对它与真实事件套件的覆盖关系；未证明被替代的有效断言继续保留。
- `phase_h_b1_real_geometry`、`phase_h_b2_highlight_matches_copy` 需要 test-observation；B3/B4 共 8 项同时在默认全量内。默认全量与独立 21 项专项分报，去重口径不变，不能误称 cargo test --workspace 已覆盖全部专项。
- I0 灯箱像素测试曾因测试自行加载资产而假绿，当前独占冷目标和双变异证明需保留。轻量源码断言不能替代这类生产证据。

## 最小精简规则

先做一张小型覆盖清单：测试/所保行为、是否经过生产入口、现有替代、耗时来源、保留/合并/删除理由。仅列实际候选，不新增通用测试管理框架。

1. 删除已证实恒真或测试自造结果的断言；若该行为没有有效替代，先用最小可运行行为检查补上，再删旧检查。
2. 同一行为和失败模式重复覆盖时保留判别力更强的一项；helper 的算法边界与生产接线检查职责不同，不因名称相近就合并。
3. 删除约束无关实现细节、没有持续产品契约的源码字符串检查。合法的资产/格式/不可变约束仍按价值判断，不一概禁用 include_str!。
4. 测试只用一次的样板就地缩减；不为了少几个文件建立复杂 fixture 层或新依赖。
5. 不靠 ignore、放宽断言、缩小输入、移到默认不跑的 feature 或删掉失败用例实现“精简”。不设强制删减比例，不为每个简单测试增加变异脚本。

保存与文件错误处理、中文输入/焦点、真实文字命中、预览选区/复制、同步滚动、灯箱颜色/解码预算及异步陈旧结果等历史关键行为保留。它们可以有更短、更强的替代，不能失去保护。

## 运行节奏（已独立批准）

- **开发与中间提交**：运行当前修改的算法检查，以及调用链上的生产行为回归。按具体目标使用现有 cargo test 的包/目标/名称选择能力，不引入自动受影响分析系统。记录所跑命令与尚未运行的范围；有限验证提交不等于可交付。
- **共享链路改动**：例如 editor、preview、workspace、theme、核心 AST 或公共布局，扩大到其相关历史行为；不能机械地只跑最近工单名称。发现失败或无法可靠划定影响范围时直接扩大到全量。
- **阶段提审与打包前**：对精确候选运行 cargo test --workspace，加项目要求的 feature 专项回归；Phase H 21 项与 Phase I 28 项通过同一条多目标命令串行运行（`--test-threads=1`），分组报告、重叠去重。I0 元素加载与颜色检查包含在有效全量中。全绿后提交、打包及独立验收；候选代码变化后重跑受影响检查，并在阶段最终候选上补齐完整门槛。
- **独立审查**：变更范围决定深挖与反例，不要求每次重做所有历史变异实验。删除旧测试时证明保留下来的检查仍能发现对应关键故障；涉及 I0 颜色归因或真实选区接线的改动，应复验相关已知变异。当前明确要求的验收不因本计划自动取消。

## 实施与验收

协调者更新 AGENTS.md：替换“每个提交前全量”为上述中间提交/阶段交付规则，保持阶段全量、打包、文档所有权和回调约定。测试清理由执行端独立阶段完成，先小批处理有证据的重复/失效项，不与 I1/I2 缺陷修复混在一个提交。

清理前后在同机、相同构建条件下记录默认全量和专项的编译/链接与执行耗时，区分冷构建和热运行；只做有限测量，不建设性能平台。报告删除/合并用例、保留的替代证据、关键行为覆盖、真实 passed/failed/ignored 及统计重叠。测试数允许下降，ignored 不得借机增加；没有速度改善也如实报告，维护成本收益单列。

独立规划审查记录：Reviewer 对精确版本 **c60d521** 明确给出“无未解决实质异议”，认可分级运行、历史关键回归与阶段全量门槛、去重口径，以及禁止 ignore/放宽断言的边界。该签字批准策略，不是对尚未提出的具体删测清单签字；实际删除仍须逐项提供替代或失效证据并独立验收。I1/I2 当前返工完成后，再派发独立清理阶段；本次仅同步文档和运行约定，没有删除或忽略测试。

## 2026-11-17：0.2.9 发布前清理

由当前代理自行审查并实施，不另派审查窗口：

| 清理项 | 证据与保留的保护 |
| --- | --- |
| 删除 `app_preview/sync_scroll_app_test.rs` 的 2 项旧测试及模块登记 | 同步映射的两个基本断言已被 `zmark_core/tests/core_all/sync_scroll_test.rs` 的空、单块、不等高多块和双向边界覆盖；旧“回声抑制”仅在测试内复制条件，没有调用 Workspace。真实滚动入口继续由 `split_scroll_sync_test.rs` 及 Phase H 事件测试保护。 |
| 复制反馈有效期改为调用生产函数的 1 项单元回归 | 旧测试仅对本地 `Option` 和自造时间戳重复生产表达式，生产表达式变坏也不会失败。现将渲染器使用的判断提取为 `copy_feedback_active`，新回归验证匹配 hash、空状态及 1199/1200ms 精确边界，不改变产品时限。 |
| 删除 `scripts/bench_memory.sh` | 该旧入口读取正式配置、只采空闲 RSS，且已有二进制时不会重建；此前架构报告已明确它不能作为受控对照。保留隔离的 `phase_j_memory_probe`、`editor_bench`、`media_probe` 和帧探针；历史测量记录保留原文。 |
| 删除 `import.svg`、`chevron-right.svg` 及资产登记 | 当前生产 UI 已使用 `folder-plus.svg` 并去除目录箭头；全仓引用核对后，两个旧图标仅剩资产表与旧资产测试登记。资产加载/list 的生产回归继续保留。 |

同时清理工作区 `.DS_Store`；用户新放入的 SVG、历史 ADR、测试 fixture 和正在使用的构建产物保留。未通过 ignore、缩小输入或放宽断言使测试通过。侧栏新测试的 `gpui::test` 通配导入冲突改为显式导入，原断言保留。

发布门禁发现 `folder_name_selects_and_renames_in_the_sidebar_without_switching_document` 仍要求“单击名称不展开”，与用户已确认的整行点击展开需求冲突。更新为单击展开、双击保留展开并重命名；文件内容、当前文档和实际重命名断言继续保留。Windows NSIS 删除过期的 0.2.1 默认版本，必须显式传入 manifest 版本，避免手动打包产生旧版本标签。

灯箱预算/写失败回归继续保留：两个测试仍指向 `_v2.svg`，生产已使用按视口预算的 `_v3.svg`，导致故障注入未阻挡真实写入路径。同步当前缓存版本，并在注入前清除同一测试遗留的目标文件、断言阻挡目录创建成功；像素预算、可见回退和失败缓存不得入库的原断言均保留。

## 2026-12-09：0.2.21-beta.1 前测试精简

| 清理项 | 证据与保留的保护 |
| --- | --- |
| 删除 `tests/lightbox_paper_canvas_test.rs`（1 个独立二进制）并同步 `scripts/dev_check.sh` | 原灯箱源码断言此前已移除，仅剩的 `test_theme_hover_bg_properties`（`hover_bg == text_primary.opacity(0.04)`）已在 `app_state/clean_palette_and_code_style_test.rs` 覆盖。 |
| 删除 `app_state/settings_about_layout_test.rs`、`app_state/topbar_icons_optical_balance_test.rs` 及两处 `preview.rs` 源码字符串断言（`clean_palette_and_code_style_test::test_preview_code_syntax_styling_contract`、`syntax_bullet_and_list_marker_test::test_preview_task_list_checkbox_uses_syntax_bullet`） | 不走渲染入口的 `include_str!` / `read_to_string` 实现细节匹配与 SVG `stroke-width` 常量锁死；资产存在/可加载由 `asset_registration_test.rs` 覆盖，渲染高亮与对比度由 `phase_i_syntax_and_warm_palette_test.rs` 与调色板对比度矩阵测试覆盖。 |
| 精简 `app_media/mermaid_icon_button_test.rs`、`app_state/settings_modern_ui_test.rs`、`app_state/header_drawer_polish_test.rs` 重复/脆弱项 | 删除 `preview.rs` 源码扫 `'🔍'`、重复的 `selection_bg`/`hover_bg` 检查、Segmented 控件明度字面量快照与重复的 10 语种 `line_height_label` 检查；保留真实 `icons/maximize.svg` 资产校验、`mermaid_zoom_hint` 校验、行高持久化/旧配置兼容及模式标签颜色/安全区内边距检查。 |
| 删除 `app_editor/stage_b_preview_interaction_test::test_preview_wrapped_text_hit_testing` | 仅调底层旧 helper，真实渲染折行命中与点击选区已由 `phase_h_b1_real_geometry.rs` 与 `app_preview/preview_selection_interaction_test.rs` 覆盖；同文件焦点隔离、分栏连续宽度复用与切视图清选区测试保留。 |
