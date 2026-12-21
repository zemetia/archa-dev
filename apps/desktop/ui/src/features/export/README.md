# feature: export

PDF, SVG and PNG export with quality presets, several jobs at once.

Flow (see `docs/blueprint/08-flows.md`): `ExportPanel` button -> `useExport.run` -> save dialog (`files.saveDialog`) ->
`exportApi.document({ id, format, quality, path, job_id })` -> Rust `export_document` -> `archa-api` -> `archa-export`
writes the file. Progress arrives as `export:progress` events carrying `job_id` (`useExportJobs`); `ExportToasts`
(mounted once in `MainWindow`) shows one bar per job with Cancel (`export.cancel(jobId)`), and the shell raises an OS
notification when a job finishes (only if the window is not focused or it took 10 s or more). Finished and cancelled
toasts disappear after 8 s; failed ones stay. Progress phases are only `load`/`finish` until the real renderers (stage 4).

Public surface: `index.ts` (`ExportPanel`, `ExportToasts`). Talks to the system only through `api/exportApi.ts`. The
selected document comes from the canvas feature's public `useSelectedDocumentId`.
