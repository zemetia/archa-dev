# feature: export

PDF, SVG and PNG export with quality presets.

Flow (see `docs/blueprint/08-flows.md`): `ExportPanel` button -> `useExport.run` -> `api/exportApi` ->
`getPlatform().export.document` -> Rust `export_document` -> `archa-api` -> `archa-export`. Progress arrives as
`export:progress` (`exportApi.onProgress`); the result is shown as a `Toast`.

Public surface: `index.ts`. Talks to the system only through `api/exportApi.ts`. The selected document comes from
the canvas feature's public `useSelectedDocumentId`.
