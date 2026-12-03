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

## 3. Benchmarks & post-PR #29 optimization

Script: `scripts/bench-chat.mjs` (real runs against a dev app with a temp `ARCHA_HOME`). Same three prompts in one new document: page → section → edit.

**What the first benchmark showed:** full-page runs slowed from **21.2 s** before to **35.3 s** after (+66%) because:
1. `set_plan` cost an extra model round-trip before the first `execute`.
2. `DESIGNER_PROMPT` / `GUIDES.process` encouraged one section per `execute` plus a final `find()` sweep, and Check was strict (7 subjective items + up to 2 fix rounds).

**What we changed (keeping the quality gain):**
- **Same-turn Plan:** `DESIGNER_PROMPT`, `turnBrief`, `set_plan` tool docs/reply, and `GUIDES.process` now require emitting `set_plan` in the **same turn** alongside the first `execute` call(s) — never alone waiting for a response.
- **Bigger Build batches:** page builds combine tokens, page shell, and multiple sections per `execute` where tools allow (1–2 build calls instead of one per section) and drop the trailing `find()` sweep.
- **Lighter Check & tighter limits:** fixed 4-item checklist for concrete layout faults only (overlap, overflow/clipping, misalignment, unreadable contrast — no stylistic polish), at most one screenshot:
  - `edit` (small edit): effort `low`, phases Understand → Build → Report, `revisions: 0` (skip Check entirely unless a tool errored; failed calls do not increment `RevisionGuard`).
  - `section`: effort `medium`, all 5 phases, `revisions: 1` (quick self-review of auto-screenshot; no revision loop unless a concrete layout fault exists).
  - `page`: effort `medium` (already equal to `section`, not lowered further to `low`, documented in `TASK_PROFILES`), all 5 phases, `revisions: 1` (down from 2).

**What the agy Hydrogen benchmark showed:** on `gemini-4-hydrogen-high` (`--only page --warm`), `after` cut tool calls (43 → 20) and `execute` calls (6 → 1), yet total time rose from **352.2 s** (`before`) to **473.3 s** (`after`) because ~**361 s** of the 473 s page run was spent in Understand-phase research (skill/file reads and 5 `browser` image-search calls before `set_plan` and `execute`).
- **Understand phase locked down (2026-12-03):** `DESIGNER_PROMPT`, `GUIDES.process`, and `turnBrief` now require Understand to restate goal, audience, and constraints from the provided canvas state (hard limit: at most 1 `inspect` call and no external tools, web research, browser/URL reads, or image searching) and move straight to Plan+Build. `wantsResearch(request)` in `packages/protocol/src/reasoning.ts` detects explicit research/URL/site-reference prompts (`"research"`, `"look at <url>"`, `"like <site>"`); `browser` is omitted from `agyToolsNote(false)` and Claude `--allowedTools` unless `wantsResearch` is true, while stock photos stay fetchable in Build via `place_image` / `image()`.

## Status

Built and optimized on `zemetia/agent-reasoning` (2026-12-02, Understand phase fixed 2026-12-03). Not built: thinking for agy (its stream has none), per-turn effort for agy.
