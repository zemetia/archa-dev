# Chat Agent Reasoning — Plan

← [Plan INDEX](./INDEX.md) | Related: [CHAT_AGENT](./CHAT_AGENT.md), blueprint [AGENT_BRIDGE/08](../blueprint/AGENT_BRIDGE/08-reasoning.md)

**Goal (owner, 2026-12-02):** the chat agent shows its thinking at every step and designs more rationally, without getting slower.

---

## 1. What we measured first (Step 1)

| Question | Finding |
|---|---|
| Model / provider | The person's own agent CLI (Claude Code by default; agy, Codex), warm process per thread. Benchmarks: Claude Code 2.1.332, `--model sonnet` |
| Prompt | `DESIGNER_PROMPT` as Claude's system prompt; numbered rules, "do not explain your plan", 2-3 line summary |
| Thinking | **Never reached the chat.** Claude Code in `-p` stream-json mode sends thinking blocks with **empty text** (display "omitted") unless `--thinking-display summarized` is passed (hidden flag); and the stream parser ignored `thinking_delta` anyway. Codex `reasoning` items were dropped too |
| Tool sequencing | Canvas state rides on the message; execute replies auto-screenshot; no phases, no plan, no cap on fix rounds |

## 2. Decisions

| # | Decision | Why |
|---|---|---|
| 1 | Show the provider's **real** reasoning only: Claude summaries (`--thinking adaptive --thinking-display summarized`), Codex reasoning items. agy streams none: its turns show steps without thinking rows | Owner: "never fake it" |
| 2 | Size every request (`classifyTask`: small edit / section / page) and scale effort, phases and the revision cap from it | Reasoning must not slow small edits |
| 3 | Effort per turn on a warm process via `control_request apply_flag_settings {effortLevel}` (Claude), `--effort` cold, `model_reasoning_effort` for Codex | Keeps warm sessions (D-11) |
| 4 | `why` / `phase` / `step` on every tool call; a local `set_plan` tool (no core round-trip) feeds the plan card | One-line rationale per step without extra calls |
| 5 | Revision cap enforced in the core: past it, execute replies carry a notice to stop and report | Prompt rules alone do not stop loops |
| 6 | Thinking rows live in the chat history (`<name>-data/chats/`), never in the `.archa` | Owner: not saved into the design document |

## 3. Benchmarks

Script: `scripts/bench-chat.mjs` (real runs against a dev app with a temp `ARCHA_HOME`). Same three prompts in one new document: page → section → edit. Results and screenshots are in the PR description.

## Status

Built on `zemetia/agent-reasoning` (2026-12-02). Not built: thinking for agy (its stream has none), per-turn effort for agy.
