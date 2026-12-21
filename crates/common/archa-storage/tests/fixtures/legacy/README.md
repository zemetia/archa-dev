# Legacy `.archa` Fixtures

Synthetic, anonymized `.archa` test fixtures and their parity-oracle `*.expected.json` outputs, generated with the legacy Electron app's real `encodeArcha` / `decodeArcha` (`packages/formats/src/archa.ts`).

## Fixtures

- `all-nodes.archa` / `all-nodes.expected.json` (format v5): Exercises all 12 node types (`page`, `frame`, `group`, `rect`, `ellipse`, `text`, `polygon`, `path`, `image`, `sticky`, `embed`, `connector`), auto-layout & grid wrapping, fills (solid, linear/radial gradients, tiled `asset:` image paint), strokes, all 4 effects, rich-text spans, neon text effect, curved/list/title-case text, token `bindings`, nested `meta`, `variables` (color, number, string), `comments` (attached + free), visibility/locked/opacity/sizing/absolute flags, and external asset loading via `all-nodes-data/assets/images/hero.png`.
- `deck.archa` / `deck.expected.json` (format v5): Two pages (`Cover`, `Slides`), with three top-level `1920x1080` slide frames on page 2 containing nested frames, text, and rects.
- `legacy-v1.archa` / `legacy-v1.expected.json` (format v1): Manifest `formatVersion: 1` and `document.json` without `variables` or `comments` keys; expected JSON reflects v1 -> v5 migration output from `decodeArcha`.
- `legacy-v4-dataurl.archa` / `legacy-v4-dataurl.expected.json` (format v4): Manifest `formatVersion: 4` with inline `data:image/png;base64,...` URLs on both an `image` node and an `image` paint, with no companion asset folder.
- `minimal-empty.archa` / `minimal-empty.expected.json` (format v5): Empty document with one page and an empty `page` root node.

## Regenerating

From the repository root (with the legacy Electron repository available):

```bash
node scripts/legacy-fixtures/gen.mjs
# or override the legacy repo path:
OLD_REPO=/path/to/archa-dev node scripts/legacy-fixtures/gen.mjs
```

All IDs, timestamps, PNG bytes, and ZIP entry `mtime` values are fixed so regeneration produces byte-identical outputs. All text, brand names, and URLs (`example.com`) are synthetic and anonymized.
