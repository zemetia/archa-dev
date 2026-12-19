import { spawn } from 'node:child_process';
import { existsSync, } from 'node:fs';
import { delimiter, dirname, join } from 'node:path';
import { agyToolList, CORE_GUIDES, DESIGNER_PROMPT, EXECUTE_API_DOC, GUIDE_INDEX, phaseLabel, planSteps, TOOL_NAMES, toolSummary, type Effort, type ModelOption, type Phase } from '@archa/protocol';
import { agyErrorHint } from './agy-tool-schemas';
import { hostToolPaths, anyObject, readJson as readJsonFile } from '@archa/protocol/node';

/*
 * Launch-mode adapters (blueprint AGENT_BRIDGE/01-02), ported from Gungnir's remediate/ package.
 * Each one builds an argv (the prompt is ONE argv element or stdin — never a shell string),
 * parses the CLI's JSON stream into chat events, and lists the models the installed CLI offers.
 */

export type McpCommand = { command: string; args: string[]; env: Record<string, string> };

export type BuildInput = {
  prompt: string;
  /** Per-run MCP server for the archadev tools. */
  mcp: McpCommand;
  mcpConfigFile: string;
  model?: string;
  sessionId?: string;
  /** Settings → MCP servers in the run's config (allowed whole as `mcp__<name>`). */
  extraServers?: string[];
  /** Settings → Skills were mirrored into the run cwd (needs the Skill tool). */
  skills?: boolean;
  images?: Attachment[];
  /** Reasoning depth for this run, scaled to the request's size (blueprint AGENT_BRIDGE/08). */
  effort?: Effort;
  /** Whether the thread works from a web page (the prompt says so; the browser tools are there either way). */
  research?: boolean;
};
/** A chat image saved in the thread folder; `data` is its base64 for CLIs that take images inline. */
export type Attachment = { path: string; mime: string; data: string };

export type Built = { args: string[]; stdin?: string };

/**
 * A persistent process per chat thread that reads one NDJSON message per turn (stream-json input),
 * so follow-ups skip the CLI and MCP start-up (plan CHAT_AGENT, D-11 A).
 */
export type WarmMode = {
  args: (o: Omit<BuildInput, 'prompt'>) => string[];
  /** `first` = first message this process gets; `resumed` = it continues an earlier CLI session. */
  message: (text: string, ctx: { first: boolean; resumed: boolean; images?: Attachment[]; research?: boolean }) => string;
  /** Stops the running turn but keeps the process (and its session) alive. */
  interrupt?: () => string;
  /** A control line that sets the reasoning depth for the next turn (written before its message). */
  effort?: (effort: Effort) => string;
};

/** What a stream line means for the chat. `delta` is in-progress text; `text` is a finished message. */
export type AgentEvent =
  | { kind: 'session'; id: string }
  | { kind: 'delta'; text: string }
  /** Reasoning streaming in (the whole block so far); `thought` closes the block with how long it took. */
  | { kind: 'thinking'; text: string }
  | { kind: 'thought'; text: string; ms: number }
  | { kind: 'text'; text: string }
  /** A tool call: a one-line summary, the full input (`detail`) and an id to pair its result with. */
  | { kind: 'tool'; text: string; detail?: string; callId?: string; meta?: StepMeta }
  /** What a tool call returned (text only, clipped), for the chat's expandable tool rows. */
  | { kind: 'result'; callId: string; text: string; failed: boolean; images?: Array<{ mime: string; data: string }> }
  | { kind: 'error'; text: string }
  | { kind: 'final'; text: string }
  /** End of one turn in a warm process; `costUsd` is the session total so far when the CLI reports it. */
  | { kind: 'turn'; ok: boolean; costUsd?: number };

/** What the agent said about a call (STEP_FIELDS) plus the plan a `plan` call set: feeds the chat timeline. */
export type StepMeta = { why?: string; phase?: Phase; step?: number; plan?: string[] };

export interface StreamParser { line(line: string): AgentEvent[] }

export type Adapter = {
  id: 'claude' | 'agy' | 'codex';
  label: string;
  bin: string;
  /** The CLI gets chat images inside the message; others are told the files' paths to open. */
  inlineImages?: boolean;
  /**
   * Called before a run with the base `archa mcp` command (no --doc/--agent): agy has no per-run
   * MCP flag, so the server is registered in its global config and finds the doc via ARCHA_DOC_ID.
   */
  prepare?: (bin: string, mcp: McpCommand) => Promise<void>;
  build: (o: BuildInput) => Built;
  warm?: WarmMode;
  parser: () => StreamParser;
  models: (bin: string | null, env: Record<string, string>) => Promise<{ models: ModelOption[]; source: string }>;
};

/** The archadev tools a run may call: every tool in the registry (packages/protocol/src/tools.ts). */
export const MCP_TOOLS: readonly string[] = TOOL_NAMES;
export { toolSummary };
/** Windows caps a command line near 32 KiB. */
const MAX_ARG_PROMPT = 28_000;
const MODEL_ID = /^[A-Za-z0-9][A-Za-z0-9._:/[\]@+-]{0,127}$/;

/* ---------------------------------- bins ---------------------------------- */

export function findBin(name: string): string | null {
  // On Windows an extensionless file is npm's sh shim, which spawn() cannot run (ENOENT).
  const exts = process.platform === 'win32' ? ['.exe'] : [''];
  const dirs = (process.env.PATH ?? '').split(delimiter);
  // fnm's per-shell folders vanish when that shell closes; anything saved for later must not point there.
  const stable = dirs.filter((d) => !/fnm_multishells/i.test(d));
  for (const dir of [...stable, ...dirs.filter((d) => !stable.includes(d))]) {
    for (const ext of exts) {
      const p = join(dir, name + ext);
      if (existsSync(p)) return p;
    }
  }
  const home = process.env.USERPROFILE ?? process.env.HOME ?? '';
  const extra = [join(home, '.local', 'bin')];
  if (process.platform === 'win32') extra.push(join(process.env.LOCALAPPDATA ?? join(home, 'AppData', 'Local'), name, 'bin'));
  for (const dir of extra) for (const ext of exts) if (existsSync(join(dir, name + ext))) return join(dir, name + ext);
  return null;
}

function runQuiet(bin: string, args: string[], timeoutMs: number, env: Record<string, string> = {}): Promise<{ out: string; code: number | null }> {
  return new Promise((done) => {
    const child = spawn(bin, args, { shell: false, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, ...env, NO_COLOR: '1' } });
    let out = '';
    const timer = setTimeout(() => child.kill(), timeoutMs);
    child.stdout.setEncoding('utf8').on('data', (c: string) => { out += c; });
    child.stderr.setEncoding('utf8').on('data', (c: string) => { out += c; });
    child.on('error', () => { clearTimeout(timer); done({ out, code: -1 }); });
    child.on('close', (code) => { clearTimeout(timer); done({ out, code }); });
  });
}

const readJson = (p: string) => readJsonFile(p, anyObject, null);
const clip = (t: string, n = 4000) => (t.length > n ? `${t.slice(0, n)}…` : t);

/** The canvas state is a convenience; past the argv limit the agent fetches it with get_state. */
function withState(prompt: string, limit: number) {
  if (prompt.length <= limit) return prompt;
  const cut = prompt.indexOf('\n\n---\nCurrent canvas state');
  return `${cut > 0 ? prompt.slice(0, cut) : prompt.slice(0, limit)}\n\n(Call get_state first to read the canvas.)`;
}

/* --------------------------------- models --------------------------------- */

const CLAUDE_ALIASES: ModelOption[] = [
  { id: 'fable', label: 'Fable', description: 'Latest Fable' },
  { id: 'opus', label: 'Opus', description: 'Latest Opus' },
  { id: 'sonnet', label: 'Sonnet', description: 'Latest Sonnet' },
  { id: 'haiku', label: 'Haiku', description: 'Latest Haiku — fastest' },
];

/** Claude Code aliases plus the models the CLI cached for this account. */
async function claudeModels(_bin: string | null, env: Record<string, string>) {
  const models = [...CLAUDE_ALIASES];
  const dir = env.CLAUDE_CONFIG_DIR || hostToolPaths.claude();
  const files = env.CLAUDE_CONFIG_DIR ? [join(dir, '.claude.json')] : [join(dirname(dir), '.claude.json'), join(dir, '.claude.json')];
  for (const f of files) {
    const extra = readJson(f)?.additionalModelOptionsCache;
    if (!Array.isArray(extra)) continue;
    for (const m of extra as Array<Record<string, unknown>>) {
      const id = typeof m.value === 'string' ? m.value : '';
      if (MODEL_ID.test(id) && !models.some((o) => o.id === id)) models.push({ id, label: String(m.label ?? id), description: typeof m.description === 'string' ? m.description : undefined });
    }
    break;
  }
  return { models, source: 'Claude Code aliases + account model cache' };
}

let agyCache: { at: number; models: ModelOption[] } | null = null;
/** `agy models` prints "<id>\t<label>" per line; cached for 10 minutes (it calls the network). */
async function agyModels(bin: string | null) {
  if (!bin) return { models: [], source: 'agy not installed' };
  if (agyCache && Date.now() - agyCache.at < 600_000) return { models: agyCache.models, source: 'agy models' };
  const { out } = await runQuiet(bin, ['models'], 45_000);
  const models: ModelOption[] = [];
  for (const line of out.split(/\r?\n/)) {
    const [id, label] = line.split('\t').map((p) => p?.trim());
    if (id && MODEL_ID.test(id) && label) models.push({ id, label });
  }
  if (models.length) agyCache = { at: Date.now(), models };
  return { models, source: models.length ? 'agy models' : 'agy models returned nothing (signed in?)' };
}

async function codexModels(_bin: string | null, env: Record<string, string>) {
  const home = env.CODEX_HOME || hostToolPaths.codex();
  const doc = readJson(join(home, 'models_cache.json'));
  const list = Array.isArray(doc?.models) ? (doc.models as Array<Record<string, unknown>>) : [];
  const models: ModelOption[] = [];
  for (const m of list) {
    const id = String(m.slug ?? m.id ?? '');
    if (MODEL_ID.test(id)) models.push({ id, label: String(m.display_name ?? id), description: typeof m.description === 'string' ? m.description : undefined });
  }
  return { models, source: models.length ? 'Codex model cache' : 'No Codex model cache yet (run codex once)' };
}

/* --------------------------------- parsers -------------------------------- */

/** `claude -p --output-format stream-json --verbose --include-partial-messages` */
function claudeParser(): StreamParser {
  let live = '';
  let failed = false;
  // The thinking block being streamed: its content index, text so far and when it started.
  let think: { index: number; text: string; at: number } | null = null;
  return {
    line(line) {
      const ev = parse(line);
      if (!ev) return [];
      const out: AgentEvent[] = [];
      if (typeof ev.session_id === 'string') out.push({ kind: 'session', id: ev.session_id });
      if (ev.type === 'stream_event') {
        const e = ev.event as { type?: string; index?: number; content_block?: { type?: string }; delta?: { type?: string; text?: string; thinking?: string } } | undefined;
        if (e?.type === 'content_block_delta' && e.delta?.type === 'text_delta' && e.delta.text) {
          live += e.delta.text;
          out.push({ kind: 'delta', text: live });
        }
        // Summarised reasoning (--thinking-display summarized); with "omitted" the deltas are empty and only the timing shows.
        if (e?.type === 'content_block_start' && e.content_block?.type === 'thinking') think = { index: e.index ?? 0, text: '', at: Date.now() };
        if (e?.type === 'content_block_delta' && e.delta?.type === 'thinking_delta' && think && e.delta.thinking) {
          think.text += e.delta.thinking;
          out.push({ kind: 'thinking', text: think.text });
        }
        if (e?.type === 'content_block_stop' && think && (e.index ?? 0) === think.index) {
          out.push({ kind: 'thought', text: think.text.trim(), ms: Date.now() - think.at });
          think = null;
        }
        if (e?.type === 'message_start') live = '';
      } else if (ev.type === 'assistant') {
        const content = (ev.message as { content?: Array<Record<string, unknown>> } | undefined)?.content ?? [];
        if (typeof ev.error === 'string') {
          const text = content.map((c) => (typeof c.text === 'string' ? c.text : '')).join('\n').trim() || ev.error;
          failed = true;
          out.push({ kind: 'error', text: clip(ev.error === 'authentication_failed' ? `${text}\n${CLAUDE_SIGN_IN_HINT}` : text) });
          return out;
        }
        for (const c of content) {
          if (c.type === 'text' && typeof c.text === 'string' && c.text.trim()) { live = ''; out.push({ kind: 'text', text: c.text }); }
          if (c.type === 'tool_use') out.push(toolEvent(String(c.name), c.input, typeof c.id === 'string' ? c.id : undefined));
        }
      } else if (ev.type === 'user') {
        const content = (ev.message as { content?: Array<Record<string, unknown>> } | undefined)?.content ?? [];
        for (const c of content) {
          if (c.type !== 'tool_result') continue;
          const body = typeof c.content === 'string' ? c.content : Array.isArray(c.content) ? (c.content as Array<{ text?: string }>).map((x) => x.text ?? '').join('\n') : '';
          const r = resultEvent(body);
          if (r) out.push(r);
          if (typeof c.tool_use_id === 'string') out.push(callResult(c.tool_use_id, body, c.is_error === true, resultImages(c.content)));
        }
      } else if (ev.type === 'result') {
        if (ev.is_error) {
          if (!failed) out.push({ kind: 'error', text: clip(String(ev.result ?? (Array.isArray(ev.errors) ? ev.errors.join('\n') : '') ?? 'Agent run failed')) });
        } else if (typeof ev.result === 'string') out.push({ kind: 'final', text: ev.result });
        out.push({ kind: 'turn', ok: !ev.is_error && !failed, ...(typeof ev.total_cost_usd === 'number' ? { costUsd: ev.total_cost_usd } : {}) });
        failed = false;
        live = '';
      }
      return out;
    },
  };
}

/** `agy --output-format stream-json`: step_update events, text arrives as text_delta per step. */
function agyParser(): StreamParser {
  const text = new Map<number, string>();
  return {
    line(line) {
      const ev = parse(line);
      if (!ev) return [];
      const out: AgentEvent[] = [];
      if (typeof ev.conversation_id === 'string') out.push({ kind: 'session', id: ev.conversation_id });
      const s = ev.step_update as { conversation_id?: string; step_index?: number; state?: string; step_type?: string; text_delta?: string; tool_name?: string; tool_info?: { parameters?: Record<string, unknown> }; error?: string } | undefined;
      if (ev.event === 'step_update' && s) {
        if (s.conversation_id) out.push({ kind: 'session', id: s.conversation_id });
        const i = s.step_index ?? 0;
        if (s.step_type === 'agent_response') {
          const t = (text.get(i) ?? '') + (s.text_delta ?? '');
          text.set(i, t);
          if (s.state === 'DONE') {
            text.delete(i);
            if (t.trim()) out.push({ kind: 'text', text: t.trim() });
          } else if (s.text_delta) out.push({ kind: 'delta', text: t });
        } else if (s.step_type === 'tool' && s.state === 'ACTIVE') {
          const p = s.tool_info?.parameters ?? {};
          // MCP calls come through agy's call_mcp_tool wrapper; show the archadev tool itself.
          const callId = `agy-${i}`;
          out.push(s.tool_name === 'call_mcp_tool' ? toolEvent(String(p.ToolName ?? 'mcp'), p.Arguments, callId) : { kind: 'tool', text: agyToolSummary(s.tool_name ?? 'tool', p), detail: pretty(p), callId });
        } else if (s.step_type === 'tool' && s.state === 'DONE') {
          const output = String((s.tool_info as { output?: unknown } | undefined)?.output ?? '');
          if (s.tool_name === 'call_mcp_tool') {
            const r = resultEvent(output);
            if (r) out.push(r);
          }
          if (output) out.push(callResult(`agy-${i}`, output, output.startsWith('FAILED')));
        } else if (s.step_type === 'error_message' && s.error) out.push({ kind: 'error', text: clip(s.error) + agyErrorHint(s.error) });
      } else if (ev.event === 'result') {
        const r = (ev.result ?? {}) as { status?: string; response?: string; error?: string };
        if (r.status && r.status !== 'SUCCESS') out.push({ kind: 'error', text: r.error ? clip(r.error) + agyErrorHint(r.error) : `Antigravity run ended: ${r.status}` });
        else if (r.response) out.push({ kind: 'final', text: r.response });
        out.push({ kind: 'turn', ok: !r.status || r.status === 'SUCCESS' });
        text.clear();
      }
      return out;
    },
  };
}

/** `codex exec --json` */
function codexParser(): StreamParser {
  const reasoningAt = new Map<string, number>();
  return {
    line(line) {
      const ev = parse(line);
      if (!ev) return [];
      const it = (ev.item ?? {}) as Record<string, unknown>;
      if (ev.type === 'thread.started' && typeof ev.thread_id === 'string') return [{ kind: 'session', id: ev.thread_id }];
      if (ev.type === 'item.completed' && it.type === 'agent_message' && typeof it.text === 'string' && it.text.trim()) return [{ kind: 'text', text: it.text }];
      // Codex reports its reasoning summary as one item; time it from when the item started.
      if (ev.type === 'item.started' && it.type === 'reasoning' && typeof it.id === 'string') { reasoningAt.set(it.id, Date.now()); return []; }
      if (ev.type === 'item.completed' && it.type === 'reasoning' && typeof it.text === 'string' && it.text.trim()) {
        const at = typeof it.id === 'string' ? reasoningAt.get(it.id) : undefined;
        return [{ kind: 'thought', text: it.text.trim(), ms: at ? Date.now() - at : 0 }];
      }
      if (ev.type === 'item.started' && it.type === 'mcp_tool_call') return [toolEvent(String(it.tool ?? 'mcp'), it.arguments, typeof it.id === 'string' ? it.id : undefined)];
      if (ev.type === 'item.completed' && it.type === 'mcp_tool_call' && typeof it.id === 'string') {
        const res = it.result as { content?: Array<{ text?: string }> } | undefined;
        const text = (res?.content ?? []).map((c) => c.text ?? '').join('\n') || String((it.error as { message?: string } | undefined)?.message ?? '');
        return text ? [callResult(it.id, text, it.status === 'failed' || !!it.error)] : [];
      }
      if (ev.type === 'turn.failed' || ev.type === 'error') {
        const msg = (ev.error as { message?: string } | undefined)?.message ?? String(ev.message ?? 'Codex run failed');
        return [{ kind: 'error', text: clip(msg) }];
      }
      return [];
    },
  };
}

function parse(line: string): Record<string, unknown> | null {
  try { return JSON.parse(line) as Record<string, unknown>; } catch { return null; }
}

const CLAUDE_SIGN_IN_HINT = 'Claude Code is not signed in for this run. Sign in from Settings → Agents (add a Claude account), or run `claude` in a terminal and use /login.';

/** agy's own tools (shell, files): show what they touched, so the person can see why the run takes time. */
function agyToolSummary(name: string, p: Record<string, unknown>): string {
  const arg = [p.CommandLine, p.Command, p.Path, p.AbsolutePath, p.File, p.Query, p.Url].find((v) => typeof v === 'string' && v.trim());
  return arg ? `${name} · ${String(arg).replace(/\s+/g, ' ').slice(0, 120)}` : name;
}

/** A failed `execute` rolls back; surface its reason so the person sees why the agent retries. */
function resultEvent(text: string): AgentEvent | null {
  if (!text.startsWith('FAILED')) return null;
  const reason = /^Reason: (.*)$/m.exec(text)?.[1] ?? text.split('\n')[0]!;
  return { kind: 'tool', text: `execute failed · ${reason.slice(0, 160)}` };
}

/** `say` is the agent talking to the person: show it as a message, not a tool line. */
function toolEvent(name: string, input: unknown, callId?: string): AgentEvent {
  const i = (input ?? {}) as Record<string, unknown>;
  if (name.replace(/^mcp__archadev__/, '') === 'say' && typeof i.text === 'string' && i.text.trim()) return { kind: 'text', text: i.text.trim() };
  const detail = toolDetail(input);
  const meta = stepMeta(i);
  return { kind: 'tool', text: toolSummary(name, input), ...(detail ? { detail } : {}), ...(callId ? { callId } : {}), ...(meta ? { meta } : {}) };
}

/** The step fields of a call's input (unchecked: the agent wrote them), cleaned for the timeline. */
export function stepMeta(i: Record<string, unknown>): StepMeta | undefined {
  const m: StepMeta = {};
  if (typeof i.why === 'string' && i.why.trim()) m.why = i.why.replace(/\s+/g, ' ').trim().slice(0, 160);
  const phase = phaseLabel(i.phase);
  if (phase) m.phase = phase;
  const step = typeof i.step === 'string' ? Number(i.step.trim()) : i.step;
  if (typeof step === 'number' && Number.isInteger(step) && step >= 1 && step <= 8) m.step = step;
  // Some models send the array as a JSON string, or items as { title, status }.
  const plan = planSteps(i.steps);
  if (plan.length) m.plan = plan;
  return Object.keys(m).length ? m : undefined;
}

/** Longest tool input / result kept for the chat's expandable rows. */
const MAX_DETAIL = 20_000;
const clipDetail = (s: string) => (s.length > MAX_DETAIL ? `${s.slice(0, MAX_DETAIL)}\n… (${s.length - MAX_DETAIL} more characters)` : s);
function pretty(v: unknown): string | undefined {
  if (v === undefined || v === null || (typeof v === 'object' && !Object.keys(v as object).length)) return undefined;
  return clipDetail(typeof v === 'string' ? v : JSON.stringify(v, null, 2));
}

/** The full input of a tool call: the code an execute ran, otherwise its arguments. */
export function toolDetail(input: unknown): string | undefined {
  const i = (input ?? {}) as Record<string, unknown>;
  if (typeof i.code === 'string') return clipDetail(i.code);
  if (typeof i.svg === 'string') return clipDetail(i.svg);
  return pretty(input);
}

function callResult(callId: string, text: string, failed: boolean, images?: Array<{ mime: string; data: string }>): AgentEvent {
  // Screenshots come back as image blocks or long base64: keep the text around them only.
  const clean = text.replace(/data:image\/[a-z]+;base64,[A-Za-z0-9+/=]{200,}/g, '[image]').replace(/[A-Za-z0-9+/=]{2000,}/g, '[binary]').trim();
  return { kind: 'result', callId, text: clipDetail(clean || '(no text output)'), failed, ...(images?.length ? { images } : {}) };
}

/** Image blocks of a tool result (a browser or capture screenshot), so the chat can show what the agent saw: at most 4. */
export function resultImages(content: unknown): Array<{ mime: string; data: string }> {
  if (!Array.isArray(content)) return [];
  return (content as Array<{ type?: string; source?: { type?: string; media_type?: string; data?: string } }>)
    .filter((c) => c.type === 'image' && c.source?.type === 'base64' && typeof c.source.data === 'string' && /^image\/(png|jpeg|webp)$/.test(c.source.media_type ?? ''))
    .slice(0, 4).map((c) => ({ mime: c.source!.media_type!, data: c.source!.data! }));
}

/**
 * The environment of a design run: ours, minus the variables of a host IDE that launched the app
 * (Orca's ORCA_*). agy runs every hook in the person's global hooks.json; with those variables set,
 * the IDE's status hooks report each tool call to the IDE's pane — seconds per call, and a failing
 * hook blocks the call itself. A design run is not that pane's agent.
 */
export function runEnv(env: NodeJS.ProcessEnv = process.env): NodeJS.ProcessEnv {
  const out: NodeJS.ProcessEnv = {};
  for (const [k, v] of Object.entries(env)) if (!/^ORCA_/i.test(k)) out[k] = v;
  return out;
}

/* -------------------------------- adapters -------------------------------- */

const toml = (v: unknown) => JSON.stringify(v); // JSON strings/arrays are valid TOML values

/*
 * agy does not put MCP tool descriptions in the model's context: it reads them from schema files,
 * which costs minutes of shell/file probing per run. Hand it the tools and the execute API up front.
 */
export function agyToolsNote(research = true): string {
  const mediaHint = research
    ? 'capture reads a whole web page you design from (HTML, CSS, exact copy, section screenshots), browser drives a live page (click, type, scroll, screenshot, source), place_image puts photos in, generate_image makes a new picture from a prompt — never a shell, Python or file tools (read_file only to view a screenshot PNG a reply names): every tool and its parameters are listed here.'
    : 'stock photos go into the build call with execute image(url, parent, { width, height }) (or place_image) — never a shell, Python, web browser, or file tools (read_file only to view a screenshot PNG a reply names): every tool and its parameters are listed here.';
  return `Tools: use ONLY the "archadev" MCP server (call_mcp_tool, ServerName "archadev"): ${agyToolList()}. Every document tool also takes doc (id, .archa path or name). The canvas state is at the end of this message, so start designing right away; ${mediaHint}

execute tool documentation:
${EXECUTE_API_DOC}`;
}

export const AGY_TOOLS_NOTE = agyToolsNote();

/**
 * Claude design runs replace Claude Code's coding system prompt with ours and switch its built-in
 * tools off: about a tenth of the context per step, and nothing to tempt it away from the canvas.
 */
export const CLAUDE_DESIGN_SYSTEM = `${DESIGNER_PROMPT}

The archadev MCP tools are your only tools.

${CORE_GUIDES}

Other guides (read_guide tool):
${GUIDE_INDEX}`;

/*
 * Thinking: in -p mode Claude Code streams thinking blocks with empty text unless the display is
 * "summarized" (hidden CLI flags, checked on 2.1.332). Adaptive: the model decides how much to think.
 */
const claudeArgs = ({ mcpConfigFile, model, sessionId, extraServers = [], skills, effort }: Omit<BuildInput, 'prompt'>) => [
  '--thinking', 'adaptive', '--thinking-display', 'summarized',
  ...(effort ? ['--effort', effort] : []),
  '--setting-sources', 'project,local',
  '--mcp-config', mcpConfigFile, '--strict-mcp-config',
  '--allowedTools', [...MCP_TOOLS.map((t) => `mcp__archadev__${t}`), ...extraServers.map((n) => `mcp__${n}`), ...(skills ? ['Skill'] : [])].join(','),
  '--tools', skills ? 'Skill' : '',
  '--system-prompt', CLAUDE_DESIGN_SYSTEM,
  ...(model ? ['--model', model] : []),
  ...(sessionId ? ['--resume', sessionId] : []),
];

let agyRegistered = '';
export const ADAPTERS: Adapter[] = [
  {
    id: 'claude',
    label: 'Claude Code',
    bin: 'claude',
    // Design runs have no file tools, so pasted images ride in the message as image blocks.
    inlineImages: true,
    // Prompt on stdin (no argv limit, and stdin is closed so the CLI never waits for more).
    // setting-sources without "user": the person's own hooks and plugins stay out of design runs.
    build: ({ prompt, ...o }) => ({
      args: ['-p', '--output-format', 'stream-json', '--verbose', '--include-partial-messages', ...claudeArgs(o)],
      stdin: prompt,
    }),
    warm: {
      args: (o) => ['-p', '--input-format', 'stream-json', '--output-format', 'stream-json', '--verbose', '--include-partial-messages', ...claudeArgs(o)],
      message: (text, { images = [] }) => JSON.stringify({
        type: 'user',
        message: { role: 'user', content: [...images.map((i) => ({ type: 'image', source: { type: 'base64', media_type: i.mime, data: i.data } })), { type: 'text', text }] },
      }),
      interrupt: () => JSON.stringify({ type: 'control_request', request_id: `int-${Date.now()}`, request: { subtype: 'interrupt' } }),
      // Per-turn reasoning depth without restarting the process (the same setting as --effort).
      effort: (effort) => JSON.stringify({ type: 'control_request', request_id: `eff-${Date.now()}`, request: { subtype: 'apply_flag_settings', settings: { effortLevel: effort } } }),
    },
    parser: claudeParser,
    models: claudeModels,
  },
  {
    id: 'agy',
    label: 'Antigravity',
    bin: 'agy',
    // agy has no per-run MCP flag: register (or refresh) the archadev server in its own config.
    prepare: async (bin, mcp) => {
      const key = JSON.stringify(mcp);
      if (agyRegistered === key) return;
      const env = Object.entries(mcp.env).flatMap(([k, v]) => ['--env', `${k}=${v}`]);
      const r = await runQuiet(bin, ['mcp', 'add', ...env, 'archadev', '--', mcp.command, ...mcp.args, '--agent', 'agy'], 30_000);
      if (r.code !== 0) throw new Error(`Could not register the ArchaDev MCP server with agy: ${r.out.trim().slice(0, 300)}`);
      agyRegistered = key;
    },
    build: ({ prompt, model, sessionId, research }) => {
      const note = agyToolsNote(!!research);
      return {
        args: [
          '--dangerously-skip-permissions', '--disable-slash-commands', '--output-format', 'stream-json', '--print-timeout', '30m',
          ...(model ? ['--model', model] : []),
          ...(sessionId ? ['--conversation', sessionId] : []),
          '-p', withState(`${sessionId ? note : `${DESIGNER_PROMPT}\n\n${note}`}\n\n---\n${prompt}`, MAX_ARG_PROMPT),
        ],
      };
    },
    // agy has no system-prompt flag: the designer brief rides on the first message a process gets.
    warm: {
      args: ({ model, sessionId }) => [
        '--dangerously-skip-permissions', '--disable-slash-commands', '--input-format', 'stream-json', '--output-format', 'stream-json',
        ...(model ? ['--model', model] : []),
        ...(sessionId ? ['--conversation', sessionId] : []),
        '-p=',
      ],
      message: (text, { first, resumed, research }) => {
        if (first) {
          const note = agyToolsNote(!!research);
          return JSON.stringify({ event: 'user', message: { content: `${resumed ? note : `${DESIGNER_PROMPT}\n\n${CORE_GUIDES}\n\n${note}`}\n\n---\n${text}` } });
        }
        const researchNote = research ? 'Research requested — you may also use browser { action, … } (search, open, screenshot, images, download) for this request.\n\n' : '';
        return JSON.stringify({ event: 'user', message: { content: `${researchNote}${text}` } });
      },
    },
    parser: agyParser,
    models: (bin) => agyModels(bin),
  },
  {
    id: 'codex',
    label: 'Codex',
    bin: 'codex',
    build: ({ prompt, mcp, model, sessionId, images = [], effort }) => {
      const flags = [
        '--json', '--full-auto', '--skip-git-repo-check',
        '-c', `mcp_servers.archadev.command=${toml(mcp.command)}`,
        '-c', `mcp_servers.archadev.args=${toml([...mcp.args])}`,
        ...Object.entries(mcp.env).flatMap(([k, v]) => ['-c', `mcp_servers.archadev.env.${k}=${toml(v)}`]),
        // wait_workers (orchestrate mode) blocks for minutes; codex gives an MCP call 60 s by default.
        '-c', 'mcp_servers.archadev.tool_timeout_sec=660',
        ...(model ? ['--model', model] : []),
        ...(effort ? ['-c', `model_reasoning_effort=${toml(effort)}`] : []),
        // `=` form: the flag takes several values and must not swallow the `resume` subcommand.
        ...(images.length ? [`--image=${images.map((i) => i.path).join(',')}`] : []),
      ];
      return {
        args: ['exec', ...flags, ...(sessionId ? ['resume', sessionId] : []), '-'],
        stdin: sessionId ? prompt : `${DESIGNER_PROMPT}\n\n---\n${prompt}`,
      };
    },
    parser: codexParser,
    models: codexModels,
  },
];
