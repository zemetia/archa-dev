# Camera Presets & Easings

The studio drives `ctx.camera` before every `renderAt(t, ctx)` using the shot's `camera` spec. Do not move `ctx.camera` in scene code; choose the right preset and parameters instead.

## Common fields

| Field | Range | Default | Notes |
|---|---|---|---|
| `preset` | one of the 10 IDs below | — | Required |
| `speed` | `0.1` – `3.0` | `1` | Motion speed multiplier |
| `distance` | `0.1` – `3.0` | `1` | Travel amount multiplier |
| `easing` | `linear`, `easeIn`, `easeOut`, `easeInOut`, `cubic`, `expo` | `easeInOut` | Matches `ctx.lib.ease` |
| `extra` | `Record<string, number>` | `{}` | Preset-specific parameters |

## The 10 presets

| Preset id | Label | Description | `extra` defaults | Best for | Good parameter ranges |
|---|---|---|---|---|---|
| `dolly-in` | Dolly in | Straight move toward the subject. | `{}` | Clean product/text reveals, calm intros | `speed: 0.7–1.2`, `distance: 0.6–1.4`, `easeOut` or `easeInOut` |
| `dolly-out` | Dolly out | Straight move away from the subject. | `{}` | Endings, context reveals, widening the scene | `speed: 0.7–1.1`, `distance: 0.7–1.5`, `easeInOut` |
| `orbit` | Orbit | Circle around the subject at constant distance. | `{ "degrees": 90 }` | Hero products, 3D sculptures, detail shots | `degrees: 60–120`, `speed: 0.6–1.2`, `distance: 0.8–1.2`, `easeInOut` or `linear` |
| `crane` | Crane | Vertical move; positive `lift` rises, negative lowers. | `{ "lift": 1 }` | Towering products, architectural reveals, pedestal rises | `lift: -1.5–1.5`, `speed: 0.7–1.1`, `distance: 0.8–1.3`, `easeInOut` |
| `push-in` | Dramatic push-in | Slow start, fast finish toward the subject with a slight FOV squeeze. | `{}` | High-impact reveals, luxury perfume/bottle hero, hook shots | `speed: 0.8–1.3`, `distance: 0.8–1.5`, `cubic` or `expo` |
| `whip-pan` | Whip pan | Fast horizontal pan with motion blur feel. | `{ "degrees": 70 }` | Energetic transitions between shots, beat drops | `degrees: 50–90`, `speed: 1.4–2.5`, `distance: 0.8–1.2`, `expo` |
| `handheld` | Handheld | Subtle deterministic camera shake. | `{ "shake": 0.3 }` | Raw energy, street/sport/creator feel, kinetic scenes | `shake: 0.15–0.6`, `speed: 1.0–1.8`, `distance: 0.7–1.2`, `linear` |
| `slow-drift` | Slow drift | Very slow sideways and forward float. | `{}` | 2.5D parallax stills, atmospheric backgrounds, calm luxury | `speed: 0.4–0.9`, `distance: 0.5–1.1`, `linear` or `easeInOut` |
| `rack-focus` | Rack focus | Focus shifts from a near to a far plane (requires `ctx.post.dof.enabled = true`). | `{ "from": 0.3, "to": 0.8 }` | Foreground-to-subject reveals, cinematic depth | `from: 0.15–0.45`, `to: 0.65–0.9`, `speed: 0.6–1.1`, `easeInOut` |
| `fly-through` | Fly-through | Travel forward along `z` through the scene. | `{ "length": 6 }` | Tunnels, particle fields, layered 2.5D corridors | `length: 4–10`, `speed: 0.8–1.6`, `distance: 0.8–1.3`, `linear` or `easeIn` |

## Choosing easing by mood

- **Luxury / beauty / editorial:** `easeInOut` or `cubic` with `speed: 0.5–0.9`. Smooth acceleration, soft landings.
- **Tech / kinetic / promo:** `expo` or `easeOut` with `speed: 1.1–1.8`. Snappy arrivals, holds long enough to read.
- **Continuous loop / drift:** `linear` for steady parallax or slow constant rotation.
- **Tension / reveal:** `easeIn` or `push-in` with `cubic` so momentum builds into the cut.

## Pairing presets across shots

Avoid putting the same preset on two consecutive shots. Contrast energy and axis:

- **Product ad (2 shots):** `push-in` (hero reveal) → `orbit` (60–120° detail sweep).
- **Editorial story (3 shots):** `slow-drift` (establish) → `dolly-in` (focus) → `dolly-out` (outro).
- **High-energy launch (3 shots):** `whip-pan` (hook) → `handheld` (kinetic feature) → `push-in` (logo sting).
- **Depth showcase (2 shots):** `rack-focus` (foreground reveal) → `fly-through` (space travel).
