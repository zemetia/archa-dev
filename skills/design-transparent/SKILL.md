---
name: design-transparent
description: Get a picture with a transparent background onto the ArchaDev canvas — product cut-outs, characters, mascots, stickers, icon-like illustrations, objects floating over a coloured section. Teaches the greenscreen method — decide whether transparency is needed, pick a key colour that is not in the subject (bright green #00FF00 by default; magenta or blue when the subject is green), prompt the generator for a flat uniform backdrop with no shadows, gradients or spill, then remove it in one step with generate_image / place_image { transparent: true } (or right-click → Remove colour background), fall back to the on-device Remove background model, and check the result on the canvas. Works for generate_image and for Antigravity's own generated files placed with place_image. Use whenever a picture must have no background, "transparent background", "PNG without background", "cut out", "sticker", "hapus background", "latar transparan", "greenscreen", "chroma key".
---

> **Status (ArchaDev v2 / Tauri):** `generate_image` and **Settings → Model APIs** arrive in Stage 6 (AI). Right now you can use `place_image { url, transparent: true, keyColor?, keyTolerance?, keyFeather?, keyDespill? }` and the official `background-remover` plugin.

# Pictures with a transparent background

Image models cannot paint transparency: they paint a background. So you ask for a background that is
easy to remove, then remove it. Decide once, prompt once, key once, look once.

## 1. Do you need it?

Yes: the subject sits **on top of** something (a coloured section, a photo, a gradient, another
layer), several cut-outs share one layout, or it is a sticker / mascot / product cut-out.
No: the picture fills its box (hero, card cover, texture, full-bleed photo) — use `generate_image`
normally (skill `design-images`). A real photo of a real product → `place_image` it and run
**Remove background** (the on-device model), not this method. Vector art → `design-svg` (already transparent).

## 2. Pick the key colour

| Subject | Key colour | Say in the prompt |
|---|---|---|
| Most things (red, blue, brown, grey, skin, wood, metal, white, black) | **Green** | `solid flat #00FF00 chroma-key green background` |
| Green, yellow-green, teal, plants, leaves, anything with green tones or green reflections | **Magenta** | `solid flat #FF00FF magenta background` |
| Pink, red-purple, magenta items (and the subject has no blue) | **Blue** | `solid flat #0000FF blue background` |

Never a colour that appears in the subject, its highlights or its reflections (glass, chrome and
glossy things reflect the backdrop: pick the colour furthest from the object's own). Never white,
black or grey: they are in every subject and cannot be told from it. Not sure → green.

## 3. Prompt for a backdrop that keys cleanly

Use the normal photo-brief order of `design-images` (subject, style, light, composition) and add
this block at the end, word for word:

> on a solid, flat, uniform #00FF00 chroma-key green background, evenly lit, no gradient, no
> vignette, no shadows, no reflections, no floor, no texture on the background, the subject fully
> inside the frame with generous empty margin on every side, crisp clean edges, no green tint or
> green light on the subject

Rules that make or break the key:
- **Flat backdrop, no floor.** A cast shadow or a "table" ruins the cut. Want a shadow? Add one on
  the canvas (drop shadow effect) after keying.
- **Whole subject inside the frame** with margin; a subject touching the edge cannot be keyed
  cleanly there. Square (1:1) or the box's own ratio; leave margin for the crop.
- **Edges**: hair, fur, smoke and glass key badly. Say "crisp sharp edges" and avoid motion blur
  and translucent parts. Soft, wispy subjects → use the model fallback (section 5).
- **Lighting**: soft, even, from the front; harsh rim light on a green backdrop spills green on the
  subject. Say "no green spill" once, as above.
- **No text** in the picture, as usual. Swap the hex and the colour words together for magenta or blue.

## 4. Generate and remove in one step

```
generate_image { prompt: "<brief> … on a solid flat #00FF00 chroma-key green background …",
                 aspectRatio: "1:1", width: 360, parent: "Card", name: "Mug cut-out",
                 transparent: true, keyColor: "green" }
```

`transparent: true` keys the backdrop out right after generation, then places the PNG. Fields:
`keyColor` (`green` | `magenta` | `blue` | `#rrggbb` | `auto`; default `auto` samples the picture's
edge, so it also finds a backdrop the model painted slightly off-colour), `keyTolerance` (1–100,
default 40: raise for an uneven or noisy backdrop, lower if the subject's edge goes missing),
`keyFeather` (0–8 px, default 1: softens and pulls in the fringe), `keyDespill` (default true:
removes the backdrop colour from the subject's edge). The reply says what was keyed and how much.

**Antigravity's own generator** (agy): save the file, then
`place_image { url: "<absolute path>", transparent: true, keyColor: "green", parent?, width?, … }` —
the file is keyed and placed in one call. A file that only sits in agy's folder is not on the canvas.

**Already on the canvas**: right-click the picture → **Remove colour background**, or Design panel →
Image → Remove colour background (it samples the edge). Undo with Ctrl+Z.

## 5. When keying is not enough

You do not have to decide in advance: if the edge is not a flat colour (the model ignored the
backdrop, a photo, a gradient), or the key clears almost nothing or almost everything, the app
**falls back to the on-device Remove background model** (BiRefNet; first use downloads it, the
picture never leaves the computer) and says so in the reply. Use it yourself when the key leaves
a halo or holes: right-click → **Remove background**. One regeneration at most, with a stricter
backdrop sentence; do not loop.

Roughly: hard-edged objects, products, flat illustrations, stickers → key (exact, fast, free).
Hair, fur, glass, smoke, a photo with a busy background → model.

## 6. Check

Look at the screenshot, preferably with the picture over the colour it will really sit on (a dark
section shows a green fringe; a light one shows a dark halo). Look for: a green or magenta rim
(raise `keyDespill`/`keyFeather` by re-running on a regeneration, or use the model), holes inside the
subject where its colour matched the key, clipped edges, leftover backdrop patches in corners
(raise `keyTolerance`). Fix placement with `update()`; do not regenerate for a placement problem.
Then add shadow / glow on the canvas, not in the prompt.

Costs and the no-key case are those of `design-images` (one generation per picture; no key →
placeholder). More prompts: [references/prompts.md](references/prompts.md).
