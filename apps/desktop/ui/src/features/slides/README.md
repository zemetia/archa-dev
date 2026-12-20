# feature: slides

Every top-level frame as a thumbnail at its own ratio. Today: the list of slide names of the document selected in the
canvas feature.

Flow: `useSlides` -> `useSelectedDocumentId` (canvas `index.ts`) -> `slidesApi.load` -> `getPlatform().documents.get` ->
`get_document` -> `archa-api` -> `archa-storage`; reloads on `document:changed`.

Public surface: `index.ts`. Talks to the system only through `api/slidesApi.ts`.
