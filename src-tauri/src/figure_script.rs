use crate::store::Result;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

fn error(value: impl std::fmt::Display) -> String {
    value.to_string()
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScriptBlock {
    pub id: String,
    pub speaker: String,
    pub text: String,
    pub confidence: String,
    /// Begleitsatz im Hörspiel: bleibt sichtbar, wird nicht gesprochen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptState {
    pub source_revision: i64,
    pub current_revision: i64,
    pub stale: bool,
    pub selected_view: String,
    pub blocks: Vec<ScriptBlock>,
}

fn revision(db: &Connection, document_id: &str) -> Result<i64> {
    db.query_row(
        "SELECT revision FROM documents WHERE id=?1",
        [document_id],
        |row| row.get(0),
    )
    .map_err(error)
}

pub fn load(db: &Connection, document_id: &str) -> Result<ScriptState> {
    let current_revision = revision(db, document_id)?;
    let row = db.query_row(
        "SELECT source_revision,blocks_json,selected_view FROM figure_scripts WHERE document_id=?1",
        [document_id],
        |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        },
    );
    match row {
        Ok((source_revision, json, selected_view)) => Ok(ScriptState {
            source_revision,
            current_revision,
            stale: source_revision != current_revision,
            selected_view,
            blocks: serde_json::from_str(&json).map_err(error)?,
        }),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(ScriptState {
            source_revision: current_revision,
            current_revision,
            stale: false,
            selected_view: "text".into(),
            blocks: vec![],
        }),
        Err(value) => Err(error(value)),
    }
}

pub fn save(
    db: &Connection,
    document_id: &str,
    expected_revision: i64,
    blocks: Vec<ScriptBlock>,
) -> Result<ScriptState> {
    if revision(db, document_id)? != expected_revision {
        return Err("Text wurde geändert. Bitte Figuren-Skript bewusst neu erzeugen.".into());
    }
    if blocks.len() > 10000
        || blocks.iter().any(|b| {
            b.id.is_empty()
                || b.id.len() > 200
                || b.speaker.chars().count() > 80
                || b.text.is_empty()
                || !["certain", "suggested", "open"].contains(&b.confidence.as_str())
        })
    {
        return Err("Figuren-Skript enthält ungültige Abschnitte".into());
    }
    let json = serde_json::to_string(&blocks).map_err(error)?;
    db.execute("INSERT INTO figure_scripts(document_id,source_revision,blocks_json,selected_view) VALUES(?1,?2,?3,'script') ON CONFLICT(document_id) DO UPDATE SET source_revision=excluded.source_revision,blocks_json=excluded.blocks_json,selected_view='script',updated_at=CURRENT_TIMESTAMP",params![document_id,expected_revision,json]).map_err(error)?;
    db.execute("UPDATE projects SET updated_at=CURRENT_TIMESTAMP", [])
        .map_err(error)?;
    load(db, document_id)
}

pub fn select_view(db: &Connection, document_id: &str, view: &str) -> Result<ScriptState> {
    if !["text", "script"].contains(&view) {
        return Err("Unbekannte Textprüfungs-Ansicht".into());
    }
    let current = revision(db, document_id)?;
    db.execute("INSERT INTO figure_scripts(document_id,source_revision,blocks_json,selected_view) VALUES(?1,?2,'[]',?3) ON CONFLICT(document_id) DO UPDATE SET selected_view=excluded.selected_view,updated_at=CURRENT_TIMESTAMP",params![document_id,current,view]).map_err(error)?;
    load(db, document_id)
}
