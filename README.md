# Knowledge Base

一个终端 TUI 知识管理工具，通过 AI Agent 自动调研、阅读、总结知识条目，并持久化存储到本地 SQLite 数据库。

## 功能概览

### 知识条目管理
- **创建条目**：输入研究主题（prompt）和上下文（URL / Git 仓库 / 本地路径），AI Agent 自动执行调研
- **浏览列表**：支持关键词过滤（`/` 搜索），按时间倒序排列
- **查看详情**：展示条目内容、上下文和最新的 AI 调研结果
- **编辑 / 删除**：修改条目或彻底移除（带确认弹窗）

### AI Agent 自动调研
- Agent 基于 Anthropic Messages API，支持自定义 `base_url`（兼容 DeepSeek、Headroom 等代理）
- **工具链**：
  - `fetch-url` — 抓取网页内容
  - `search` — 语义搜索相关信息
  - `read` — 读取本地文件
  - `write-knowledge` — 结构化输出知识卡片（标题 / 摘要 / 要点 / 详情）
- 实时流式输出，展示 Agent 的思考过程、工具调用和结果
- 支持 `Ctrl+C` 中断运行中的 Agent

### 调研历史（Reviews）
- 每个条目可多次运行 Agent，每次生成独立的 Review 记录
- 记录 token 用量和耗时，方便追踪成本
- 支持查看和删除历史 Review

## 架构

```
┌─────────────────────────────────────────┐
│            Rust TUI (kb)                │
│  ratatui + crossterm + rusqlite         │
│                                         │
│  EntryList → EntryDetail → AgentRunning │
│       ↕           ↕              ↕      │
│     SQLite    ReviewHistory   spawn     │
│                                         │
└────────────────┬────────────────────────┘
                 │ stdin/stdout (JSON lines)
                 ▼
┌─────────────────────────────────────────┐
│         Node.js Agent (TypeScript)      │
│  Anthropic Messages API                 │
│  Tools: fetch-url, search, read,        │
│         write-knowledge                 │
└─────────────────────────────────────────┘
```

## 技术栈

| 层       | 技术                              |
|----------|----------------------------------|
| TUI      | Rust + ratatui + crossterm        |
| 存储     | SQLite (rusqlite, bundled)        |
| Agent    | Node.js + TypeScript              |
| LLM API  | Anthropic Messages（兼容任意代理） |

## 安装

### 前置条件
- Rust (cargo)
- Node.js >= 18
- 设置 API Key：`export ANTHROPIC_API_KEY=sk-...`（或配置 `~/.claude/settings.json`）

### 编译

```bash
# 编译 Rust TUI
cargo build --release

# 编译 Agent
cd agent && npm install && npm run build && cd ..
```

编译产物为 `target/release/kb`。

## 使用

```bash
./target/release/kb
```

### 快捷键

| 页面       | 按键              | 功能               |
|------------|-------------------|-------------------|
| 列表       | `j` / `↓`         | 向下移动           |
| 列表       | `k` / `↑`         | 向上移动           |
| 列表       | `Enter`           | 打开条目详情       |
| 列表       | `n`               | 新建条目           |
| 列表       | `/`               | 过滤搜索           |
| 列表       | `q`               | 退出               |
| 详情       | `e`               | 编辑条目           |
| 详情       | `r`               | 运行 Agent 调研    |
| 详情       | `h`               | 查看调研历史       |
| 详情       | `d`               | 删除条目           |
| 详情       | `Esc` / `q`       | 返回列表           |
| 新建       | `Tab`             | 切换 Prompt/Context |
| 新建       | `a`               | 添加上下文         |
| 新建       | `d`               | 删除选中的上下文   |
| 新建       | `p`               | 提交并运行 Agent   |
| Agent 运行 | `j` / `k`         | 滚动日志           |
| Agent 运行 | `End`             | 跳到底部           |
| Agent 运行 | `Ctrl+C`          | 中断 Agent         |
| Agent 运行 | `Enter`（完成后） | 进入详情           |
| 全局       | `Ctrl+C`          | 退出程序           |

## 数据存储

数据库路径：`~/.local/share/knowledge-base/knowledge.db`

```sql
-- 知识条目
entries (id, prompt, context, created_at, updated_at)

-- AI 调研记录
reviews (id, entry_id, agent_output, token_usage, duration_ms, created_at)
```

## 配置

Agent 自动从以下来源读取 LLM 配置（优先级从高到低）：

1. 环境变量：`ANTHROPIC_API_KEY` / `ANTHROPIC_BASE_URL` / `ANTHROPIC_MODEL`
2. `~/.claude/settings.json` 的 `env` 区段
3. 默认值：`claude-sonnet-4-20250514`

可通过 `KB_MODEL` 环境变量单独指定 Agent 使用的模型。

## License

MIT
