use crate::store::{Project, Result, Store};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub path: String,
    pub name: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub path: String,
    pub document_count: i64,
    pub created_at: String,
    pub updated_at: String,
    pub voiced_percent: Option<u32>,
    pub available: bool,
}
fn read(data: &Path) -> Result<Vec<Entry>> {
    let path = data.join("projects.json");
    if !path.exists() {
        return Ok(vec![]);
    }
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|_| "Projektliste konnte nicht gelesen werden".into())
}
pub fn display_name(project: &Project) -> String {
    if project.name == "Unbenanntes Projekt" {
        project
            .documents
            .first()
            .map(|d| d.title.clone())
            .unwrap_or_else(|| project.name.clone())
    } else {
        project.name.clone()
    }
}
pub fn remember(data: &Path, project: &Project) -> Result<()> {
    fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let mut entries = read(data)?;
    entries.retain(|e| e.path != project.path);
    entries.push(Entry {
        path: project.path.clone(),
        name: display_name(project),
    });
    write(data, &entries)
}
fn write(data: &Path, entries: &[Entry]) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(data).map_err(|e| e.to_string())?;
    use std::io::Write;
    file.write_all(&serde_json::to_vec(entries).map_err(|e| e.to_string())?)
        .and_then(|_| file.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    file.persist(data.join("projects.json"))
        .map_err(|e| e.to_string())?;
    Ok(())
}
/// Nimmt ein Projekt aus der Liste. Der Ordner wird nach `_old` daneben verschoben.
pub fn discard(data: &Path, path: &str) -> Result<()> {
    let project = list(data)?
        .into_iter()
        .find(|p| p.path == path)
        .ok_or("Projekt ist nicht registriert")?;
    let root = PathBuf::from(&project.path);
    if project.available {
        let parent = root.parent().ok_or("Projektordner ungültig")?;
        let folder = root.file_name().ok_or("Projektordner ungültig")?;
        let old = parent.join("_old");
        fs::create_dir_all(&old).map_err(|e| e.to_string())?;
        let mut target = old.join(folder);
        if target.exists() {
            target = old.join(format!(
                "{}-{}",
                folder.to_string_lossy(),
                uuid::Uuid::new_v4()
            ));
        }
        fs::rename(&root, target).map_err(|e| e.to_string())?;
    }
    let mut entries = read(data)?;
    entries.retain(|e| e.path != path);
    write(data, &entries)
}
fn inspect(path: &Path) -> Result<Summary> {
    let root = fs::canonicalize(path).map_err(|e| e.to_string())?;
    let db_path = crate::store::relative_file(&root, "project.sqlite3")?;
    let db = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if !(1..=crate::store::SCHEMA).contains(&version) {
        return Err("Nicht unterstützte Projektversion".into());
    }
    let (id, name, created_at, updated_at): (String, String, String, String) = db
        .query_row(
            "SELECT id,name,created_at,updated_at FROM projects WHERE schema_version=?1",
            [version],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|e| e.to_string())?;
    let document_count = db
        .query_row("SELECT count(*) FROM documents", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let name = if name == "Unbenanntes Projekt" && document_count > 0 {
        db.query_row(
            "SELECT title FROM documents ORDER BY rowid LIMIT 1",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?
    } else {
        name
    };
    Ok(Summary {
        id,
        name,
        path: root.to_string_lossy().into(),
        document_count,
        created_at,
        updated_at,
        voiced_percent: voiced_percent(&db, version).ok().flatten(),
        available: true,
    })
}
fn voiced_percent(db: &Connection, version: i64) -> Result<Option<u32>> {
    if version < 12 {
        return Ok(None);
    }
    let mut docs = db.prepare("SELECT d.id,d.working_text,d.revision,b.base_revision,b.blocks_json FROM documents d LEFT JOIN block_documents b ON b.document_id=d.id").map_err(|e| e.to_string())?;
    let rows = docs
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut total = 0usize;
    let mut voiced = 0usize;
    for row in rows {
        let (id, text, revision, base, raw) = row.map_err(|e| e.to_string())?;
        total += text.len();
        if let Some(raw) = raw {
            if base != Some(revision) {
                return Ok(None);
            }
            let blocks: Vec<crate::blocks::Block> =
                serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let mut query = db
                .prepare("SELECT block_id FROM active_audio WHERE document_id=?1")
                .map_err(|e| e.to_string())?;
            let active: HashSet<String> = query
                .query_map([id], |r| r.get(0))
                .map_err(|e| e.to_string())?
                .collect::<std::result::Result<_, _>>()
                .map_err(|e| e.to_string())?;
            for block in blocks {
                if !block.excluded
                    && active.contains(&block.id)
                    && block.end_byte <= text.len()
                    && block.start_byte <= block.end_byte
                {
                    voiced += block.end_byte - block.start_byte;
                }
            }
        }
    }
    Ok((total > 0).then(|| ((voiced.min(total) * 100 + total / 2) / total) as u32))
}
pub fn list(data: &Path) -> Result<Vec<Summary>> {
    let entries = read(data)?;
    let mut candidates: BTreeMap<PathBuf, Option<Entry>> = BTreeMap::new();
    for entry in entries {
        candidates.insert(PathBuf::from(&entry.path), Some(entry));
    }
    let mut locations = vec![data.to_path_buf()];
    // Recover the project adopted in the previously opened test build, only in
    // the production app. Isolated test apps never scan the user's projects.
    if data.file_name().is_some_and(|s| s == "de.audiobook.studio")
        && let Some(parent) = data.parent()
    {
        locations.push(parent.join("de.audiobook.studio.verify005"));
    }
    for location in locations {
        if let Ok(bytes) = fs::read(location.join("last-project.json"))
            && let Ok(path) = serde_json::from_slice::<PathBuf>(&bytes)
        {
            candidates.entry(path).or_insert(None);
        }
        if let Ok(children) = fs::read_dir(location.join("projects")) {
            for child in children.flatten() {
                if child.path().join("project.sqlite3").is_file() {
                    candidates.entry(child.path()).or_insert(None);
                }
            }
        }
    }
    let mut summaries: BTreeMap<String, Summary> = BTreeMap::new();
    for (path, entry) in candidates {
        match inspect(&path) {
            Ok(summary) => {
                summaries.insert(summary.path.clone(), summary);
            }
            Err(_) => {
                if let Some(entry) = entry {
                    summaries.insert(
                        entry.path.clone(),
                        Summary {
                            id: String::new(),
                            name: entry.name,
                            path: entry.path,
                            document_count: 0,
                            created_at: String::new(),
                            updated_at: String::new(),
                            voiced_percent: None,
                            available: false,
                        },
                    );
                }
            }
        }
    }
    let mut result: Vec<_> = summaries.into_values().collect();
    result.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.name.cmp(&b.name)));
    Ok(result)
}
pub fn create_from_text(parent: &Path, name: &str, text: &str) -> Result<Store> {
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let root = parent.join(uuid::Uuid::new_v4().to_string());
    let mut store = Store::create(&root, name)?;
    if let Err(e) = store.import_bytes(name, text.as_bytes()) {
        drop(store);
        let _ = fs::remove_dir_all(root);
        return Err(e);
    }
    Ok(store)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn progress_uses_active_block_audio_and_refuses_stale_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = create_from_text(dir.path(), "Buch", "Ein Text").unwrap();
        let doc = store.project().unwrap().documents[0].id.clone();
        assert_eq!(
            voiced_percent(&store.db, crate::store::SCHEMA).unwrap(),
            Some(0)
        );
        let workspace = crate::blocks::workspace(&mut store.db, &doc).unwrap();
        let block = &workspace.blocks[0].block.id;
        store.db.execute("INSERT INTO audio_takes(id,document_id,block_id,input_json,fingerprint,path,hash,duration_ms) VALUES('take',?1,?2,'{}','f','take.wav','h',1000)", rusqlite::params![doc, block]).unwrap();
        store
            .db
            .execute(
                "INSERT INTO active_audio(document_id,block_id,take_id) VALUES(?1,?2,'take')",
                rusqlite::params![doc, block],
            )
            .unwrap();
        assert_eq!(
            voiced_percent(&store.db, crate::store::SCHEMA).unwrap(),
            Some(100)
        );
        store.db.execute("INSERT INTO audio_snippets(id,document_id,block_id,position,label,path,hash,duration_ms) VALUES('sound',?1,?2,'after','Klang','sound.wav','h',500)", rusqlite::params![doc, block]).unwrap();
        let packed = crate::timeline::pack_clips(&mut store, &doc, 1500).unwrap();
        assert_eq!(packed.len(), 2);
        assert_eq!(packed[1].start_ms, packed[0].duration_ms + 1500);
        assert!(crate::timeline::pack_clips(&mut store, &doc, 60_001).is_err());
        store
            .db
            .execute(
                "UPDATE documents SET revision=revision+1 WHERE id=?1",
                [&doc],
            )
            .unwrap();
        assert_eq!(
            voiced_percent(&store.db, crate::store::SCHEMA).unwrap(),
            None
        );
    }
    #[test]
    fn empty_project_and_rename_survive_restart_without_changing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("projects");
        fs::create_dir(&parent).unwrap();
        let root = parent.join("empty");
        let mut store = Store::create(&root, "Neu").unwrap();
        remember(dir.path(), &store.project().unwrap()).unwrap();
        assert_eq!(list(dir.path()).unwrap()[0].document_count, 0);
        assert!(store.rename(" ").is_err());
        store.rename("Mein Buch").unwrap();
        remember(dir.path(), &store.project().unwrap()).unwrap();
        drop(store);
        assert_eq!(list(dir.path()).unwrap()[0].name, "Mein Buch");
        assert!(
            Store::open(&root)
                .unwrap()
                .project()
                .unwrap()
                .documents
                .is_empty()
        );
    }
    #[test]
    fn pdf_original_and_extracted_text_survive_archive_and_invalid_import_is_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(&dir.path().join("book"), "PDF Buch").unwrap();
        let file = dir.path().join("Geschichte.pdf");
        let bytes = include_bytes!("../tests/fixtures/text.pdf");
        fs::write(&file, bytes).unwrap();
        store.import_file(&file).unwrap();
        let project = store.project().unwrap();
        assert!(
            project.documents[0]
                .original_text
                .contains("Meine PDF Geschichte")
        );
        assert_eq!(
            fs::read(store.root.join(&project.documents[0].source_path)).unwrap(),
            bytes
        );
        fs::write(&file, include_bytes!("../tests/fixtures/empty.pdf")).unwrap();
        assert!(store.import_file(&file).unwrap_err().contains("OCR"));
        fs::write(&file, b"%PDF-damaged").unwrap();
        assert!(store.import_file(&file).is_err());
        assert_eq!(store.project().unwrap().documents.len(), 1);
        assert_eq!(fs::read_dir(store.root.join("sources")).unwrap().count(), 1);
        let zip = dir.path().join("book.zip");
        crate::archive::project(&store, &zip).unwrap();
        let restored = crate::archive::import(&zip, &dir.path().join("restored")).unwrap();
        restored.validate_archive().unwrap();
        assert_eq!(
            restored.project().unwrap().documents[0].original_text,
            project.documents[0].original_text
        );
        assert_eq!(
            fs::read(restored.root.join(&project.documents[0].source_path)).unwrap(),
            bytes
        );
    }
    #[test]
    fn text_creates_a_project_and_catalog_survives_restart_and_missing_folders() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let store =
            create_from_text(&data.join("projects"), "Meine Geschichte", "Grüße 👋\r\n").unwrap();
        let project = store.project().unwrap();
        remember(data, &project).unwrap();
        remember(data, &project).unwrap();
        assert_eq!(project.documents[0].original_text, "Grüße 👋\r\n");
        assert_eq!(list(data).unwrap().len(), 1);
        drop(store);
        fs::rename(&project.path, data.join("verschoben")).unwrap();
        let entries = list(data).unwrap();
        assert_eq!(entries.len(), 1);
        assert!(!entries[0].available);
    }
    #[test]
    fn failed_text_import_leaves_no_empty_project() {
        let dir = tempfile::tempdir().unwrap();
        assert!(create_from_text(dir.path(), "Test", " ").is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
    #[test]
    fn lists_existing_projects_and_external_registered_projects_without_migration() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("app");
        fs::create_dir(&data).unwrap();
        let store = create_from_text(&data.join("projects"), "Intern", "Text").unwrap();
        let external = create_from_text(&dir.path().join("external"), "Extern", "Text").unwrap();
        remember(&data, &external.project().unwrap()).unwrap();
        assert_eq!(list(&data).unwrap().len(), 2);
        assert_eq!(store.project().unwrap().documents[0].revision, 0);
    }
    #[test]
    fn production_catalog_recovers_the_previously_adopted_test_project_without_moving_it() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("de.audiobook.studio");
        fs::create_dir(&data).unwrap();
        let legacy = dir.path().join("de.audiobook.studio.verify005");
        let store = create_from_text(
            &legacy.join("projects"),
            "Mein vorhandener Text",
            "Original",
        )
        .unwrap();
        let list = list(&data).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Mein vorhandener Text");
        assert_eq!(list[0].path, store.root.to_string_lossy());
        assert_eq!(store.project().unwrap().documents[0].revision, 0);
    }
}
