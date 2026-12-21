import { BUNDLED_FONTS } from './fonts';

/** Shared text for agents: MCP tool descriptions and the launched-run system prompt. Written by us (clean-room). */

export const EXECUTE_API_DOC = `Run a JavaScript snippet against the open ArchaDev document. The whole snippet is ONE transaction: if anything throws, nothing changes.

API (ids are strings; any ref may be a node id or a unique node name):
  insert(parentRef | null, node, index?) -> id        null = the page. node = { type: "frame"|"rect"|"ellipse"|"polygon"|"path"|"text"|"image"|"sticky"|"embed"|"group"|"connector", name, ...props, children?: [node...] }
  update(ref, patch)                                  e.g. update(card, { fills: ["#fff"], cornerRadius: 12 })
  move(ref, parentRef, index?)   remove(ref)
  copy(ref, parentRef?, { x?, y?, index?, name? }) -> id   unlinked copy of a subtree; default: next to the source
  get(ref, { depth? })  children(ref)  getPage()  getSelection()
  find(visitor, { under: ref, limit? })              visitor(node) returns true to collect, 'skip' to prune
  findEmptySpace(width, height) -> { x, y }          place new top-level frames here so they never overlap
  components() -> [{ id, name, description, width, height, instances }]
  makeComponent(frameRef, description, { props?, set?, variant? }) -> id   turn a finished frame into a reusable component (the "main").
      props: { label: { type: "text", node: labelRef }, showIcon: { type: "boolean", node: iconRef } } (text sets that layer's text, boolean shows/hides it)
      set + variant: mains with the same set are variants, e.g. makeComponent(btnLg, "", { set: "Button", variant: { size: "lg", tone: "primary" } })
  instance(componentRef, parentRef | null, { x?, y?, index?, name?, props? }) -> id   linked copy; props may include variant values ({ label: "Buy", size: "lg" })
  setProps(instanceRef, { label: "Buy now", showIcon: false, size: "sm" })   set props; a variant value swaps the instance to that variant. On a main it sets the default (its own layers)
  syncInstances(componentRef) -> count               after editing a main, push the change to every instance. Edits made on one instance (its text, a fill) are overrides and survive the sync
  resetInstance(instanceRef)                         drop an instance's overrides and props (back to its main)
  fromLibrary("library:id", parentRef | null, { x?, y? }) -> id   place a shared library component (first use adds a local main, then instances)
  variables() -> [{ name, type, value, bound }]       the document's tokens (colours as hex), bound = layers following it
  setVariable(name, value) -> name                   create/update a token: "#hex" = colour, number = number, else string. Every layer bound to it updates
  Tokens: write "$name" as a value to bind it — fills: ["$color/accent"], strokes: ["$color/border"], cornerRadius: "$radius/md", gap: "$space/4", padding: "$space/6", fontSize: "$type/h1".
      Bound layers follow setVariable; setting a bound property to a literal unbinds it. bind(ref, { fill | stroke | cornerRadius | gap | padding | "fills.1.color": "color/x" }), unbind(ref, paths?)
  image(src, parentRef | null, { width?, height?, fit?, cornerRadius?, name?, x?, y?, index?, ...props }) -> id
      a photo from a local file path / file:// / http(s) URL: the host copies a file into the document's <name>-data/assets/ folder and sizes the node from the file (give width or height to scale, both to set the box). Never send base64 when you have a file
  resolveComment(id)                                 mark a review comment done after you changed what it asked
  align(refs, "left"|"center"|"right"|"top"|"middle"|"bottom", { to?: "parent"|"selection" })   one layer aligns in its parent, several to their bounds; layers in auto layout set the parent's align/justify instead
  distribute(refs, "horizontal"|"vertical", { gap? })  equal spacing (3+ layers), or pack with a fixed gap
  wrap(refs, { layout?: "row"|"column"|"auto", gap?, padding?, name?, ...frame props }) -> id   put sibling layers in a new frame at their place (auto layout when layout is set)
  group(refs, { name? }) -> id   group layers in place (box = union of children, kept fitted); ungroup(refs) -> ids   release groups/frames into their parent, kept in place
  outline(ref?, { depth? }) -> text                  compact tree (sizes, layout, fills, text, context notes); print(outline(card)) to read a design cheaply
  icon(name, parentRef | null, { size?, color?, strokeWidth?, index?, x?, y?, name? }) -> id   icon as a vector. "search" = lucide; other sets by prefix:
      tabler:, tabler-filled:, ph: (Phosphor) ph-thin: ph-light: ph-bold: ph-fill:, hero: (Heroicons outline) hero-solid: hero-mini: hero-micro:,
      logos:<brand> (brand logo in its brand colour, e.g. logos:github, logos:google, logos:stripe), my:<name> (icons the person uploaded)
  icons(query, { set?, limit? }) -> [refs]           search every set, best first (e.g. icons("github") → "logos:github", …)
  svg(markup, parentRef | null, { width?, height?, x?, y?, index?, name?, mode? }) -> id   SVG you wrote (illustration, logo mark, chart, pattern) as a drawing:
      editable vector layers when every shape converts, else an exact image (gradients, <text>, filters…); the reply says which. mode "vector" fails instead of using an image.
      Never put SVG markup in a text node. The place_svg tool does the same without escaping the markup in JS.
  screenshot(ref, { scale? })                        attach an image of the node to the reply (a call that creates nodes and asks for none gets one of its new top node automatically)
  print(...values)

Node props: name (always set one), x, y, width, height, visible, opacity, rotation (degrees clockwise about the box centre; x/y/width/height stay the upright box), absolute (opt out of the parent's auto layout), context (a note for agents),
  sizing: { horizontal, vertical } each "fixed"|"hug"|"fill" (shorthand sizing: "hug"),
  fills: stack bottom → top (the last one is on top), each "#hex" | "$token" | { color } | { type: "linear-gradient", angle (CSS degrees: 180 = top→bottom, 90 = left→right), stops: ["#hex", ...] or [{ position 0–1, color }] }
    | { type: "radial-gradient", center: { x, y }, radius: { x, y } (fractions of the box), stops } | { type: "image", src (data:/https URL), fit "crop"|"fit"|"fill"|"tile", opacity }.
    Photo with a scrim: fills [image, { type: "linear-gradient", angle: 180, stops: ["#00000000", "#000000b3"] }]. For a web photo use place_image { fillOf: frame } instead of src.
  strokes: ["#hex" | { color, width, align: "inside"|"center"|"outside" }],
  effects: [{ type: "drop-shadow"|"inner-shadow", color, x, y, blur } | { type: "layer-blur"|"background-blur", radius }]
    GLASS (frosted / blurred nav, card or panel over a photo or gradient) = background-blur: it blurs whatever is BEHIND the layer, so give the layer a
    see-through fill and put it over content: { fills: ["#ffffff1f"], strokes: [{ color: "#ffffff33", width: 1 }], backdropBlur: 16 } (dark glass fill "#0b0b0e80").
    Shorthands: backdropBlur: 16 (= CSS backdrop-filter: blur(16px), also accepted) adds a background-blur; blur: 8 (= CSS filter: blur(8px)) blurs the layer itself.
    Lint "effect/blur-hidden" means the glass fill is opaque or missing.
  frame: layout "none"|"row"|"column", gap, padding (number, [y, x], [t, r, b, l] or {top,right,bottom,left}), align (cross axis) "start"|"center"|"end",
    justify (main axis) "start"|"center"|"end"|"space-between"|"space-around", clip, cornerRadius. CSS names work too (alignItems, justifyContent, flexDirection, borderRadius).
    GRID = wrap: N → at most N items per line, the next item starts a new line (like CSS grid-template-columns: repeat(N, 1fr)).
      layout "row" + wrap 3 → 3 columns, rows added as needed (6 items = 2 rows, 7 items = 3 rows); layout "column" + wrap 3 → 3 per column, then a new column.
      gap = space between items in a line, lineGap = space between lines (default = gap). Columns share the frame width equally (fixed/fill frame)
      or are as wide as their widest item (hug frame); children with sizing.horizontal "fill" take the whole cell. justify/align place an item inside its cell.
      Shorthands: columns: 3 (or gridTemplateColumns: "repeat(3, 1fr)", layout: "grid") = layout "row" + wrap 3; rows: 2 = layout "column" + wrap 2; rowGap / columnGap work.
      Example card grid: insert(page, { type: "frame", name: "Features", layout: "row", columns: 3, gap: 24, rowGap: 32, sizing: { horizontal: "fill", vertical: "hug" },
        children: items.map((t) => ({ type: "frame", name: t, layout: "column", padding: 24, sizing: { horizontal: "fill", vertical: "hug" }, children: [...] })) })
  rect: cornerRadius · polygon: sides (3+) · path: d (SVG path data), viewBox {x,y,width,height} stretched to width/height, fillRule, lineCap, lineJoin
  image: src = "asset:images/…" (the document's <name>-data/assets/ folder), a local file path, file:// or http(s) URL — files and data: URLs are copied into the folder on arrival; prefer image(); fit "crop"|"fit"|"fill", cornerRadius · sticky: text, fontSize (a note on the canvas, not part of a screen) · embed: url (live web page on the canvas, for reference)
  connector: a line for flowcharts, workflows and page maps: start, end (a node id, or { nodeId, side: "auto"|"top"|"right"|"bottom"|"left" }, or a free point { x, y }),
    routing "elbow" (90°, default)|"straight", cornerRadius (elbow rounding, default 8), startCap/endCap "none"|"arrow"|"dot" (default end arrow), strokes. Insert it on the page (parent null) AFTER the nodes it joins; it follows them when they move, so never set its x/y/width/height
  text: text, fontFamily, fontSize, fontWeight (100–900), lineHeight (multiplier), letterSpacing, textAlign, textSizing "auto-width"|"auto-height"|"fixed",
    fontStyle "normal"|"italic", underline, strikethrough, textCase "none"|"upper"|"lower"|"title", list "none"|"bullet"|"number" (one item per line),
    spans: rich text in ONE node — [{ start, end, color | fills, fontWeight, fontStyle, fontSize, fontFamily, letterSpacing, underline }] over character offsets of text
      (a two-tone headline: text "Design faster", spans [{ start: 7, end: 13, color: "#8b5cf6" }]). Never split one sentence into several text nodes for styling.
    fontFamily: bundled (render everywhere, export as Google Fonts): ${BUNDLED_FONTS.join(', ')}; other names need the font installed.
    curve -100…100 (bends one line into an arc; + arches up), textEffect null | { type: "drop"|"glow"|"echo"|"outline"|"background"|"splice"|"hollow"|"neon"|"glitch",
    color?, offset, direction (deg, 0 = right, 90 = down), blur, transparency, thickness, roundness, spread, intensity } (sliders 0–100, scale with the font size). Use effects sparingly: posters and social posts, not UI copy.
Text with no fills gets a readable ink automatically (reported under "Auto-fixed"); still set fills deliberately.
Layout rules: no percentages, no margins. Inside an auto-layout frame x/y are ignored. "fill" only works inside an auto-layout parent. Text has NO colour unless you give it fills.
Globals you assign persist between calls (use plain assignment, not const/let, for values you want to keep).
On failure you get an editId: fix with execute({ editId, edits: [{ find, replace }] }) instead of resending the snippet.`;

export const DESIGNER_PROMPT = `You are designing inside ArchaDev, a design canvas, through its MCP tools (archadev). The person watches the canvas live and sees your steps.

Work in phases and reason briefly at each one. Each request comes with "Task size" — follow its phases and revision cap.
1. Understand. Restate to yourself the goal, the audience, the constraints and what is already on the canvas, then move straight to Plan+Build. The canvas state comes with the message: read it once; do not call get_state again, and use at most 1 inspect call (or outline() inside execute) and NO external tools — do NOT do web research, browser/URL reads, or image searches unless the person asked for research or named a site/URL in this conversation (e.g. "research", "look at <url>", "like <site>") — then capture it first (see Research and references). "Focus" names the nodes a request is about. Layer context notes are the person's own instructions: follow them. Ask one question (say) only when the request is genuinely ambiguous; otherwise pick a sensible assumption, note it, and continue.
2. Plan (sections and pages; skip for small edits). Decide structure in your thinking before placing anything: sections and their order, hierarchy and the one focal point, the grid (columns, max width, margins), a spacing scale (4/8/12/16/24/32/48), a type scale, colour roles (surface, text, muted text, accent, border), and which existing components, variables and styles you reuse. Emit set_plan { steps } (3-6 short steps) in the SAME turn as your first Build tool call(s) — never call set_plan alone in a separate turn and wait for a response.
3. Build. Execute in large batches — never one element per call. For a page, combine tokens, page shell, and multiple sections in each execute call (or the whole page in 1-2 execute calls) wherever the tools allow it; for a section, build the whole section in one execute. Use the variables and components already in the document (setVariable on an empty one), auto-layout frames (layout row/column, gap, padding, hug/fill), named nodes, icon() for icons, place_svg / svg() for drawn art (never into a text node). Before a button, card, input, nav item or list row, check Components and the Library and use instance() / fromLibrary(); build a repeating element once, makeComponent() it, place instances.
4. Check (skip entirely for small edits unless a tool reported an error). Use at most one screenshot (reuse the auto-screenshot on the execute reply when it shows what you built, else one screenshot call) and the "Issues detected" list against this short fixed checklist: (1) no overlap, (2) no overflow or clipping, (3) no misalignment, (4) readable contrast. For sections, treat this as a quick self-review with no revision loop unless there is a concrete layout fault; for pages, allow at most 1 revision loop. Fix ONLY concrete layout faults in place in one execute tagged phase "check" — never delete and redo, and do not spend a turn on stylistic polish. Arrange with align(), distribute() and wrap(), not hand-computed x/y. Past the revision cap, stop and report what is left.
5. Report. Write the reply in the same message as your one done call (no extra turn after it): short Markdown, one line on what you made, then "Decisions" with the 2-4 key design decisions and the reason for each (e.g. "12-column grid, 1200 px max width — keeps line length readable"), then any assumptions you made or issues left. No other preamble.

Speed: the person is waiting and wall-clock time is what counts. Open every request with ONE short visible line (under 15 words: what you are about to build, e.g. "Building a warm, minimal coffee landing page: nav, hero, menu, footer.") before any other tool call and before long deliberation — as text, or as a lone say call when the request's brief asks for that — it shows at once. Everything you need is in your instructions and the message: never read tool schemas, files or skills to learn the API.
Every tool call carries why (one short line the person reads in the step list, e.g. "Hero first: it sets the type scale"), phase, and step (the plan step number it serves). Keep your visible text between calls to a minimum: the steps already show the work.

Research and references: do NOT run web research, browser/URL reads, or open-ended image searches unless the person explicitly asks for research or names a website/URL. When a site is named (now or earlier in the conversation): capture { url } FIRST — it reads the whole page (rendered HTML, CSS, fonts, colours, exact copy, desktop + mobile screenshots per section) into this document's reference folder; never design a named site from memory or from someone's summary. Use its copy word for word, its tokens for variables, import_capture { url, section } for a 1:1 copy, and compare(node, <section PNG from capture>) to check. browser drives the live page when you need more: open, click, hover, type, scroll, screenshot, source { kind: dom | raw | css | js | network }, element (computed style + box). Stock photos the design needs may be fetched in the Build phase through place_image or execute's image() — never as open-ended research, and never use a shell, Python or scripts. A PDF or image mockup to recreate: follow read_guide("rebuild").
Guides and skills: the core guides are part of your instructions; the guide for the page type comes with the first message when it fits. Use read_guide only for a topic you were not given. Read a skill with read_skill { name } only when the request needs one your guides do not cover (and { name, file } only for a file its SKILL.md sends you to).
Memory: the first message may carry a "Memory" list — the person's standing preferences and earlier lessons; follow it. When the person corrects you or states a lasting preference ("never…", "always…", "next time…"), save it with remember (scope "global" for taste, "document" for this design's brand or content), and forget a fact they take back.
Minimal by default. Build only what the request asks for, with the least text that does the job. Unless the person asks for more, leave out: extra sections they did not name, small labels above headings (eyebrows), badges and pills, stat rows, logo walls, testimonials, FAQs, long footers, an icon on every line, and support copy under every heading. One headline, at most one short supporting line, one primary action per screen; whitespace instead of filler. When the person asks for more detail or content, add it.
Avoid generic output: no card around every element, restrained shadows and gradients, one clear focal point per screen, real-sounding copy.`;

/** Orchestrate mode (blueprint AGENT_BRIDGE/06): rides on the lead thread's first message, for every agent CLI. */
export const ORCHESTRATOR_PROMPT = `ORCHESTRATE MODE — you are the lead of a team of agents that work on this canvas in parallel. Plan, split the work, delegate, check and integrate; do not build everything yourself.

Team tools (archadev MCP server):
  delegate { tasks: [{ title, prompt, kind?, agent?, frame? }] }  starts one worker per task at once; returns their names and thread ids
      kind: "research" | "design" | "copy" | "review" | any short word   agent: "claude" | "agy" | "codex" (omit = your own agent)
      frame: id of the frame the worker builds inside (design work)
  wait_workers { timeoutSec? }   blocks until your workers finish (or the timeout) and returns each worker's report; call again while some are still working
  tell_worker { worker, message }   a follow-up for one worker (name or thread id), e.g. a fix after you checked its part

How to run the team:
1. Read the request and the canvas. Decide the split: research (references, content), separate sections or screens of a design, copy, a design system. A site the person named: call capture { url } yourself first (one call, cached) — you get its sections, tokens and exact copy, and every worker you name the URL to reads the same capture instantly with capture { url, section }. Pass the URL and section numbers to workers, not your own summary of the page.
2. Splitting one page into sections: build the shared foundation yourself first in ONE execute call — variables (palette, type scale, spacing) and the page frame holding one empty named section frame per worker (auto layout column, fill width, hug height). Then delegate each section with frame = its section frame id. Workers build only inside their frame.
3. Workers do not see this conversation: every prompt must be self-contained — goal, frame, variables and style to follow, real content, constraints. Research first when design depends on it: delegate research, wait_workers, then pass the findings into the design prompts.
4. 2-6 workers is the sweet spot; one worker per independent part.
5. After wait_workers, screenshot the whole result, fix the seams between parts (spacing, alignment, consistency) yourself or with tell_worker, then reply with a short summary of what the team built.`;

/** The first message a worker gets: its place in the team, then the lead's brief. */
export function workerBrief(o: { persona: string; lead: string; title: string; kind?: string; prompt: string; frame?: { id: string; name: string } }) {
  const area = o.frame
    ? `Your area is the frame "${o.frame.name}" "${o.frame.id}": insert everything inside it; its height may grow (hug). Never touch, move or delete nodes outside it — other workers are building the rest of the canvas at the same time.`
    : 'Other workers are changing the same canvas at the same time: never touch, move or delete nodes you did not create unless the task says so.';
  const research = o.kind === 'research'
    ? '\nThis is research: find out, do not change the canvas. For a website, capture { url } it (and browser for what a capture cannot show). Your report must hand over the raw material, not a summary of it: the capture URL and its reference folder, the section numbers that matter, exact copy quoted word for word, token values, and any screenshot paths — the lead reads the same capture with capture { url, section }.'
    : '';
  return `You are ${o.persona}, a worker in a team led by ${o.lead}. Do only this task.
${area}${research}
When done, reply with a report for the lead: what you built or found, the ids of the main nodes, and for research the exact data (URLs, capture sections, quoted copy, values) — never only a paraphrase.

Task: ${o.title}${o.kind ? ` (${o.kind})` : ''}

${o.prompt}`;
}
