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

## 4. Speed: wall-clock time, not step count (2026-12-03, `zemetia/agent-faster`)

PR #29 cut steps but was slower on the agy page run (first output 5.2 → 13.8 s, total 352 → 442 s). Where the 442 s went (agy transcript `transcript_full.jsonl`, `--warm --only page`):

| Phase | Seconds | What happened |
|---|---:|---|
| Understand | ~192 | `read_skill design-website` (rejected first: `step: "Understand requirements"` failed the MCP input check, ~35 s), SKILL.md 350 lines via `read_file` ×2, `archadev-tools.md`, `canvas-landing.js`, then `read_file place_image.json` (the tool schema, ~50 s) |
| Plan + Build | ~170 | 10.7k-token build call; `set_plan` blocked by a failing Orca `PreToolUse` hook (Orca env leaked into agy), `setProps` on a main → rollback + retry, `icon('instagram')` → rollback + retry |
| Check + Report | ~80 | `read_file` of the screenshot PNG, `done`, then a separate reply turn |

**What changed and why**
- **No reading before Build.** A built-in skill whose rules a pre-loaded guide carries is left out of the skill list (`SKILL_GUIDES`, `skillCoveredBy`); the `landing` guide now holds design-website's five canvas rules. The skill index no longer says "read it first"; the agy tool note says every tool and parameter is listed (no schema files); `archadev-tools.md` now teaches 1-2 build calls and one look, desktop only unless asked.
- **No rejected calls over labels.** `STEP_FIELDS` and `set_plan` accept what Gemini sends (`step: "2"`, `phase: "Build"`, long `why`, plan items as `{ title, status }`); `phaseLabel` / `planSteps` clean them.
- **Fewer rolled-back executes.** `setProps` on a main sets its defaults; `icon("instagram")` without a set falls back to `logos:`, tabler `brand-`, then any set.
- **No IDE hooks in the way.** Agent processes start without `ORCA_*` (`runEnv`), so Orca's status hooks in agy's global `hooks.json` stop reporting (and sometimes blocking) every tool call.
- **Browser refused in the core** on turns without research (`ChatRunner.browserAllowed`), also for agy and warm processes.
- **Early first output + immediate UI status.** Every brief opens with one visible line; agy (no thinking stream, ~25 s of silent thinking before its first tool call) gets it as a lone `say` call first. Because agy's model + safety monitor floor is ~11-15 s, `ChatPanel` now renders `Starting · <size>…` with a live timer the instant `chat.run` begins until the first model event arrives.
- **Cheaper Check and clipping guard.** One look at the auto-screenshot (no extra `screenshot` / `inspect`), the fix rides with `done`, no `set_plan` resends; photos go in the build call; compact build code; the `done` reply no longer asks for another turn. `lint()` (`packages/core/src/lint.ts`) now flags clipped `frame` nodes even when `absolute: true` (catching floating cards sliced by a stage backdrop while keeping decorative shape/text/SVG bleeds exempt) and walks unclipped wrappers up to clipping ancestors; `GUIDES.landing` reminds agents to set `clip: false` on hero stage backdrops when a floating notice overhangs.
- **Tried and dropped:** a warm-up setup turn carrying the brief. It cut the person's turn to 5 s after setup, but agy queues the person's message behind it (~25 s): worse first output whenever they type fast.

**Benchmarks** (agy `gemini-4-hydrogen-high`, `--warm --only page`, one run each, dev app, temp `ARCHA_HOME`):

| Run | First output (model) | UI status | Total | Tool calls | Revisions |
|---|---:|---:|---:|---:|---:|
| Before PR #29 (a20eff0) | 5.2 s | — | 352 s | 43 | 1 |
| PR #29 (main, 9272dac) | 13.8 s | — | 442 s | 17 | 0 |
| This branch, final | 15.0 s | 0 s (`Starting · full page…`) | 275 s | 14 | 1 |

Per-phase breakdown of the final run (`275.0 s` total; client UI shows `Starting · full page…` at `0.0 s`):
- **Understand + Opener** (`0.0 → 15.0 s`, `15.0 s`): `say` opener at `15.0 s` (no `read_skill` / `inspect` calls; `agy` global `runpod` MCP OAuth fails during setup in `~1.8 s`, outside ArchaDev's config).
- **Plan + Build** (`15.0 → 196.5 s`, `181.5 s`): `set_plan` (`87.9 s`, `10.7 s`), batched `execute` calls + 4 retried `execute` calls settled by `183.9 s` (baseline with 0 failed executes was `122 s`).
- **Check** (`196.5 → 236.6 s`, `40.1 s`): `read_file` of the auto-screenshot PNG (`196.5 s`) + 1 `execute` fix (`227.1 s`, `9.5 s`) clearing the floating badge overlap with `clip: false` on the hero backdrop (no clipping on the final PNG).
- **Report** (`236.6 → 275.0 s`, `38.4 s`): `done` (`236.6 s`, `10.0 s`) + final summary reply (`262.2 s`).

Intermediate runs on this branch: no skill reads 27.5 s / 196 s (7 tools); + `say` opener 11.1 s / 341 s; + lenient `set_plan` 14.6 s / 339 s (both with a 3-call Check); one-look Check 12.6 s / 179 s (4 tools + `say`); post-merge baseline 14.6 s / 266 s (5 tools, 1 revision, before the floating-frame clipping guard). A run under heavy machine load (hook timeouts, a 150 s render timeout) took 733 s and is not counted.

**What is left (agy's floor):** with this prompt agy needs ~1.3 s to accept a message, ~1.8 s for global MCP setup (including the user's global `runpod` OAuth failure — `agy` has no `--strict-mcp-config` flag to exclude non-ArchaDev MCP servers per run), and ~3-4 s of model time even for a one-word reply (probe), so ≤ 5 s model output is not reached on agy: its first model event is the `say` at 11-15 s (covered immediately in the UI by `Starting · <size>…`). Each agy tool call also runs agy's own safety monitor (~1 s) and the person's global hooks (Orca's PowerShell hooks: 6-15 s per call while the app runs); `--settings` cannot switch hooks off per run.

## Status

Built and optimized on `zemetia/agent-reasoning` (2026-12-02, Understand phase fixed 2026-12-03); speed pass, client-side starting indicator, and floating-frame clipping guard on `zemetia/agent-faster` (2026-12-04). Not built: thinking for agy (its stream has none, `showThinking` included), per-turn effort for agy.
