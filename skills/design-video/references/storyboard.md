# Storyboarding, Pacing & Pre-Create Checklist

## Shot pacing (beta sweet spot: 6–15 s total)

| Shot type | Recommended duration | Notes |
|---|---|---|
| Logo sting / brand mark | `2.0` s | Fast reveal, clean hold at the end. |
| Hook / opener | `2.0 – 3.0` s | Establish mood and silhouette immediately. |
| Product hero | `3.0 – 5.0` s | Give specular highlights and form time to read. |
| Detail / orbit sweep | `3.0 – 4.5` s | Show cap, label, texture, or secondary feature. |
| Kinetic text phrase | `2.5 – 4.0` s | Arrive in `0.8–1.2s`, hold so the viewer can read it comfortably. |
| Outro / CTA | `2.0 – 3.0` s | Calm exit or steady hero lock-up. |

Keep beta videos tight: **2–4 shots, 6–15 seconds total**. Avoid filler shots.

## Storyboard format (write in chat BEFORE `video_create`)

Present a concise shot list before calling `video_create`:

```text
Storyboard — "Aura No. 7" (9:16, 30 fps, 3D, 8.0s total)
1. Hero Push-In (4.0s) — preset: push-in (cubic) — Glass bottle rises from shadow as bloom highlights sweep across the gold cap.
2. Detail Orbit (4.0s) — preset: orbit 95° (easeInOut) — Slow wrap around the embossed label while sparkle particles drift upward.
```

If the person asked to approve the storyboard first, stop and wait. Otherwise continue straight to `video_create`.

## Revision workflow

When the person asks for changes:
1. Call `video_get { id? }` first so you see the exact current spec, param keys, and code.
2. Call `video_update` with **patch semantics by shot `id`**:
   - Omit `code` when changing only `duration`, `camera`, `params`, `title`, or `description`.
   - Prefer tuning `params` / `camera` / `duration` over rewriting scene code.
   - Use `removeShots: [ids]` only when deleting shots.
3. Read any validation issues returned by the tool and fix them immediately.

## Self-review checklist (before calling `video_create`)

- [ ] Every shot defines `function renderAt(t, ctx)` (and `setup(ctx)` creates objects once).
- [ ] No forbidden tokens (`Date.now`, `new Date`, `performance.now`, `Math.random`, `setTimeout`, `setInterval`, `requestAnimationFrame`, `fetch(`, `import(`, `eval(`, `new Function`, storage/window escapes).
- [ ] Animation is strictly a pure function of `t` (no `+=` accumulation across frames).
- [ ] Deterministic randomness uses `ctx.rand(n)` or `ctx.lib.noise(x, y, z)`.
- [ ] `ctx.camera` is never moved or mutated by scene code.
- [ ] `ctx.params[key]` is read **inside `renderAt`**, never cached in `setup`.
- [ ] Every user-tweakable value (colors, spin speed, glow/bloom intensity, text size) is declared in `params` with valid `min`/`max`/`step` or `#rrggbb` hex.
- [ ] Layout adapts to `ctx.aspect` (horizontal FOV is constant, so scale the hero up on tall frames, never down).
- [ ] Subject is ~2 units tall around `[0, 0, 0]`; camera starts at `[0, 0, 6]`.
- [ ] Lights are added via `ctx.lib.lightRig(...)` so PBR materials are not black.
- [ ] Bloom and DOF are configured only through `ctx.post`.
- [ ] 3D text uses `ctx.lib.text3d`.
- [ ] Safe IDs only (`[A-Za-z0-9_-]{1,64}`), FPS in `24 | 30 | 60`, valid camera presets and easings, `speed`/`distance` in `0.1–3.0`.
- [ ] Consecutive shots vary their camera presets and pacing.
