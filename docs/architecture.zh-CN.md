# mOne 工作台代码导读

工作台的两种界面共用 Rust 中的 `Desk`。先按一个操作追踪代码，例如在 Windows 点「核对并写回」。

1. [app.js](../desktop/app.js) 分发点击，[bridge.js](../desktop/bridge.js) 发送 `apply`。原生窗口 [Window.cs](../desktop/Window.cs) 把一行 JSON 交给 Rust 进程。
2. [transport.rs](../src/tui/studio/desktop/transport.rs) 负责分帧和回复。[router.rs](../src/tui/studio/desktop/router.rs) 识别命令，检查竞赛、团队、运行和待确认状态。
3. [workflow.rs](../src/tui/studio/workflow.rs) 的 `review_apply` 仅进入确认页。[view.rs](../src/tui/studio/desktop/view.rs) 生成允许显示的字段，窗口展示差异并保留当前版本号 `revision`。
4. 用户确认后，窗口发回带 `revision` 的 `approve`。[session.rs](../src/tui/studio/desktop/session.rs) 核对版本，调用 `Desk::decide`。该操作先结束本次确认，再由 `apply_reviewed` 检查文件并写回。失败后需要重新审查。
5. 终端的按键映射在 [terminal.rs](../src/tui/studio/terminal.rs)。终端检查确认内容是否可见，再调用相同的 `review_apply` 和 `decide`。

## 从哪里改起

| 需求 | 入口 | 需要保留的行为 |
| --- | --- | --- |
| 修改任务流程 | `src/tui/studio/workflow.rs`、`job.rs` | 在线任务先确认，检查和演示可离线启动。后台线程通过事件报告进度。 |
| 新增项目或副本操作 | `desktop/board.js`、`src/tui/studio/desktop/{projects,board}.rs` | 通过副本标识核对创建时间和起点。跨副本操作须检查运行状态。 |
| 调整模型设置 | `desktop/models.js`、`src/tui/studio/desktop/profiles.rs` | 界面只接收是否已配置密钥等展示信息。 |
| 扩展协作或竞赛 | 两端的 `team`、`race` 模块和 Rust 的 `pair.rs`、`room.rs` | 独立核对本次计划、参与者和授权。 |
| 修改窗口控件 | `desktop/ui.js`、`panels.js`、`settings.js` | 保留两种语言、键盘操作、深色模式和减少动效选项。 |

## Agent 与调度

一次普通任务从 `Desk::decide` 进入 [job.rs](../src/tui/studio/job.rs)。`PreparedTurn::prepare` 核对副本和运行权限，`submit` 把本轮交给 [scheduler.rs](../src/tui/studio/scheduler.rs)。只有轮到执行时才通过 [agents.rs](../src/tui/studio/agents.rs) 的 `Agent::invoke` 调用模型。离线检查由 [checks.rs](../src/tui/studio/checks.rs) 处理。

- **执行权限**　`Invocation` 携带副本、提示、运行策略、进度和停止信号。团队的 [roster.rs](../src/tui/studio/desktop/team/roster.rs) 在确认前固定成员和返工次数，[member.rs](../src/tui/studio/desktop/team/member.rs) 将规划和审查映射到只读调用。外部工具与配对成员继续使用各自的角色协议，只有实现步骤可以导入改动。
- **副本一致性**　单任务、团队和对比共用 `CopyIdentity::verify`。它重新打开副本并核对起点、创建时间、待写回差异和原项目。队列中的任务保留提交时的 Agent 和上下文，启动时还会复核执行程序。双方案先准备两份副本，通过两边的检查后才提交模型任务。
- **队列**　每次打开项目建立一个调度器，切换和分叉副本时共享。默认同时执行 4 个任务，轮到队首任务时复用空出的工作线程。暂停的协作仍占一个名额。排队不创建工作线程，执行计时从分配名额开始。前端只负责显示进度，关闭面板不会阻止下一份任务启动。
- **停止与收尾**　锁定离线或关闭工作区时，调度器在同一把锁下取出全部等待任务并通知运行任务停止。完成的任务保留原结果。前台和后台通过 [session.rs](../src/tui/studio/desktop/session.rs) 记录耗时、状态和消息，后台结果按副本归档。

## 中断恢复与插件

- [recovery.rs](../src/tui/studio/desktop/recovery.rs) 使用单独的项目记录。提交前先写入排队状态。[scheduler.rs](../src/tui/studio/scheduler.rs) 在工作线程取得名额后、开始执行前标记为已启动，整个写入过程在调度锁之外。协作只记录阶段与返工轮次。完成时先保存会话，再清理中断记录。若两次写入之间崩溃，重开时用会话里的运行编号去重。
- 显式停止、锁定离线会撤销相应恢复记录。退出窗口只通知工作线程停止。下次打开同一项目时，工作台按提交顺序列出记录。恢复时重新验证副本标识与项目版本，并用差异摘要检查文件是否变化。原任务只提供草稿，不能恢复调用授权。
- [plugin.rs](../src/tui/studio/desktop/adapter/plugin.rs) 读取插件清单。启用时核对程序摘要，记录当前清单摘要。角色分配和实际调用都验证清单、启用状态和程序。插件使用既有的 v1 标准输入输出协议。

## 添加桌面命令

- 窗口和工作进程沿用同一行 JSON 协议。`id` 只用于配对响应，`revision` 标识工作区状态，`copyId` 标识副本。三者各有用途。请求上限为 256 KiB，按 UTF-8 字节计算。
- 一般操作放在路由的 `Idle` 分支。需要在任务运行时执行的副本操作放在 `board::Action`，写明针对当前和后台任务的限制。增加命令时一起测试允许与拒绝的情形。
- 窗口向后台传操作和参数。Rust 校验请求、持有任务和权限。回传新状态时用 `changed_state()` 更新版本。读取状态和轮询进度不应随意递增版本。
- 新增 JS 资源只需在 [index.html](../desktop/index.html) 按依赖顺序登记，例如 `<script>/*MODELS*/</script>` 对应 `desktop/models.js`。这些脚本共享全局作用域，私有状态应封装在各自模块内部。保留 `APP` 作为最后的启动入口。桌面编译和浏览器回归都调用 [desktop-document.ps1](../scripts/desktop-document.ps1)。

## 本地验证

在项目根目录运行以下命令。Windows 桌面测试需要 PowerShell 7.4 以上、Node.js、Microsoft Edge 和 Playwright。

```powershell
.\dev.cmd fmt --all -- --check
.\dev.cmd clippy --locked --all-targets -- -D warnings
.\dev.cmd test --locked
.\dev.cmd build --locked --release
.\scripts\check-desktop.ps1 -BuildView
```

`-BuildView` 会编译 WebView2 窗口，首次缺 SDK 时会下载并校验固定版本。缺少 Playwright 时可另加 `-Prepare`，将测试驱动装到 `target/desktop-check`。浏览器回归使用本机 Edge 和临时项目，通过本机模拟 Agent 验证并行任务、接力、存档和模型编辑。它不需要真实服务商密钥。

只检查前端文档、消息传输和成员选择时，依次运行 `node scripts/test-desktop.cjs`、`node scripts/test-bridge.cjs` 和 `node scripts/test-agent-roster.cjs`。这三项无需安装 Playwright。
