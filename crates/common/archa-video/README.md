# archa-video

Video AI (beta): the AI writes three.js animation code, the person previews it and exports MP4/GIF.

- `spec`: the JSON project spec (aspect, shots, camera, parameters), kept apart from the scene code.
- `aspect`: ratio presets and export dimensions.
- `presets` / `rules`: the camera preset catalogue and the scene code rules, both read from `data/*.json`
  (the UI imports the same files, so they cannot drift).
- `validate`: spec and scene-code validation used by the MCP tools and the store.
- `store`: projects on disk (`videos/<id>/video.json` + `scenes/<shot>.js`); large assets live in the cache dir.
- `timeline` / `timeline_check`: tracks and clips (scene, video, image, text, audio) and their validation (ADR-0009/0010).
- `animation` / `animation_check`: keyframes, clip effects and transitions and their validation (ADR-0011).
- `effects`: catalogue of effects, parameters and transitions read from `data/effects.json`.
- `animate`: pure edit operations for keyframes, effects, transitions and `sanitize` (copy-then-commit).
- `upgrade`: builds the timeline of older files (v1/v2 → v3) and keeps scene clips in step with the shots (idempotent).
- `frames`: FFmpeg stills of a video (export frames, poster, probe of duration and size).
- `encode`: FFmpeg sidecar session that turns pushed frames into MP4 or GIF.

## Depends on

`archa-core` only. **No `tauri` dependency allowed.**
