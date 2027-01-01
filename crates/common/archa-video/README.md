# archa-video

Video AI (beta): the AI writes three.js animation code, the person previews it and exports MP4/GIF.

- `spec`: the JSON project spec (aspect, shots, camera, parameters), kept apart from the scene code.
- `aspect`: ratio presets and export dimensions.
- `presets` / `rules`: the camera preset catalogue and the scene code rules, both read from `data/*.json`
  (the UI imports the same files, so they cannot drift).
- `validate`: spec and scene-code validation used by the MCP tools and the store.
- `store`: projects on disk (`videos/<id>/video.json` + `scenes/<shot>.js`); large assets live in the cache dir.
- `encode`: FFmpeg sidecar session that turns pushed frames into MP4 or GIF.

## Depends on

`archa-core` only. **No `tauri` dependency allowed.**
