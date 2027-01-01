# ADR-0012: Agent timeline tools, audio, and saving video projects (stage C3)

- Status: accepted (beta)
- Date: 2027-01-01
- Deciders: owner (Zemetia)

## Context

C1 made the timeline, C2 added keyframes, effects and transitions (ADR-0010, ADR-0011). C3 lets an agent build and edit the timeline
without the UI, adds sound, and settles how a video project is saved (PR 79 made Ctrl+S write `.archa` documents and left video projects
to this PR, see its ADR-0008, section "Video projects").

## Decisions

1. **One batch tool for the timeline: `video_timeline { id?, ops }`** (plus `video_catalogue`, and `video_get` now returns a `timeline`
   digest). `ops` is a list of steps (`addTrack`, `addClip`, `splitClip`, `trimClip`, `moveClip`, `duplicateClip`, `removeClip`, `setClip`,
   `addKeyframe`/`removeKeyframe`/`moveKeyframe`/`setKeyframeEasing`, `addEffect`/`setEffect`/`removeEffect`, `setTransition`/`removeTransition`,
   `setTrack`/`removeTrack`) applied in order to a copy of the project, validated as a whole and saved once, or not at all. *Why a batch instead
   of twenty tools:* an agent composes a whole video in one call, a failure leaves nothing half done, the studio gets one refresh and one undo step,
   and twenty schemas are not paid for in every chat. Steps may give their own `id` (clip, track) so later steps refer to them. Unknown fields are
   errors (`deny_unknown_fields`), so a typo is named instead of ignored. Every error is a sentence that names the step and says what to change
   (for example the free start after an overlap); agents are never silently clamped (the UI clamps, tools reject).
2. **Logic is `archa_video::edit` (tracks, clips) and `archa_video::animate` (keyframes, effects, transitions).** Pure functions on a `VideoSpec`
   that edit a copy, run `sanitize` and the same validators the store uses (`timeline_issues`), and commit only when valid. `archa-api`
   (`video/timeline_ops.rs`) only parses steps, resolves assets (library lookup, length and sound read with FFmpeg) and calls them.
   The TS edit logic of the studio (`engine/clips`, `engine/animation`) stays the implementation the UI uses. So two implementations exist for
   clip edits and for the easing curves used to re-time keyframes when a clip is split or trimmed; the fixtures of ADR-0011 plus the
   mirrored test cases are what keep them equal. Interpolation for playback and export still exists once (TS).
3. **Agent edits join the undo history.** A project refresh for the open project (`applyExternal`) is pushed as one history step instead of
   starting a new history, so "undo" reverts what the agent did, also when the person has edited before. Undoing writes the older project
   through `video_save`. Another project starts a fresh history. (This replaces the rule in ADR-0010 decision 4.)
4. **Audio.** `Clip.volume` (0 to 2, default 1, not written when 1) and `Clip.muted`; the keyframe property `volume` (audio and video clips);
   `fadeIn`/`fadeOut` apply to audio clips (the same effects, the catalogue lists `audio` among their clip kinds). The studio samples the
   gain curve of every audible clip (`engine/audio`: keyframes x fades, simplified to at most 64 points) and sends it with the export request
   (`ExportRequest.audio`: file, start, duration, trimIn, gain points). Rust (`encode/audio.rs`) turns that into one FFmpeg filter graph:
   `atrim` + `volume` (piecewise linear, as an expression of `t`) + `adelay` per sound, `amix` (no normalisation), a limiter, padded or cut to the exact
   video length, AAC 192 kb/s stereo 48 kHz in the MP4. A video without sound is skipped (the library path is resolved and probed in
   `archa-api`); GIF has no audio. One evaluator for fades and keyframes (TS) is kept; Rust never evaluates keyframes for audio.
   *Preview:* one `<audio>` element per audible clip, started and corrected (more than 0.25 s drift) from the pure plan `planPreviewAudio`; silent
   while paused or scrubbing, volume capped at 100 % (the browser limit), the export is the reference.
5. **Saving a video project.** Projects stay in the store; the studio already writes 400 ms after an edit. C3 adds a visible state
   (`Saved` / `Unsaved changes` / `Saving…` / `Could not save`), a Save button and Ctrl+S in the studio that flush through `video_save` and never call the
   `.archa` `save()` (no "saving to a .archa file is not available yet" toast). A write that is overtaken by a newer edit leaves the project dirty.
6. **`.archavideo` bundle** (portable copy): zip with `manifest.json`, `project.json` (`VideoProject`) and `assets/<library path>` for every file the
   clips and shots use. `video_export_bundle` writes atomically and lists assets missing from the library; `video_import_bundle` treats the file as
   untrusted (safe entry names, size limits, format and version check), gives the project a new id and imports the assets through the library
   (deduplicated by content), rewriting asset paths when the library chose another path.

## Consequences

- An agent can make and revise a video from a prompt with a handful of calls; the studio shows each call at once and undo works.
- Audio quality in the preview is best effort; a long video with many sounds makes a long filter graph (limits: 32 sounds, 64 gain points each).
- Two implementations of clip edits must be kept equal by tests; a third front end must use `archa_video::edit`.
- Not done in C3: audio waveforms in the timeline, per-clip pan, audio-only export, crossfading the sound of video clips with picture transitions, gain above 100 % in the preview.
