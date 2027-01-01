# Composition, Color & 2.5D Layering

## Aspect-ratio adaptation (`ctx.aspect`)

The studio can switch between `9:16`, `1:1`, `4:5`, `16:9`, and `21:9` without rewriting code. Never hard-code positions assuming `16:9`.

The engine keeps the **horizontal** field of view of 16:9 on every ratio (the vertical FOV widens on tall frames, up to 100°). So content that fits the width in 16:9 fits the width in 9:16 too, and **you do not need to shrink it**. A tall frame just shows extra space above and below.

```js
// Tall frames: the hero looks small at 16:9 size, so make it bigger instead of smaller
heroGroup.scale.setScalar(ctx.aspect < 1 ? 1.9 : 1.2);
```

- For **tall frames (`9:16`, `4:5`)**: scale the hero up (about 1.6–2×) so it fills the frame, and keep **8% safe margins** on all sides (especially top and bottom where social UI overlays appear). Never scale down by `ctx.aspect / (16 / 9)`: that double-compensates and leaves the subject tiny.
- For **wide frames (`16:9`, `21:9`)**: use negative space intentionally; place the hero slightly off-center (rule of thirds) when framing typography or product details.
- For **square (`1:1`)**: center hero type or scale to ~70–80% of frame width.

## Visual craft rules

1. **One hero per shot, at strong scale.** Around **2 units tall** near `[0, 0, 0]`, filling roughly 45–65% of the frame height.
2. **Rule of thirds via subtle offsets.** When pairing a product with space or negative area, nudge the group by `x = ±0.35` or `y = ±0.15` rather than leaving everything dead-center in every shot.
3. **Color budget: at most 2 accent colors.** Use a disciplined dark or light background gradient (`ctx.lib.background`), one primary material tone, and 1–2 accents exposed via `ctx.params`.
4. **High contrast between hero and backdrop.** Dark glass or chrome needs a bright rim light (`intensity` high, warm/cool contrast) and a gradient backdrop that separates the silhouette.
5. **Always light `MeshStandardMaterial` and `MeshPhysicalMaterial`.** Call `ctx.lib.lightRig({ key, fill, rim, intensity })` in `setup(ctx)` — without lights, PBR materials render completely black.
6. **Subtle post-processing.**
   - Bloom: keep `threshold` around `0.72–0.9` and `strength` around `0.2–0.6` so only specular highlights and emissive accents glow (never wash out the frame).
   - DOF: enable `ctx.post.dof.enabled = true` only on shots using `rack-focus` or intentional foreground blur; keep `maxBlur` modest (`0.008–0.015`).
7. **Pacing matches mood.**
   - Luxury / perfume / jewelry: slow easing (`easeInOut`, `cubic`), smooth rotation (`0.2–0.6 rad/s`), soft floating particles.
   - Tech / launch / kinetic type: snappy easing (`expo`, `easeOut`), crisp arrival inside the first `0.6–1.2s`, then a readable hold.

## 2.5D parallax recipe

2.5D turns a flat picture (or set of cut-out pictures) into a living camera move with depth.

### Asset preparation flow

When the person provides a single image for a 2.5D shot:
1. Cut the image into transparent layers using existing image tools (`place_image`, `remove_background`, or the `design-transparent` skill).
2. Save/register each layer in the shot's `assets` array with a `name` and normalized `depth` (`0` = far background, `1` = closest foreground).
3. Reference each layer by `name` in `ctx.lib.layer(name, z, options)`.

### Layer layout (4–6 layers ideal; minimum 3)

| Layer role | `AssetRef.depth` | `ctx.lib.layer` `z` | `scale` tip |
|---|---|---|---|
| Far sky / backdrop | `0.0` | `-4.5` to `-3.5` | `1.35` – `1.5` (prevents edge reveal during drift) |
| Distant horizon / shapes | `0.25` | `-2.5` to `-2.0` | `1.2` – `1.3` |
| Midground environment | `0.5` | `-1.2` to `-0.8` | `1.1` – `1.15` |
| Hero subject | `0.75` | `0.0` | `0.95` – `1.05` |
| Foreground framing / bokeh | `1.0` | `0.8` to `1.4` | `1.05` – `1.15` |

### Camera & polish

- Prefer `slow-drift` or `dolly-in` (or `rack-focus` with DOF enabled) so the parallax feels natural without exposing layer edges.
- Overscan background layers slightly (`scale: 1.2+`) so sideways drift never shows empty bars.
- Add a subtle procedural **vignette** or soft floating dust particles (`ctx.lib.particles`) between midground and foreground to unify lighting across cut-out layers.
