CREATE TABLE documents (
    id             TEXT PRIMARY KEY NOT NULL,
    title          TEXT NOT NULL,
    format_version INTEGER NOT NULL,
    body           TEXT NOT NULL,      -- Document as JSON
    created_at     INTEGER NOT NULL,   -- unix seconds
    updated_at     INTEGER NOT NULL
);

CREATE INDEX documents_updated_at ON documents (updated_at DESC);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);
