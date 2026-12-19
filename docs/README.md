# 项目文档

本目录存放项目的规则、架构、接口与设计文档。项目概览见根目录 [README.md](../README.md)；根目录的 [AGENTS.md](../AGENTS.md) 只保存通用 AI 协作规则；具体项目内容以本目录的文档为准。

## 文档索引

| 文档 | 内容 |
|---|---|
| [ARCHITECTURE.md](ARCHITECTURE.md) | 架构技术文档（v1.3，M0 已冻结）：项目边界、数据模型、时效与信任、索引一致性、MCP、纯 Rust 桌面应用、后台巡检/通知、安全、测试与实施阶段。 |
| [M0_DECISIONS.md](M0_DECISIONS.md) | M0 决策记录：冻结口径索引、依赖锁定思路、stdio MCP 实现选择、平台适配层、测试时钟与验证声明边界。 |
| [ACCEPTANCE_TESTS.md](ACCEPTANCE_TESTS.md) | §11.2 A01–A17 验收映射、M0–M4 清单，以及实施后的实际自动化用例、无头 UI 结果、Windows 实机验收更新与仍未人工验证项。 |
| [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md) | M0–M4 实施与验证状态（含 M5 首轮）：M3/M4 阶段 271 项、加入 M5 首轮后当前 278 项本地测试、Windows 原生窗口/托盘/Toast/自启/HTTP 实机验收与实机缺陷修复、macOS CI watcher 防抖测试时序修复、三平台 GitHub Actions CI、DeepSeek Harness 真实 AI 会话（stdio 与 streamable-http）、已知边界与未人工验收项，§8 桌面 UI 重构/视觉审查，以及 §9 M5 性能首轮。 |
| [M5_PERFORMANCE.md](M5_PERFORMANCE.md) | M5 首轮性能与检索调优：合成基准 `note-bench`、固定质量门槛、优化前后中位数、核心/桌面改动、278 项本地验证与剩余边界（无真实库样本、未发布生产版本；最终代码提交 `e5a0a0e` 的三平台 CI 全绿，见状态文档 §6.1）。 |
| [design/note-editor/README.md](../design/note-editor/README.md) | 桌面端深色单色设计稿（交互原型、2026-12-19 原生实现同步、回写到设计图的扩展与尚未原生化差异）。 |
| [MCP_CLIENT_SETUP.md](MCP_CLIENT_SETUP.md) | stdio 与桌面托管 HTTP MCP 的手动开启、客户端配置示例、规则模板、令牌/TLS、协议版本与错误恢复。 |
| [M3_M4_INTERFACES.md](M3_M4_INTERFACES.md) | M3/M4 实施期内部接口契约（`note-mcp::http`、`note-runtime`、`note-desktop`）及实现结果/偏差记录。 |
| [mcp-client-config.example.json](mcp-client-config.example.json) | MCP 客户端配置占位示例（不含真实路径或凭据）。 |

## 渐进式加载

- **不要默认一次加载本目录全部文档**；先根据任务读对应文档的相关章节，遇到跨章节影响再扩展阅读。
- 根目录 [AGENTS.md](../AGENTS.md) 第 2 节提供了“任务 → 文档章节”的加载索引。
- 项目规则、接口与验收口径以本目录文档为准；文档与代码冲突时先指出冲突，再按更高优先级来源修正并同步文档。
- 新增项目文档统一放在 `docs/` 下，并在这里登记索引；不要把项目特定内容复制进 `AGENTS.md`。
- 验证状态以 [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md) 的本地执行记录与后续真实 CI 记录为准；本文档目录中的计划/候选表述不构成已验证声明。
