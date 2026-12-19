# Agent Bridge — 08: Reasoning workflow and the step timeline

← [AGENT_BRIDGE.md](../AGENT_BRIDGE.md) | [Blueprint INDEX](../INDEX.md) | [07 — Memory](./07-memory.md)

**Built (2026-12-02).** Code: `protocol/src/reasoning.ts` (sizing, phases, `RevisionGuard`, `groupTurn`, `planState`), `protocol/src/agent-docs.ts` (`DESIGNER_PROMPT` phases), `protocol/src/tools.ts` (`set_plan`, `STEP_FIELDS`), `agents/src/agent-adapters.ts` (thinking parsers, effort), `agents/src/agents.ts` (per-turn brief, effort, `revision`), `host/src/domains/agent-tools.ts` (cap notice), `renderer/ui/ChatTimeline.tsx`. Plan: [REASONING_AGENT](../../plan/REASONING_AGENT.md). Tests: `protocol/test/reasoning.test.ts`, `agents/test/thinking-stream.test.ts`, `desktop/test/chat-timeline.test.tsx`. Benchmark: `scripts/bench-chat.mjs`.

---

## Phases

Every turn follows Understand → Plan → Build → Check → Report (`PHASES`). The rules live in `DESIGNER_PROMPT` and `GUIDES.process`: read the canvas state once (at most 1 `inspect` call and no external tools, web research, or image searches unless the request asks for research/references), plan structure in thinking first, emit `set_plan` in the **same turn** as the first `execute` call(s) (never in a standalone round-trip), build in big multi-section batches (fetching needed stock photos via `place_image` / `image()`), run at most one screenshot-backed Check against concrete layout faults only (overlap, overflow/clipping, misalignment, unreadable contrast — no stylistic polish), then reply with what was made, 2-4 key decisions with reasons, and assumptions.

## Task size

The core sizes each request before it starts (`classifyTask(request, { topLevel })`) and checks whether it explicitly asks for web research or an external site/URL reference (`wantsResearch(request)`). It picks a `TaskProfile` and builds `turnBrief(profile, { research })`:

| Size | Effort | Phases | Fix rounds after Check |
|---|---|---|---|
| `edit` (small edit) | `low` | Understand, Build, Report — no `set_plan`, skip Check unless a tool errors | `0` |
| `section` | `medium` | all five — quick self-review, no revision loop unless concrete fault | `1` |
| `page` | `medium` | all five — big multi-section batches, 1 screenshot, concrete faults only | `1` |

Effort mapping: `edit` uses `low`, while `section` and `page` both use `medium` (`page` is not higher than `section` so full pages avoid extra thinking latency). An empty canvas is never an `edit`. `browser`, `capture` and `import_capture` are always in agy's tool list and Claude's `--allowedTools` (2026-12-04: gating them on the current message cut follow-up turns off from the site — [BROWSER/05](../BROWSER/05-capture.md)). The speed gate is at the core instead: when the turn has no research (`wantsResearch` false and no site URL anywhere in the thread, `referenceUrls`), `agent.browser` from that chat run fails at once (`ChatRunner.browserAllowed`; leads, workers and terminal agents are not limited) with a message to design from the request. A URL anywhere in the thread turns research on, so follow-up turns keep the browser and the brief says "capture first, compare in Check". The profile reaches the agent as one line under the request (`turnBrief`) and sets the reasoning depth: Claude warm processes get a `control_request` `apply_flag_settings { effortLevel }` before the turn's message, cold Claude runs `--effort`, Codex `-c model_reasoning_effort=…`; agy has no equivalent. `ChatRunEvent.size` tells clients the size.

## Revision cap

`RevisionGuard` (one per turn) counts fix rounds: a build call (`execute`, `place_svg`) after a check (`screenshot`, `compare`, or a call tagged `phase: "check"`). The host's `agent.execute` / `agent.screenshot` / `agent.compare` routes report each call through `ChatRunner.revision(runId, tool, phase)` (`runId` = `ARCHA_RUN_ID`, a cold run or a warm process); past the cap an `execute` reply starts with a notice to stop fixing, call `done` and list what is left. The call itself still runs. Only calls that went through count: a rolled-back call's retry is not a fix round.

**Fewer failed calls.** The commonest failed `execute` in the benchmarks was a top-level `return x` ("return not in a function"). `AgentExecutor.run` now reruns such a snippet as a function body and prints what it returns (its `var`s stay local; error lines still point at the agent's own snippet). Terminal (listen-mode) agents have no run and no cap.

## Step fields and the plan

Every MCP tool takes `why` (one line), `phase` and `step` on top of its own input (`STEP_FIELDS`). `archa mcp` strips them before the tool runs and passes `phase` on to execute and screenshot. The stream parsers copy them from the tool call into `AgentEvent.tool.meta` (`stepMeta`, which drops bad values), and the chat message keeps them (`ChatMessage.why / phase / step`). `set_plan { steps }` is answered inside `archa mcp`; its steps land on the message as `plan` (a JSON-string array is accepted too). The name is `set_plan`, not `plan`: given a bare `plan`, Claude called a tool named `plan` instead of `mcp__archadev__plan` and got "No such tool". A tool row gets `durationMs` when its result arrives. The step fields are lenient on purpose (`why` any length, `phase` any string, `step` number or string; `phaseLabel` / `stepMeta` clean them): agy once sent `step: "Understand requirements"`, the MCP input check rejected the whole call and the retry cost a model round trip (~35 s).

## Speed

Wall-clock time is the measure (plan REASONING_AGENT → 4). Every turn opens with one short visible line before any tool call (`turnBrief`, `DESIGNER_PROMPT` → Speed); agy, which thinks silently before its first token, gets it as a lone `say` call (`turnBrief({ opener: 'say' })`), while `ChatPanel` shows an immediate `Starting · <size>…` status line until the first model event arrives. Check is one look at the auto-screenshot (no extra `screenshot` / `inspect`), a fix rides with `done`, `set_plan` is not resent to tick steps, and the `done` reply does not ask for another turn. `lint()` flags clipped `frame` nodes even with `absolute: true` (so floating cards never stay sliced by a backdrop frame while decorative bleeds stay exempt). Photos go in the build call (`image(url, …)`), not separate calls. A built-in skill whose rules a pre-loaded guide carries is left out of the skill list (`SKILL_GUIDES`, `skillCoveredBy`: `design-website` ↔ the `landing` guide, which holds its canvas rules). Agent processes start without a host IDE's `ORCA_*` variables (`runEnv`): agy runs the person's global `hooks.json`, and with them set Orca's status hooks reported every tool call to Orca and sometimes failed the call.

## Thinking

| Agent | Source | Notes |
|---|---|---|
| Claude Code | `stream_event` `content_block_start` (thinking) → `thinking_delta` → `content_block_stop` | Needs `--thinking adaptive --thinking-display summarized` (hidden flags, checked on CLI 2.1.332). Without them every delta is empty |
| Codex | `item.started` / `item.completed` of type `reasoning` | One block per item |
| agy | — | Its stream has no reasoning; turns show steps only |

Parsers emit `thinking` (text so far) and `thought` (final text, ms). `ChatRunner` broadcasts `chat.thinking` while a block streams ('' clears) and stores one `role: 'thinking'` message per block (`elapsedMs`). A block with no text still gets a row ("Thought for 6s", not expandable) when it lasted ≥ 1 s — nothing is ever written in its place. Thinking is kept in the conversation file (`<name>-data/chats/`), never in the `.archa`.

## Chat timeline

`ChatPanel` splits a thread into turns (`turnsOf`, by `runId`); `Turn` renders:

| Part | Behaviour |
|---|---|
| Plan card | `planState`: steps before the one the latest call serves are ticked; all when the turn ends |
| Phase groups | `groupTurn`: consecutive steps and thinking rows under their phase (the agent's `phase`, else the tool's usual phase); thinking takes the phase of the step it leads into |
| Step row | Icon, summary, the agent's `why`, running / failed / duration; input and result collapsed behind it |
| Thinking | Live: "Thinking…" with a timer, a fixed 72 px window on the latest lines (no layout jump). Done: one folded line "Thought for Ns" |
| Replies | Markdown; the final one carries the decisions |

Settings → General → **Show thinking** (`archa.showThinking`, per machine, default on) hides thinking rows and the live block; they are still recorded. Autoscroll follows new output only while the thread is scrolled to the bottom.

<!-- backlinks:start — generated by `node scripts/gen-backlinks.mjs`; do not edit by hand -->

---

**Linked from:** [AI_PROVIDERS/04](../AI_PROVIDERS/04-decision-ai.md) · [MCP/01](../MCP/01-transports-tools.md)

**Code:** [`apps/desktop/src/renderer/ui/ChatTimeline.tsx`](../../../apps/desktop/src/renderer/ui/ChatTimeline.tsx) · [`apps/desktop/test/chat-starting.test.tsx`](../../../apps/desktop/test/chat-starting.test.tsx) · [`apps/desktop/test/chat-timeline.test.tsx`](../../../apps/desktop/test/chat-timeline.test.tsx) · [`packages/agents/src/agent-adapters.ts`](../../../packages/agents/src/agent-adapters.ts) · [`packages/agents/src/agents.ts`](../../../packages/agents/src/agents.ts) · [`packages/agents/test/thinking-stream.test.ts`](../../../packages/agents/test/thinking-stream.test.ts) · [`packages/host/src/domains/agent-tools.ts`](../../../packages/host/src/domains/agent-tools.ts) · [`packages/host/test/browser-gate.test.ts`](../../../packages/host/test/browser-gate.test.ts) · [`packages/protocol/src/index.ts`](../../../packages/protocol/src/index.ts) · [`packages/protocol/src/reasoning.ts`](../../../packages/protocol/src/reasoning.ts) · [`packages/protocol/src/rpc.ts`](../../../packages/protocol/src/rpc.ts) · [`packages/protocol/src/tools.ts`](../../../packages/protocol/src/tools.ts) · [`packages/protocol/test/reasoning.test.ts`](../../../packages/protocol/test/reasoning.test.ts) · [`scripts/bench-chat.mjs`](../../../scripts/bench-chat.mjs)
<!-- backlinks:end -->
