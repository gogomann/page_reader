use crate::store::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Default, Deserialize, Serialize)]
pub struct Stacks {
    pub undo: Vec<String>,
    pub redo: Vec<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_count: usize,
    pub redo_count: usize,
}
impl Stacks {
    pub fn status(&self) -> Status {
        Status {
            can_undo: !self.undo.is_empty(),
            can_redo: !self.redo.is_empty(),
            undo_count: self.undo.len(),
            redo_count: self.redo.len(),
        }
    }
}
// Derive legacy history lazily. A writer that predates undo_states may have
// appended real edits; append those and invalidate redo without losing history.
pub fn load(db: &Connection, document_id: &str, revision: i64) -> Result<Stacks> {
    let row: Option<(i64, String, String)> = db
        .query_row(
            "SELECT base_revision,undo_stack,redo_stack FROM undo_states WHERE document_id=?1",
            [document_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let (base, mut stacks) = if let Some((base, undo, redo)) = row {
        if base > revision {
            return Err("Rückgängigverlauf passt nicht zur Dokumentrevision".into());
        }
        (
            base,
            Stacks {
                undo: serde_json::from_str(&undo)
                    .map_err(|_| "Rückgängigverlauf konnte nicht gelesen werden")?,
                redo: serde_json::from_str(&redo)
                    .map_err(|_| "Wiederholungsverlauf konnte nicht gelesen werden")?,
            },
        )
    } else {
        (0, Stacks::default())
    };
    if base < revision {
        let mut stmt=db.prepare("SELECT id FROM text_operations WHERE document_id=?1 AND revision>?2 AND revision<=?3 ORDER BY revision").map_err(|e|e.to_string())?;
        let entries = stmt
            .query_map(params![document_id, base, revision], |r| {
                r.get::<_, String>(0)
            })
            .map_err(|e| e.to_string())?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        stacks.undo.extend(entries);
        stacks.redo.clear();
    }
    Ok(stacks)
}
pub fn persist(db: &Connection, document_id: &str, revision: i64, stacks: &Stacks) -> Result<()> {
    let undo = serde_json::to_string(&stacks.undo).map_err(|e| e.to_string())?;
    let redo = serde_json::to_string(&stacks.redo).map_err(|e| e.to_string())?;
    db.execute("INSERT INTO undo_states(document_id,base_revision,undo_stack,redo_stack) VALUES(?1,?2,?3,?4) ON CONFLICT(document_id) DO UPDATE SET base_revision=excluded.base_revision,undo_stack=excluded.undo_stack,redo_stack=excluded.redo_stack",params![document_id,revision,undo,redo]).map_err(|e|e.to_string())?;
    Ok(())
}
pub fn record(
    db: &Connection,
    document_id: &str,
    previous_revision: i64,
    operation_id: String,
) -> Result<()> {
    let mut stacks = load(db, document_id, previous_revision)?;
    stacks.undo.push(operation_id);
    stacks.redo.clear();
    persist(db, document_id, previous_revision + 1, &stacks)
}
