import type { ChatMessage } from './index';

/* ----------------------------------------------------------------------------
 * Reasoning workflow of the chat agent (blueprint AGENT_BRIDGE/08, plan REASONING_AGENT).
 * Pure helpers shared by the core (task sizing, revision cap) and the chat panel (phase groups,
 * plan card). No I/O here: everything is unit-tested in test/reasoning.test.ts.
 * ------------------------------------------------------------------------- */

/** The five phases the agent works through; small edits skip Plan and skip Check unless a tool errors. */
export const PHASES = ['understand', 'plan', 'build', 'check', 'report'] as const;
export type Phase = (typeof PHASES)[number];
export const PHASE_LABEL: Record<Phase, string> = { understand: 'Understand', plan: 'Plan', build: 'Build', check: 'Check', report: 'Report' };

export type TaskSize = 'edit' | 'section' | 'page';
export type Effort = 'low' | 'medium' | 'high';
export type TaskProfile = {
  size: TaskSize;
  label: string;
  /** Reasoning depth for the turn (CLI `--effort` / per-turn setting). */
  effort: Effort;
  /** Revision loops allowed after Check before the agent must report what is left. */
  revisions: number;
  phases: readonly Phase[];
};

/**
 * Effort and revision limits per task size:
 * - `edit`:    effort `low`,    revisions 0 (Check skipped unless a tool reported an error; failed calls are not counted)
 * - `section`: effort `medium`, revisions 1 (quick self-review; 0 fix calls unless a concrete layout fault exists)
 * - `page`:    effort `medium`, revisions 1 (kept at `medium`, not higher than `section`, to avoid extra thinking latency; 1 fix round max)
 */
export const TASK_PROFILES: Record<TaskSize, TaskProfile> = {
  edit: { size: 'edit', label: 'small edit', effort: 'low', revisions: 0, phases: ['understand', 'build', 'report'] },
  section: { size: 'section', label: 'new section', effort: 'medium', revisions: 1, phases: PHASES },
  page: { size: 'page', label: 'full page', effort: 'medium', revisions: 1, phases: PHASES },
};

const PAGE = /\b(landing|website|web ?site|home ?page|full page|whole page|web ?app|app|dashboard|screens|flow|onboarding|portfolio|halaman|situs)\b/i;
const SECTION = /\b(section|sections|hero|footer|header|navbar|nav|pricing|faq|testimonials?|features?|form|table|modal|card|cards|grid|gallery|banner|cta|bagian|seksi)\b/i;
const ADD = /\b(add|create|insert|build|design|make (a|an)|tambah(kan)?|buat(kan)?)\b/i;
const EDIT = /\b(make|change|move|resize|rename|recolou?r|align|fix|swap|replace|bigger|smaller|larger|wider|narrower|bolder|darker|lighter|increase|decrease|adjust|tweak|update|set|color|colour|font|spacing|padding|ubah|ganti|perbesar|perkecil|geser|warna)\b/i;

const ASSET_EXT = 'png|jpe?g|webp|gif|svg|pdf|archa|json|md|txt|ts|tsx|js|jsx|css|html|csv';
const URL_REF = /\b(?:https?:\/\/|www\.)\S+|\blocalhost:\d+\b/i;
const RESEARCH_WORDS = /\b(?:research|riset|web search|search (?:the )?web|look up|competitors?|benchmark(?:ing)?|browse|cari tahu|referensi)\b/i;
const SITE_REF = new RegExp(
  `\\b(?:look at|visit|open|check|inspect|study|follow|match|copy|clone|like|similar to|inspired by|reference|lihat|mirip)\\s+(?:https?:\\/\\/|www\\.|localhost\\b|[a-z0-9][a-z0-9-]*(?:\\.(?!(?:${ASSET_EXT})\\b)[a-z]{2,}){1,2}\\b|(?:this|that|the)\\s+(?:site|website|url|link|web ?page)|[a-z0-9][a-z0-9-]*\\s+(?:site|website))`,
  'i',
);

/**
 * Whether the request explicitly asks for web research or an external website/URL reference.
 * Design requests without it skip browser/web research in Understand and move straight to Plan+Build.
 */
export function wantsResearch(request: string): boolean {
  const text = request.replace(/\s+/g, ' ').trim();
  return URL_REF.test(text) || RESEARCH_WORDS.test(text) || SITE_REF.test(text);
}

/** Web pages named in these messages (http(s) URLs and www. domains), first mention first, at most 6. */
export function referenceUrls(texts: string[]): string[] {
  const out: string[] = [];
  for (const t of texts) {
    for (const m of t.matchAll(/\b(?:https?:\/\/|www\.)[^\s<>"'`)\]]+/gi)) {
      const url = m[0].replace(/[.,;:!?]+$/, '');
      const full = /^https?:/i.test(url) ? url : `https://${url}`;
      if (!out.includes(full)) out.push(full);
    }
  }
  return out.slice(0, 6);
}

/**
 * How big a request is, so reasoning depth, phases and the revision cap scale with it.
 * `topLevel` = top-level nodes already on the canvas (an empty canvas never gets a small edit).
 */
export function classifyTask(request: string, ctx: { topLevel: number }): TaskSize {
  const text = request.replace(/\s+/g, ' ').trim();
  const adds = ADD.test(text) && !/^\s*(make|change)\b/i.test(text);
  if (ctx.topLevel === 0) return SECTION.test(text) && !PAGE.test(text) ? 'section' : 'page';
  if (!adds && EDIT.test(text) && text.length <= 240) return 'edit';
  if (adds && SECTION.test(text)) return 'section';
  if (PAGE.test(text)) return 'page';
  return text.length <= 120 && EDIT.test(text) ? 'edit' : 'section';
}

/** The per-turn brief the agent gets with the request: size, phases, batching, research limit and check rules. */
export function turnBrief(p: TaskProfile, opts: { research?: boolean; opener?: 'text' | 'say' } = {}): string {
  const research = !!opts.research;
  const phases = p.phases.map((ph) => PHASE_LABEL[ph]).join(' → ');
  // First visible output (plan REASONING_AGENT → Speed): one line before the work. Models that think
  // silently before their first token (agy/Gemini: 25 s on a page) get it as a lone, cheap first call.
  const open = opts.opener === 'say'
    ? 'Your FIRST action, before you plan or think in depth: call say { text } alone with one short line (what you will build), then continue.'
    : 'Open with one short visible line (what you will build) before any tool call.';
  // Every extra tool call is a model round trip (5-20 s with agy): photos go in the build call itself.
  const photos = 'Stock photos the design needs (place_image / image()) go in the build call itself with image("https://…", parent, { width, height }) (or one place_image), never as open-ended research.';
  if (p.size === 'edit') {
    const understand = research
      ? 'Small edit: restate goal and constraints, read the web reference with capture { url, section } if the edit depends on it (cached: instant), and find the target in the canvas state (at most 1 inspect call on the canvas).'
      : 'Small edit: restate goal and constraints, and find the target in the canvas state (at most 1 inspect call; NO external tools, web research, browser/URL reads, or image searching).';
    return `Task size: ${p.label} → phases ${phases}. ${open} ${understand} Make every change in ONE execute, then done. No set_plan. Skip Check entirely (no extra screenshot, no follow-up polish) unless a tool reported an error. Change only what was asked. Give every tool call why (one line) and phase.`;
  }
  const understand = research
    ? 'Understand: restate goal, audience, constraints, read the canvas state once (at most 1 inspect call), and capture { url } every web page the person named BEFORE Plan+Build — never design a site from memory or a summary. capture gives the section list, tokens, exact copy and screenshots; call capture { url, section } for the sections you build, and use the copy word for word. To copy a page or section 1:1, import_capture { url, section } it instead of rebuilding by hand. Use browser (open, click, scroll, hover, screenshot, source) only for what a capture cannot show: menus, hover states, other pages of the site.'
    : 'Understand: restate goal, audience, constraints, and read the canvas state once (at most 1 inspect call; NO external tools, NO web research, NO browser/URL reads, and NO image searching), then move straight to Plan+Build.';
  const planRule = `Emit set_plan { steps } (${p.size === 'page' ? '4-6' : '3-4'} short steps) in the SAME turn/message as your first execute call${p.size === 'page' ? '(s)' : ''} — never call set_plan on its own and wait for a reply — and tag each build call (including the first) with step, why (one line) and phase. The card ticks steps off from those step numbers: never resend set_plan to mark progress.`;
  const buildRule = p.size === 'page'
    ? 'Build in large batches: combine tokens, page shell, and multiple sections per execute call where tools allow (aim for 1-2 build calls, not one per section). Keep the code compact — writing it is the slowest part of the turn: small helper functions for repeated parts (a card, a row, a link), no comments beyond one per section, no properties that repeat a default.'
    : 'Build the section in one execute where possible.';
  const checkRule = p.size === 'page'
    ? `Check: ONE look at the auto-screenshot of your last build call (its PNG path is in the reply; open it once if you cannot see it) — no screenshot or inspect call unless the reply has no screenshot — against the fixed checklist (no overlap, no overflow/clipping, no misalignment, readable contrast). Fix ONLY concrete layout faults (no stylistic polish) in at most ${p.revisions} revision call, sent in the same message as done (no second look), and report what is left.`
    : `Check: quick self-review of the auto-screenshot against the fixed checklist (no overlap, no overflow/clipping, no misalignment, readable contrast); do NOT run a revision loop unless there is a concrete layout fault (at most ${p.revisions} fix call, no stylistic polish).`;
  const refCheck = research ? ' When you built from a captured page, Check with compare(node, the section or full-page PNG path from capture) and fix the worst regions it names.' : '';
  return `Task size: ${p.label} → phases ${phases}. ${open} ${understand} ${planRule} ${buildRule} ${photos} ${checkRule}${refCheck}`;
}

const TOOL_PHASE: Record<string, Phase> = {
  get_state: 'understand', inspect: 'understand', read_guide: 'understand', read_skill: 'understand', recall: 'understand',
  list_documents: 'understand', open_document: 'understand', browser: 'understand', reference: 'understand',
  plan: 'plan', set_plan: 'plan',
  execute: 'build', place_svg: 'build', place_image: 'build', new_document: 'build', delegate: 'build', wait_workers: 'build', tell_worker: 'build',
  screenshot: 'check', compare: 'check', export_svg: 'check',
  done: 'report', remember: 'report', forget: 'report', save_document: 'report',
};

/** The tool name of a chat tool row ("execute · hero · 12 lines" → "execute"). */
export const toolOf = (text: string) => text.split(' · ')[0]!.trim().replace(/^mcp__archadev__/, '');

/** A call's phase: what the agent said it was doing, else what the tool usually means. */
export function phaseOf(tool: string, said?: string): Phase {
  if (said && (PHASES as readonly string[]).includes(said)) return said as Phase;
  return TOOL_PHASE[tool] ?? 'build';
}

/**
 * Counts revision loops in one turn: a build call (execute / place_svg) that follows a check
 * (screenshot, compare, or a call the agent tagged "check") starts one. Past the cap, every further
 * build call gets a notice telling the agent to stop fixing and report what is left.
 */
export class RevisionGuard {
  loops = 0;
  private checked = false;
  private builds = 0;
  constructor(readonly cap: number) {}

  call(tool: string, said?: string): string | undefined {
    const phase = phaseOf(tool, said);
    if (tool === 'screenshot' || tool === 'compare') { this.checked = true; return undefined; }
    if (tool !== 'execute' && tool !== 'place_svg') return undefined;
    this.builds++;
    const revision = this.builds > 1 && (this.checked || phase === 'check');
    this.checked = false;
    if (!revision) return undefined;
    this.loops++;
    if (this.loops <= this.cap) return undefined;
    return `Revision cap reached (${this.cap} fix call${this.cap === 1 ? '' : 's'} for this task). Do not keep fixing: call done and list the remaining issues in your report.`;
  }
}

/* ------------------------------ chat timeline ------------------------------ */

/** A step row of the timeline: one tool call or one thinking block. */
export type StepItem = ChatMessage & { phase: Phase };
export type TurnBlock = { kind: 'phase'; phase: Phase; items: StepItem[] } | { kind: 'message'; message: ChatMessage };

/**
 * One turn's messages as the chat shows them: consecutive tool calls and thinking blocks grouped under
 * their phase; replies, statuses and errors stay on their own. Thinking takes the phase of the step it
 * leads into (else the previous one, else Understand).
 */
export function groupTurn(messages: ChatMessage[]): TurnBlock[] {
  const out: TurnBlock[] = [];
  const phases: Array<Phase | null> = messages.map((m) => (m.role === 'tool' ? phaseOf(toolOf(m.text), m.phase) : null));
  let last: Phase = 'understand';
  messages.forEach((m, i) => {
    if (m.role !== 'tool' && m.role !== 'thinking') { out.push({ kind: 'message', message: m }); return; }
    let phase = phases[i];
    if (!phase) {
      // Thinking: the next tool call in the same run of steps, else where the agent already was.
      for (let j = i + 1; j < messages.length && (messages[j]!.role === 'tool' || messages[j]!.role === 'thinking'); j++) if (phases[j]) { phase = phases[j]!; break; }
      phase ??= last;
    }
    last = phase;
    const prev = out.at(-1);
    if (prev?.kind === 'phase' && prev.phase === phase) prev.items.push({ ...m, phase });
    else out.push({ kind: 'phase', phase, items: [{ ...m, phase }] });
  });
  return out;
}

export type PlanState = { items: string[]; done: number; current: number };

/**
 * The plan card of a turn: the last `plan` call's steps. Steps before the one the latest call works on
 * are done; all of them once the turn has finished.
 */
export function planState(messages: ChatMessage[], finished: boolean): PlanState | null {
  let at = -1;
  for (let i = messages.length - 1; i >= 0; i--) if (messages[i]!.role === 'tool' && messages[i]!.plan?.length) { at = i; break; }
  if (at < 0) return null;
  const items = messages[at]!.plan!;
  let current = 0;
  for (const m of messages.slice(at + 1)) if (m.role === 'tool' && typeof m.step === 'number') current = Math.max(current, Math.min(items.length, m.step) - 1);
  if (finished) return { items, done: items.length, current: items.length };
  return { items, done: current, current };
}
