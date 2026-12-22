---
name: design-images
description: Get the right picture onto the ArchaDev canvas — decide between generating an image (generate_image, the image model chosen in Settings → Model APIs, or Antigravity's own generator), placing a real photo or logo (place_image, browser), or using an icon or SVG; write a good image prompt (subject, style, light, composition, palette from the design's tokens, no text in the picture); pick the aspect ratio from the target frame; edit or stay consistent with reference pictures; place the result with fillOf, frames and corner radius; keep cost low (one good generation); and fall back to placeholders when no key is set. Use whenever a design needs a hero picture, illustration, texture, background, product shot, avatar, cover or mood image, or the person says "generate an image", "buat gambar", "AI image", "foto hero".
---

> **Status (ArchaDev v2 / Tauri):** `generate_image` and **Settings → Model APIs** arrive in Stage 6 (AI). Until then, use `place_image` with a local file, `data:` URL, or `http(s)` URL.

# Images for designs

Pictures are the most expensive thing on the canvas: they cost credits (generated) or a search (stock),
and a bad one ruins a good layout. Decide once, brief once, place once.

## 1. Which source? (decide in one glance, no extra reads)

| The design needs | Use | Why |
|---|---|---|
| A real person, place, product, logo, screenshot, press photo | `place_image` / `browser` (real file or URL) | A generated face or brand mark is fake and often wrong |
| UI glyph, nav, feature icon, brand logo | `icon()` / `icon('logos:…')` | Vectors, free, on-brand |
| Custom mark, chart, spot illustration with flat shapes | `place_svg` / `svg()` (skill `design-svg`) | Editable layers, exact palette |
| Mood or hero art, abstract texture, background, illustration style, a product shot that does not exist, an edit of an existing picture | **Generate** | Nothing on the web matches the brief |

Rule of thumb: if you would search for it and a result would do, place the result. If you would have
to say "something like…", generate it. Not sure and no key? Place a placeholder (section 6).

## 2. Two generators, same placement

- **`generate_image`** (ArchaDev; works for every agent): draws with the image model in
  **Settings → Model APIs** and places it for you. One call = picture + layer + screenshot reply.
- **Antigravity's own image generator** (agy only): it saves a file and tells you the path. Use it
  when you are agy and the person has no ArchaDev key, or the picture is a throwaway concept. Then
  put the file on the canvas yourself with `place_image { url: "<absolute path>", fillOf? | parent?, … }`.
  A file that only sits in agy's folder is **not** on the canvas.
- Claude Code, Codex and others: only `generate_image`.
- Prefer `generate_image` when the picture must be tied to the design (aspect from the frame,
  `reference` pictures, a model the person chose); prefer agy's generator when it is already
  there, free for the person, and you will place the file anyway. Never run both for one picture.

Need **no background** (cut-out, sticker, character, product over a coloured section)? Read skill
`design-transparent`: prompt for a flat #00FF00 backdrop and pass `transparent: true`.

## 3. Write the prompt like a photo brief

One paragraph, in English even for an Indonesian design, in this order:

1. **Subject**: the one thing, concrete ("a ceramic pour-over dripper on a walnut counter").
2. **Style/medium**: "editorial photograph, 50mm", "flat vector illustration", "soft 3D render", "grain film".
3. **Light and mood**: "soft window light from the left, long shadows", "overcast, calm".
4. **Composition**: where the subject sits and where the empty space is ("subject on the right third,
   clean empty area on the left for the headline"; "centred, shallow depth of field").
5. **Palette**: name 2–3 colours **from the design's tokens** (read the variables in `get_state`,
   say "warm off-white #f6f1ea, deep green #1f3d36, one terracotta accent"), not a vague "nice colours".
6. **Negatives**: "no text, no letters, no logos, no watermark, no extra fingers". Models draw
   gibberish text; words belong in real text nodes on the canvas. Ask for text in the image only
   when the person wants it, and keep it to 1–3 short words.

Series of pictures (carousel, feature set): repeat the same style, light and palette sentence in every
prompt; or generate the first, then pass it as `reference` to the next. More recipes:
[references/prompts.md](references/prompts.md) (read only when you want examples).

## 4. Aspect ratio = the target box

Supported: `1:1, 2:3, 3:2, 3:4, 4:3, 4:5, 5:4, 9:16, 16:9, 21:9`. Pass `width` and `height` of the
box and `generate_image` picks the nearest ratio itself (or pass `aspectRatio`). Typical: website hero
16:9 or 21:9, card cover 3:2 or 4:3, avatar 1:1, Instagram feed 4:5, story 9:16, slide background 16:9.
If the ratio is off, `fit: 'crop'` (default) trims the edges — keep the subject away from them.

## 5. Place it

```
generate_image { prompt, width: 1440, height: 720, fillOf: "Hero", name: "Hero art" }   // background of a frame
generate_image { prompt, parent: "Card", width: 360, height: 240, cornerRadius: 16 }     // a layer in a card
generate_image { prompt, reference: ["<path or data URL>"], aspectRatio: "1:1" }         // edit / follow a picture
```

- **Photo behind text** → `fillOf: <frame>` plus a scrim gradient above it (`read_guide("effects")`);
  never lay text over a busy picture without one. Keep the picture's calm area where the text goes.
- **Picture inside a layout** → `parent` + `width`/`height` of the slot, `cornerRadius` from the
  design's radius token. Build the frame and its auto layout first, then generate into it.
- **Edit or consistency** → `reference` (up to 4 files or data URLs): "same mug, but in matte black",
  "same character, now waving". Describe what stays and what changes.
- Read the reply: it names the layer and shows a screenshot. Fix a wrong crop with `update()`
  (width/height/fit); don't regenerate for a placement problem.

## 6. Cost and no key

- Every generation costs the person credits. **One considered prompt per picture**, then place it.
  Regenerate only if the picture is wrong for the brief or the person asks, and change the prompt.
  Never generate "options", never loop to polish. Generate after the layout is built, not before.
- Count first: a page needs 1–3 pictures, a carousel one per slide at most. Reuse one hero across sections.
- If `generate_image` fails with `PROVIDER_NOT_CONFIGURED` or `PROVIDER_NO_KEY`, say once, in the
  reply: "No image model is set up. Add a key in Settings → Model APIs." Do not retry. Keep working:
  leave a named placeholder (a rectangle or frame filled with a token colour, named
  "Image: <what it should show>") and a one-line prompt in the layer name or note, so the picture can
  be generated later. `PROVIDER_CREDITS` / `RATE_LIMIT`: stop and tell the person; don't retry in a loop.
- Never describe a placeholder as the finished picture.

## 7. Check

Look at the screenshot: subject readable, nothing clipped, no stray text or watermark in the picture,
colours sit with the palette, text over it passes contrast. Wrong picture → one revised prompt.
