# 给 mOne 团队接入 Agent

在 Windows 桌面版中，在「Agent 管理 → 参与成员」勾选要参加的助手，再点「分配角色」。可以让同一个模型分三轮工作，也可以给规划、实现和审查分别选择不同的模型、外部程序和技能。

| 需要什么 | 如何接入 |
| --- | --- |
| 使用第三方模型 | 在「模型与 API」添加模型，回到「分配角色」选择它。 |
| 教角色一种工作方法 | 导入单个 [SKILL.md 示例](skills/mone-ui-review/SKILL.md)，在审查角色的技能栏选择 `mone-ui-review`。 |
| 使用另一个 Agent 的工具和执行逻辑 | 在「Agent 管理 → 接入与权限 → Agent 插件与适配器」中加入带清单的插件或原有的独立适配器。 |

## 邀请本机 Agent

1. 打开项目，点「协作 → 邀请 Agent」，将邀请复制到同一台电脑上的可信助手。保持邀请窗口打开。邀请仅限一次，10 分钟过期。
2. 助手需要能通过本机 HTTP 客户端持续领取任务。连接后，在「接入与权限」中展开成员可查看它自报的模型、工具、技能和记忆名称。勾选允许的角色后保存权限，全部取消可暂停。没有相应工具权限的聊天客户端无法直接接入。
3. 点输入框的 @ 单独指派实现任务，或在「参与成员」勾选助手，点「分配角色」核对人选。也可以在可编辑的输入框中输入 `@成员名 任务`。每轮核对后才发出任务。点击「断开」撤销令牌。返回首页、切换项目、锁定离线或退出会结束配对。
4. 个人技能和记忆默认留空。配对助手只接收选定的名称，由助手在自己的环境执行，mOne 无法验证其内部执行情况。回复可能进入本机会话和下一角色的交接。切勿用私密内容作为条目名。

### 客户端协议

只连接邀请中给出的 `http://127.0.0.1:端口`，禁止代理和重定向。每次 POST 一份 UTF-8 JSON，带 Content-Length 和 `Authorization: Bearer <凭据>`。不支持浏览器 Origin、分块或压缩请求。不要把凭据写入项目、日志或回复。

| 路径 | 请求和响应 |
| --- | --- |
| `/join` | 用邀请码提交 `{"name":"Atlas","model":"local","roles":["plan","build","review"],"tools":["read"],"skills":["ui"],"memory":["style"]}`。只需名称和至少一个受支持的角色。各名称最多 64 个字符，每组最多 32 项。仅在内存保留返回的 `id` 和 `token`，后续用 token 鉴权。 |
| `/poll` | 每 3 秒提交 `{}`。空闲返回 `{"job":null}`。超过 45 秒未联系视为离线，可继续轮询恢复。任务仅领取一次，包含 `job`、`role`、`workspace`、`readOnly`、`prompt`、`skill` 和 `memory`。 |
| `/result` | 提交 `{"job":"本轮编号","text":"本轮答复"}`，最多 12000 字符。审查首行只写 `APPROVE` 或 `CHANGES_REQUESTED`。收到 `{"ok":true}` 后继续轮询。过期、重复、无权请求会收到 403，应停止并检查连接。 |

每个项目会话最多配对 12 个助手。任务必须在指定的临时工作目录中完成，遵守只读标记和助手原有的权限。mOne 只导入实现者的修改。助手是独立程序，配对无法将其限制在操作系统沙箱中。停止任务后可能还需在外部助手中停止操作。

### 个人资料

本机直连可选用户主目录中 `.codex`、`.claude`、`.gemini`、`.cursor`、`.config/opencode` 和 `.agents` 下的独立 `skills/名称/SKILL.md`。还识别 Codex 的 `skills/.system` 和 Cursor 的 `skills-cursor`。记忆或规则文件按助手对应到 `AGENTS.md`、`CLAUDE.md`、`GEMINI.md`、`MEMORY.md` 等固定位置。每份最多 12 KiB。mOne 先列名称，选择并核对时才读取正文，确认后作为角色指令附带。不会复制整个资料目录或执行技能脚本。各 CLI 自己的配置和上下文仍由其管理。

## 自动检测本机助手

在「Agent 管理 → 接入与权限 → 本机检测」查看程序位置。打开列表会自动检查，安装工具后可以点「重新检测」。若安装程序刚改过 PATH，请重启 mOne。

检测参考了 [CC Switch 的目录查找方式](https://github.com/farion1231/cc-switch/blob/main/src-tauri/src/commands/tool_discovery.rs)。Windows 版检查进程 PATH、用户安装目录、npm、pnpm、Bun、Volta、Scoop、WinGet 和部分 Node 版本管理器目录。只检查本机文件和目录，不运行版本命令，不读取其他工具的凭据或对话。配置目录也可能来自编辑器插件或旧安装。

- **可分配角色**　可在「分配角色」中选择本机 Codex、Cursor Agent（含可识别的内置 Node 入口）、[Claude Code](https://code.claude.com/docs/en/cli-reference) 或 [Gemini CLI](https://geminicli.com/docs/cli/headless/)。后两者支持原生 exe 或标准 npm 入口配合 node.exe。请先在对应工具里完成登录，并确保版本支持非交互 JSON 输出。使用第三方模型的内置 OpenCode 仍在「模型与 API」配置。
- **仅发现启动脚本**　不会直接运行 cmd、bat 或 PowerShell 脚本。若没有可识别的原生程序或 npm 入口，可使用下方的适配器。
- **需适配器**　找到了工具，但 mOne 还没有对应的调用协议。仅有配置目录的工具也不会出现在角色选择框中。

Claude Code 和 Gemini CLI 使用自己的服务配置与额度。mOne 不转交模型设置中的密钥。授权前请核对路径、程序摘要、角色、记忆与交接内容。npm 入口同时显示 Node 和入口脚本的摘要，不能覆盖依赖、插件或钩子。它们在系统沙箱外运行，只应在可信项目中使用。mOne 不导入规划和审查者的文件改动。

## 先试技能

在「Agent 管理 → 技能与记忆」中点「导入技能」选择文件，也可直接粘贴。支持独立的 UTF-8 `SKILL.md`，最多 12 KiB。开头的 `name` 由小写字母、数字和连字符组成，最多 64 个字符。`description` 写在一行内。正文是该角色接收的指令。

```markdown
---
name: review-forms
description: 审查表单输入、提交失败和恢复流程。
---

跟踪一次表单提交。检查键盘焦点、重复点击、网络错误和重试时是否保留输入。
每项问题给出文件位置、复现步骤、影响和修改建议。标明尚未验证的部分。
```

当前读取简单的头部字段和 Markdown 正文。mOne 不会执行同目录脚本、解析外部资源或自动读取项目内的技能。请核对技能里的文字，它们会影响模型的行为。内置技能有 [规划](skills/mone-plan/SKILL.md)、[实现](skills/mone-build/SKILL.md) 和 [审查](skills/mone-review/SKILL.md)。自定义技能可编辑、删除，每个项目最多 24 项。

## 安装 Agent 插件

1. 打开项目，在「Agent 管理 → 接入与权限 → Agent 插件与适配器」中查看目录，默认为 `%LOCALAPPDATA%\fon\mone-agents`。
2. 每个插件独占一个子目录，名称使用 1 至 64 个小写英文字母、数字、短横线或下划线。目录中放入 `agent.exe` 和 UTF-8 无 BOM 的 `agent.json`。程序使用下文的 v1 协议。请核对来源，外部程序以当前用户权限运行。
3. 点「重新检测」，核对版本、角色和 SHA-256 后启用。插件启用设置在本机各项目中共用。回到「参与成员」选择插件，和其他 Agent 一样分配技能、勾选要发送的项目记忆。执行前还需核对本轮任务。
4. 停用会阻止后续调用。正在运行的进程需要另点「停止任务」。清单内容有任何变化，都需要重新启用。程序和清单不匹配时会拒绝调用。摘要用于校验文件一致性，无法证明发布者身份，也不覆盖外部依赖。

清单最多 8 KiB，所有字段必填。版本字符串最多 64 字节，可含英文字母、数字、点、短横线和下划线。角色可选 `plan`、`build` 和 `review`，至少一项，不可重复。清单不接受启动命令、额外参数和环境变量。将下方的占位文字换成 `agent.exe` 的 64 位十六进制摘要。

```json
{
  "protocol": 1,
  "name": "DiffReview",
  "version": "1.0.0",
  "roles": ["review"],
  "sha256": "<SHA-256>"
}
```

### 试用本机审查插件

在解压后的便携包根目录用 PowerShell 7.4 以上运行以下命令。若自定义了设置目录，把参数改为界面中的路径。脚本编译随包提供的 [DiffReview.cs](agents/DiffReview.cs)，新建 `diff-review` 子目录并生成带实际摘要的清单。已有同名目录时会停止。

```powershell
.\docs\agents\New-DiffReview.ps1 -Directory (Join-Path $env:LOCALAPPDATA 'fon\mone-agents')
```

启用后在有待审查改动的副本上选择 DiffReview，点「仅审查」。它只检查新增行里的冲突标记与行尾空格，不联网，不调用模型。

## 安装可信适配器

1. 打开项目，在「Agent 管理 → 接入与权限 → Agent 插件与适配器」查看路径。默认位置为 `%LOCALAPPDATA%\fon\mone-agents`，若设置过 `FON_STATE_DIR` 则在该目录的 `mone-agents` 下。目录应位于项目之外。
2. 把你信任的适配器放进这个目录。文件名使用 1 至 64 个英文字母、数字、短横线或下划线，加上 `.exe`，单个程序最多 512 MiB。使用普通文件，避免链接。mOne 浏览目录时不会运行程序。
3. 重开协作面板即可分配角色。确认前核对程序路径、SHA-256、角色指令和发送范围。确认后更换主程序会中止执行。要移除适配器，把对应程序移出该目录。
4. 第三方 CLI 的参数、授权及输出各不相同。接入 Claude Code、Gemini CLI、OpenCode 等工具时，需要实现对应的协议转换。不要直接把它们的可执行文件改名放进目录。

**权限边界**　外部程序以当前 Windows 用户的权限运行，可能访问其他文件、读取本机账号、联网或产生费用。它与离线检查的 AppContainer 沙箱分开。请只安装你信任的程序及依赖。mOne 清理继承的环境，只保留必要的系统、用户和临时目录变量，PATH 限于 Windows System32。mOne 不把模型配置中的密钥传给外部适配器。适配器自行管理授权和联网范围。

## 适配器协议 v1

mOne 直接启动程序，不经过 shell。当前目录为临时工作副本。标准输入是一份 UTF-8 JSON，读到 EOF。`prompt` 包含角色技能、角色约束、本轮需求、选中的上下文和交接数据。`handoff` 额外提供同一份交接数据的结构化版本。调用下游模型时可直接使用 `prompt`。不要将任何字段作为 shell 指令执行。

```json
{
  "version": 1,
  "role": "review",
  "prompt": "审查本轮改动……",
  "handoff": {
    "plan": "检查包邮边界",
    "implementation": "门槛改为 5000 分",
    "implementation_changed_files": true,
    "check": "cargo test --offline --locked",
    "result": "检查通过",
    "diff": "diff --git a/src/lib.rs b/src/lib.rs\n..."
  }
}
```

| role | 交接数据 | 文件处理 |
| --- | --- | --- |
| `plan` | `null` | 只收规划文本，丢弃临时文件修改。 |
| `build` | `plan` | 正常退出、回复有效且文件校验成功才导入工作副本。 |
| `review` | 上述字段。单独审查时规划和实现摘要为空 | 只收审查意见，丢弃临时文件修改。 |

正常结束须返回退出码 0，并在标准输出中只写一个 UTF-8 JSON 对象。总输出上限 64 KiB，`text` 须非空且不超过 12000 个字符。诊断信息可写到标准错误。失败时返回非零状态。

```json
{"version":1,"text":"CHANGES_REQUESTED\nsrc/lib.rs 仍排除了等于门槛的订单。请覆盖等值测试。"}
```

审查回复首行独立写 `APPROVE` 或 `CHANGES_REQUESTED`，从第二行开始写依据。没有明确结论或依据时，界面显示「审查结论待确认」。二进制文件、过大的文件、超过 48 KiB 的差异或疑似密钥会阻止自动传递差异，显示「审查未完成」。检查失败、模型建议和用户写回授权相互独立。即使审查建议采纳，也需人工核对并确认写回。

## 本地示例

[DiffReview.cs](agents/DiffReview.cs) 是可直接编译的离线审查器。它只接受 `review` 角色，检查新增行中的冲突标记和行尾空白，不联网、不修改文件。它不会根据这两项检查宣称功能正确。

在 Windows 便携包根目录用 PowerShell 编译到当前目录。

```powershell
& "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /codepage:65001 /platform:x64 /reference:System.Web.Extensions.dll /out:DiffReview.exe .\docs\agents\DiffReview.cs
```

安装后，打开带待审查改动的项目，在「参与成员」中勾选 `DiffReview`，点「仅审查」，核对后运行。锁定离线时禁止启动外部程序，内置「设置 → 实验室 → 团队协作演示」仍可使用。
