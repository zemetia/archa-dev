use archa_core::Id;
use archa_models::{Document, DocumentSource, DocumentSummary};
use rusqlite::OptionalExtension;

use crate::{Result, Storage};

mod clock;
mod migrate_v1;

/// Repository for documents.
pub struct Documents<'a> {
    store: &'a Storage,
}

impl<'a> Documents<'a> {
    pub(crate) fn new(store: &'a Storage) -> Self {
        Self { store }
    }

    /// Inserts or replaces the document (keeps `created_at`).
    pub fn save(&self, doc: &Document) -> Result<()> {
        let body = serde_json::to_string(doc)?;
        let now = clock::now();
        self.store.conn()?.execute(
            "INSERT INTO documents (id, title, format_version, body, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(id) DO UPDATE SET title = ?2, format_version = ?3, body = ?4, updated_at = ?5",
            rusqlite::params![doc.id().as_str(), doc.name(), doc.meta.format_version, body, now],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &Id) -> Result<Option<Document>> {
        let body: Option<String> = self
            .store
            .conn()?
            .query_row(
                "SELECT body FROM documents WHERE id = ?1",
                [id.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        body.map(|b| migrate_v1::parse_document_body(&b))
            .transpose()
    }

    /// Newest first.
    pub fn list(&self) -> Result<Vec<DocumentSummary>> {
        let conn = self.store.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, title, updated_at, body FROM documents ORDER BY updated_at DESC, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, name, modified_at, body) = row?;
            let raw = serde_json::from_str::<serde_json::Value>(&body)?;
            let pages = raw
                .get("pages")
                .and_then(serde_json::Value::as_array)
                .map_or_else(
                    || u32::from(raw.get("frames").is_some()),
                    |p| u32::try_from(p.len()).unwrap_or(u32::MAX),
                );
            out.push(DocumentSummary {
                id: Id::parse(&id)?,
                name,
                source: DocumentSource::Store,
                path: None,
                pages,
                open: false,
                dirty: false,
                modified_at,
            });
        }
        Ok(out)
    }

    /// Returns whether a row was removed.
    pub fn delete(&self, id: &Id) -> Result<bool> {
        let n = self
            .store
            .conn()?
            .execute("DELETE FROM documents WHERE id = ?1", [id.as_str()])?;
        Ok(n > 0)
    }
}
