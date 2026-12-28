use rusqlite::{Connection, OpenFlags, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};
use uuid::Uuid;

const MAX_BYTES: u64 = 20 * 1024 * 1024;
pub const SCHEMA: i64 = 18;
pub type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn id() -> String {
    Uuid::new_v4().to_string()
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub id: String,
    pub title: String,
    pub original_text: String,
    pub working_text: String,
    pub revision: i64,
    pub source_path: String,
    pub source_kind: String,
    pub author: String,
    pub source_citation: String,
    pub publication_year: Option<i64>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub documents: Vec<Document>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub id: String,
    pub document_id: String,
    pub old_text: String,
    pub proposed_text: String,
    pub rationale: String,
    pub status: String,
    pub start_byte: i64,
    pub end_byte: i64,
    pub provider_name: String,
    pub model: String,
}

pub struct Store {
    pub root: PathBuf,
    pub(crate) db: Connection,
}

fn migrate(db: &mut Connection) -> Result<()> {
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(err)?;
    if !(0..=SCHEMA).contains(&version) {
        return Err(format!(
            "Nicht unterstützte Schema-Version {version}; Projekt wurde nicht geändert."
        ));
    }
    if version < SCHEMA {
        let tx = db.transaction().map_err(err)?;
        if version == 0 {
            tx.execute_batch(include_str!("../migrations/001_initial.sql"))
                .map_err(err)?;
        }
        if version < 2 {
            tx.execute_batch(include_str!("../migrations/002_suggestions.sql"))
                .map_err(err)?;
        }
        if version < 3 {
            tx.execute_batch(include_str!("../migrations/003_undo_state.sql"))
                .map_err(err)?;
        }
        if version < 4 {
            tx.execute_batch(include_str!("../migrations/004_editor_positions.sql"))
                .map_err(err)?;
        }
        if version < 5 {
            tx.execute_batch(include_str!("../migrations/005_blocks.sql"))
                .map_err(err)?;
        }
        if version < 6 {
            tx.execute_batch(include_str!("../migrations/006_audio.sql"))
                .map_err(err)?;
        }
        if version < 7 {
            tx.execute_batch(include_str!("../migrations/007_audio_originals.sql"))
                .map_err(err)?;
        }
        if version < 8 {
            tx.execute_batch(include_str!("../migrations/008_block_voice.sql"))
                .map_err(err)?;
        }
        if version < 9 {
            tx.execute_batch(include_str!("../migrations/009_audio_cues.sql"))
                .map_err(err)?;
        }
        if version < 10 {
            let has_direction: bool = tx
                .query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('characters') WHERE name='direction')", [], |row| row.get(0))
                .map_err(err)?;
            if !has_direction {
                tx.execute_batch(
                    "ALTER TABLE characters ADD COLUMN direction TEXT NOT NULL DEFAULT '';",
                )
                .map_err(err)?;
            }
            tx.execute_batch(include_str!("../migrations/010_character_direction.sql"))
                .map_err(err)?;
        }
        if version < 11 {
            let has_preset: bool = tx
                .query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('characters') WHERE name='voice_preset_id')", [], |row| row.get(0))
                .map_err(err)?;
            if !has_preset {
                tx.execute_batch("ALTER TABLE characters ADD COLUMN voice_preset_id TEXT;")
                    .map_err(err)?;
            }
            tx.execute_batch(include_str!("../migrations/011_character_voice_preset.sql"))
                .map_err(err)?;
        }
        if version < 12 {
            tx.execute_batch(include_str!("../migrations/012_timeline.sql"))
                .map_err(err)?;
            let has_audio:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='audio_takes')",[],|r|r.get(0)).map_err(err)?;
            if has_audio {
                tx.execute_batch("INSERT OR IGNORE INTO active_audio(document_id,block_id,take_id) SELECT t.document_id,t.block_id,t.id FROM audio_takes t WHERE t.block_id IS NOT NULL AND COALESCE(json_extract(t.input_json,'$.scope'),'block') != 'selection' AND t.rowid=(SELECT MAX(x.rowid) FROM audio_takes x WHERE x.document_id=t.document_id AND x.block_id=t.block_id AND COALESCE(json_extract(x.input_json,'$.scope'),'block') != 'selection');").map_err(err)?;
            }
        }
        if version < 13 {
            tx.execute_batch(include_str!("../migrations/013_editable_timeline.sql"))
                .map_err(err)?;
        }
        if version < 14 {
            let has_gain: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('timeline_clips') WHERE name='gain_percent')", [], |row| row.get(0)).map_err(err)?;
            if !has_gain {
                tx.execute_batch("ALTER TABLE timeline_clips ADD COLUMN gain_percent INTEGER NOT NULL DEFAULT 100 CHECK(gain_percent BETWEEN 0 AND 100);").map_err(err)?;
            }
            tx.execute_batch(include_str!("../migrations/014_sound_gain.sql"))
                .map_err(err)?;
        }
        if version < 15 {
            tx.execute_batch(include_str!("../migrations/015_editable_original.sql"))
                .map_err(err)?;
        }
        if version < 16 {
            tx.execute_batch(include_str!("../migrations/016_figure_scripts.sql"))
                .map_err(err)?;
        }
        if version < 17 {
            let has_history: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='text_operations')", [], |row| row.get(0)).map_err(err)?;
            if has_history {
                tx.execute_batch("DROP TRIGGER IF EXISTS protect_history_update; DROP TRIGGER IF EXISTS protect_history_delete; ALTER TABLE text_operations RENAME TO text_operations_v16; CREATE TABLE text_operations (id TEXT PRIMARY KEY, document_id TEXT NOT NULL REFERENCES documents(id), actor TEXT NOT NULL CHECK(actor IN ('manual','ai')), kind TEXT NOT NULL CHECK(kind IN ('edit','suggestion_accept','foundation')), old_text TEXT NOT NULL, new_text TEXT NOT NULL, revision INTEGER NOT NULL, timestamp TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, UNIQUE(document_id, revision)); INSERT INTO text_operations SELECT * FROM text_operations_v16; DROP TABLE text_operations_v16; CREATE TRIGGER protect_history_update BEFORE UPDATE ON text_operations BEGIN SELECT RAISE(ABORT, 'History is immutable'); END; CREATE TRIGGER protect_history_delete BEFORE DELETE ON text_operations BEGIN SELECT RAISE(ABORT, 'History is immutable'); END;").map_err(err)?;
            }
            let has_documents: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='documents')", [], |row| row.get(0)).map_err(err)?;
            if has_documents {
                let columns = [
                    ("author", "TEXT NOT NULL DEFAULT ''"),
                    ("source_citation", "TEXT NOT NULL DEFAULT ''"),
                    ("publication_year", "INTEGER"),
                ];
                for (name, definition) in columns {
                    let exists: bool = tx
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('documents') WHERE name=?1)",
                            [name],
                            |row| row.get(0),
                        )
                        .map_err(err)?;
                    if !exists {
                        tx.execute_batch(&format!(
                            "ALTER TABLE documents ADD COLUMN {name} {definition};"
                        ))
                        .map_err(err)?;
                    }
                }
            }
            tx.execute_batch(include_str!("../migrations/017_document_metadata.sql"))
                .map_err(err)?;
        }
        if version < 18 {
            let has_characters: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='characters')", [], |row| row.get(0)).map_err(err)?;
            if has_characters {
                let columns = [
                    (
                        "pace",
                        "REAL NOT NULL DEFAULT 1.0 CHECK(pace BETWEEN 0.5 AND 2.0)",
                    ),
                    (
                        "pause_ms",
                        "INTEGER NOT NULL DEFAULT 0 CHECK(pause_ms BETWEEN 0 AND 10000)",
                    ),
                ];
                for (name, definition) in columns {
                    let exists: bool = tx
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('characters') WHERE name=?1)",
                            [name],
                            |row| row.get(0),
                        )
                        .map_err(err)?;
                    if !exists {
                        tx.execute_batch(&format!(
                            "ALTER TABLE characters ADD COLUMN {name} {definition};"
                        ))
                        .map_err(err)?;
                    }
                }
            }
            tx.execute_batch(include_str!(
                "../migrations/018_character_block_defaults.sql"
            ))
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
    }
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")
        .map_err(err)?;
    Ok(())
}

pub fn relative_file(root: &Path, relative: &str) -> Result<PathBuf> {
    let path = Path::new(relative);
    if relative.is_empty()
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        || relative.contains('\\')
    {
        return Err("Ungültiger interner Projektpfad".into());
    }
    let target = fs::canonicalize(root.join(path)).map_err(err)?;
    if !target.starts_with(fs::canonicalize(root).map_err(err)?) {
        return Err("Projektpfad verlässt das Projekt".into());
    }
    Ok(target)
}

fn extract_pdf(bytes: &[u8]) -> Result<String> {
    if !bytes.starts_with(b"%PDF-") {
        return Err("Keine gültige PDF-Datei".into());
    }
    let text = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(bytes))
        .map_err(|_| "PDF konnte nicht gelesen werden")?
        .map_err(
            |_| "PDF konnte nicht gelesen werden. Beschädigte oder geschützte Datei prüfen.",
        )?;
    if text.trim().is_empty() {
        return Err("PDF enthält keinen lesbaren Text. Für gescannte Seiten ist OCR erforderlich; diese wird noch nicht unterstützt.".into());
    }
    if text.len() as u64 > MAX_BYTES {
        return Err("PDF-Text überschreitet 20 MiB".into());
    }
    Ok(text)
}

impl Store {
    pub fn create(root: &Path, name: &str) -> Result<Self> {
        if name.trim().is_empty() || name.len() > 200 {
            return Err("Projektname muss 1–200 Bytes lang sein".into());
        }
        // Create a new directory only; never reuse or overwrite an existing project.
        fs::create_dir(root).map_err(err)?;
        let result = (|| {
            fs::create_dir(root.join("sources")).map_err(err)?;
            let mut db = Connection::open(root.join("project.sqlite3")).map_err(err)?;
            migrate(&mut db)?;
            db.execute(
                "INSERT INTO projects(id,name,schema_version) VALUES(?1,?2,?3)",
                params![id(), name.trim(), SCHEMA],
            )
            .map_err(err)?;
            Ok(Self {
                root: fs::canonicalize(root).map_err(err)?,
                db,
            })
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(root);
        }
        result
    }
    pub fn open(root: &Path) -> Result<Self> {
        let root = fs::canonicalize(root).map_err(err)?;
        let path = relative_file(&root, "project.sqlite3")?;
        // Validate read-only before touching journal/migrations of a foreign database.
        let check =
            Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
        let version: i64 = check
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(err)?;
        if !(1..=SCHEMA).contains(&version) {
            return Err(format!("Nicht unterstützte Schema-Version {version}"));
        }
        let count: i64 = check
            .query_row(
                "SELECT count(*) FROM projects WHERE schema_version = ?1",
                [version],
                |r| r.get(0),
            )
            .map_err(err)?;
        if count != 1 {
            return Err("Keine gültige Projektdatenbank".into());
        }
        drop(check);
        let mut db =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(err)?;
        if version < SCHEMA {
            let backups = root.join("backups");
            fs::create_dir_all(&backups).map_err(err)?;
            let backups = fs::canonicalize(backups).map_err(err)?;
            if !backups.starts_with(&root) {
                return Err("Backup-Verzeichnis verlässt das Projekt".into());
            }
            db.backup(
                rusqlite::MAIN_DB,
                backups.join(format!("schema-{version}-{}.sqlite3", id())),
                None,
            )
            .map_err(err)?;
        }
        migrate(&mut db)?;
        let store = Self { root, db };
        store.verify_sources()?;
        Ok(store)
    }
    fn verify_sources(&self) -> Result<()> {
        let mut stmt = self
            .db
            .prepare("SELECT path, hash FROM source_files")
            .map_err(err)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(err)?;
        for row in rows {
            let (path, expected) = row.map_err(err)?;
            let bytes = read_limited(&relative_file(&self.root, &path)?)?;
            if hash(&bytes) != expected {
                return Err(format!("Originalquelle beschädigt: {path}"));
            }
        }
        Ok(())
    }
    pub fn snapshot(&self, destination: &Path) -> Result<()> {
        self.verify_sources()?;
        crate::audio::validate(self)?;
        crate::timeline::validate(self)?;
        self.db
            .backup(rusqlite::MAIN_DB, destination, None)
            .map_err(err)
    }
    pub fn validate_archive(&self) -> Result<()> {
        let integrity: String = self
            .db
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(err)?;
        if integrity != "ok" {
            return Err("Projektdatenbank ist beschädigt".into());
        }
        if self
            .db
            .prepare("PRAGMA foreign_key_check")
            .map_err(err)?
            .query([])
            .map_err(err)?
            .next()
            .map_err(err)?
            .is_some()
        {
            return Err("Projektverknüpfungen sind beschädigt".into());
        }
        crate::blocks::validate_archive(&self.db)?;
        crate::audio::validate(self)?;
        crate::timeline::validate(self)?;
        for document in self.project()?.documents {
            let source = read_limited(&relative_file(&self.root, &document.source_path)?)?;
            let original = if document.source_path.ends_with(".epub") {
                crate::epub::extract(&source)?.text
            } else if document.source_path.ends_with(".pdf") {
                extract_pdf(&source)?
            } else {
                String::from_utf8(source).map_err(|_| "Originalquelle ist kein UTF-8")?
            };
            let source_original = original.trim_start_matches('\u{feff}');
            use rusqlite::OptionalExtension;
            let first_saved_original:Option<String>=self.db.query_row("SELECT text FROM original_versions WHERE document_id=?1 ORDER BY rowid LIMIT 1",[&document.id],|r|r.get(0)).optional().map_err(err)?;
            if first_saved_original
                .as_deref()
                .unwrap_or(&document.original_text)
                != source_original
            {
                return Err("Archivierte Originalquelle stimmt nicht mit der ersten Originalfassung überein".into());
            }
            let mut previous = source_original.to_string();
            let mut revision = 0;
            let mut stmt=self.db.prepare("SELECT old_text,new_text,revision FROM text_operations WHERE document_id=?1 ORDER BY revision").map_err(err)?;
            let entries = stmt
                .query_map([&document.id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                })
                .map_err(err)?;
            for entry in entries {
                let (old, new, next) = entry.map_err(err)?;
                if old != previous || next != revision + 1 {
                    return Err("Änderungshistorie ist beschädigt".into());
                }
                previous = new;
                revision = next;
            }
            if previous != document.working_text || revision != document.revision {
                return Err("Arbeitsfassung passt nicht zur Historie".into());
            }
            let stacks = crate::undo::load(&self.db, &document.id, document.revision)?;
            for id in stacks.undo.iter().chain(stacks.redo.iter()) {
                let count: i64 = self
                    .db
                    .query_row(
                        "SELECT count(*) FROM text_operations WHERE document_id=?1 AND id=?2",
                        params![document.id, id],
                        |r| r.get(0),
                    )
                    .map_err(err)?;
                if count != 1 {
                    return Err("Rückgängigverlauf ist beschädigt".into());
                }
            }
        }
        Ok(())
    }
    pub fn rename(&mut self, name: &str) -> Result<()> {
        if name.trim().is_empty() || name.trim().len() > 200 {
            return Err("Projektname muss 1–200 Bytes lang sein".into());
        }
        self.db
            .execute(
                "UPDATE projects SET name=?1,updated_at=CURRENT_TIMESTAMP",
                [name.trim()],
            )
            .map_err(err)?;
        Ok(())
    }
    pub fn project(&self) -> Result<Project> {
        let (id, name) = self
            .db
            .query_row("SELECT id,name FROM projects", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(err)?;
        let mut stmt = self.db.prepare("SELECT d.id,d.title,d.original_text,d.working_text,d.revision,s.path,s.mime,d.author,d.source_citation,d.publication_year FROM documents d JOIN source_files s ON s.id=d.source_file_id ORDER BY d.rowid").map_err(err)?;
        let documents = stmt
            .query_map([], |r| {
                Ok(Document {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    original_text: r.get(2)?,
                    working_text: r.get(3)?,
                    revision: r.get(4)?,
                    source_path: r.get(5)?,
                    source_kind: match r.get::<_, String>(6)?.as_str() {
                        // Pasted text has immutable source bytes too. In the UI it now
                        // follows the same explicit original workflow as TXT imports.
                        "text/plain;source=paste" => "txt",
                        "application/pdf" => "pdf",
                        "application/epub+zip" => "epub",
                        _ => "txt",
                    }
                    .into(),
                    author: r.get(7)?,
                    source_citation: r.get(8)?,
                    publication_year: r.get(9)?,
                })
            })
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?;
        Ok(Project {
            id,
            name,
            path: self.root.to_string_lossy().into_owned(),
            documents,
        })
    }
    pub fn block_structure(&self, id: &str, revision: i64) -> Result<crate::epub::Structure> {
        let original = self
            .project()?
            .documents
            .into_iter()
            .find(|d| d.id == id)
            .ok_or("Dokument fehlt")?
            .original_text;
        let text = crate::blocks::text_at(&self.db, id, revision)?;
        let mut structure = self.source_structure(id)?;
        let anchors: Vec<_> = structure
            .entries
            .iter()
            .flat_map(|s| [s.start_byte, s.end_byte])
            .collect();
        let mapped = if original == text {
            anchors
        } else {
            crate::navigation::map_positions(&original, &text, &anchors)
        };
        for (entry, range) in structure.entries.iter_mut().zip(mapped.chunks_exact(2)) {
            entry.start_byte = range[0];
            entry.end_byte = range[1];
        }
        structure.entries.retain(|s| s.start_byte < s.end_byte);
        // Single-file EPUBs and pasted manuscripts can contain explicit chapter headings.
        let mut offset = 0;
        for line in text.split_inclusive('\n') {
            let label = line.trim();
            let lower = label.to_lowercase();
            if let Some(name) = lower
                .strip_prefix("kapitel")
                .or_else(|| lower.strip_prefix("chapter"))
                .map(str::trim)
                && !name.is_empty()
                && name.chars().count() <= 100
            {
                structure.entries.push(crate::epub::Section {
                    label: label.into(),
                    start_byte: offset + line.find(label).unwrap_or(0),
                    end_byte: text.len(),
                });
            }
            offset += line.len();
        }
        structure.entries.sort_by_key(|s| s.start_byte);
        structure.entries.dedup_by_key(|s| s.start_byte);
        if structure.kind == "paragraphs" && !structure.entries.is_empty() {
            structure.kind = "chapters".into();
        }
        Ok(structure)
    }
    pub fn source_structure(&self, id: &str) -> Result<crate::epub::Structure> {
        let d = self
            .project()?
            .documents
            .into_iter()
            .find(|d| d.id == id)
            .ok_or("Dokument fehlt")?;
        let bytes = read_limited(&relative_file(&self.root, &d.source_path)?)?;
        if d.source_kind == "epub" {
            let book = crate::epub::extract(&bytes)?;
            let mut structure = book.structure;
            if book.text != d.original_text {
                let anchors: Vec<_> = structure
                    .entries
                    .iter()
                    .flat_map(|s| [s.start_byte, s.end_byte])
                    .collect();
                let mapped =
                    crate::navigation::map_positions(&book.text, &d.original_text, &anchors);
                for (entry, range) in structure.entries.iter_mut().zip(mapped.chunks_exact(2)) {
                    entry.start_byte = range[0];
                    entry.end_byte = range[1];
                }
                structure
                    .entries
                    .retain(|entry| entry.start_byte < entry.end_byte);
            }
            return Ok(structure);
        }
        let mut result = crate::epub::Structure {
            kind: "paragraphs".into(),
            entries: vec![],
            warnings: vec![],
        };
        if d.source_kind == "pdf" {
            let source_text = extract_pdf(&bytes)?;
            let pages =
                std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(&bytes))
                    .map_err(|_| "PDF-Seiten konnten nicht gelesen werden")?
                    .map_err(|_| "PDF-Seiten konnten nicht gelesen werden")?;
            let mut cursor = 0;
            for (i, page) in pages.iter().enumerate() {
                let marker = page.trim().chars().take(80).collect::<String>();
                if marker.is_empty() {
                    continue;
                }
                if let Some(offset) = source_text[cursor..].find(&marker) {
                    let start = cursor + offset;
                    result.entries.push(crate::epub::Section {
                        label: format!("Seite {}", i + 1),
                        start_byte: start,
                        end_byte: source_text.len(),
                    });
                    cursor = start + marker.len();
                }
            }
            for i in 1..result.entries.len() {
                let end = result.entries[i].start_byte;
                result.entries[i - 1].end_byte = end;
            }
            if !result.entries.is_empty() {
                result.kind = "pages".into();
            }
            if source_text != d.original_text {
                let anchors: Vec<_> = result
                    .entries
                    .iter()
                    .flat_map(|s| [s.start_byte, s.end_byte])
                    .collect();
                let mapped =
                    crate::navigation::map_positions(&source_text, &d.original_text, &anchors);
                for (entry, range) in result.entries.iter_mut().zip(mapped.chunks_exact(2)) {
                    entry.start_byte = range[0];
                    entry.end_byte = range[1];
                }
                result
                    .entries
                    .retain(|entry| entry.start_byte < entry.end_byte);
            }
            if result.entries.len() != pages.len() {
                result.warnings.push("Nicht alle PDF-Seiten konnten eindeutig verankert werden. Absatznavigation bleibt verfügbar.".into());
            }
        }
        Ok(result)
    }
    pub fn import_file(&mut self, path: &Path) -> Result<String> {
        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if extension != "txt" && extension != "pdf" && extension != "epub" {
            return Err("Bitte eine PDF-, EPUB- oder UTF-8-TXT-Datei auswählen".into());
        }
        let bytes = read_limited(path)?;
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Import");
        if extension == "pdf" {
            let text = extract_pdf(&bytes)?;
            self.import_source(title, &bytes, &text, "pdf", "application/pdf")
        } else if extension == "epub" {
            let book = crate::epub::extract(&bytes)?;
            self.import_source(title, &bytes, &book.text, "epub", "application/epub+zip")
        } else {
            let text = std::str::from_utf8(&bytes)
                .map_err(|_| "TXT muss UTF-8-kodiert sein")?
                .trim_start_matches('\u{feff}');
            self.import_source(title, &bytes, text, "txt", "text/plain")
        }
    }
    pub fn import_bytes(&mut self, title: &str, bytes: &[u8]) -> Result<String> {
        if bytes.len() as u64 > MAX_BYTES {
            return Err("Text überschreitet das Limit von 20 MiB".into());
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| "TXT muss UTF-8-kodiert sein".to_string())?
            .trim_start_matches('\u{feff}');
        if text.trim().is_empty() || text.contains('\0') {
            return Err("Text ist leer oder enthält Nullbytes".into());
        }
        self.import_source(title, bytes, text, "txt", "text/plain;source=paste")
    }
    fn import_source(
        &mut self,
        title: &str,
        bytes: &[u8],
        text: &str,
        extension: &str,
        mime: &str,
    ) -> Result<String> {
        if text.trim().is_empty() || text.contains('\0') || text.len() as u64 > MAX_BYTES {
            return Err("Importierter Text ist leer, ungültig oder größer als 20 MiB".into());
        }
        let title = title.trim();
        if title.is_empty() || title.len() > 200 {
            return Err("Dokumenttitel muss 1–200 Bytes lang sein".into());
        }
        let document_id = id();
        let source_id = id();
        let relative = format!("sources/{source_id}.{extension}");
        let sources = fs::canonicalize(self.root.join("sources")).map_err(err)?;
        if !sources.starts_with(&self.root) {
            return Err("Quellverzeichnis verlässt das Projekt".into());
        }
        let path = sources.join(format!("{source_id}.{extension}"));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(err)?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(err)?;
        let result = (|| {
            let tx = self.db.transaction().map_err(err)?;
            tx.execute(
                "INSERT INTO source_files(id,path,hash,mime) VALUES(?1,?2,?3,?4)",
                params![source_id, relative, hash(bytes), mime],
            )
            .map_err(err)?;
            tx.execute("INSERT INTO documents(id,source_file_id,title,original_text,original_text_hash,working_text) VALUES(?1,?2,?3,?4,?5,?4)",params![document_id,source_id,title,text,hash(text.as_bytes())]).map_err(err)?;
            tx.execute("UPDATE projects SET updated_at=CURRENT_TIMESTAMP", [])
                .map_err(err)?;
            tx.commit().map_err(err)
        })();
        if result.is_err() {
            let _ = fs::remove_file(path);
        }
        result?;
        Ok(document_id)
    }
    pub fn save_metadata(
        &mut self,
        document_id: &str,
        author: &str,
        source_citation: &str,
        publication_year: Option<i64>,
    ) -> Result<()> {
        let author = author.trim();
        let source_citation = source_citation.trim();
        if author.chars().count() > 300
            || source_citation.chars().count() > 2000
            || publication_year.is_some_and(|year| !(0..=9999).contains(&year))
            || author.contains('\0')
            || source_citation.contains('\0')
        {
            return Err("Autor, Quellenangabe oder Jahr ist ungültig".into());
        }
        let changed = self
            .db
            .execute(
                "UPDATE documents SET author=?1,source_citation=?2,publication_year=?3,updated_at=CURRENT_TIMESTAMP WHERE id=?4",
                params![author, source_citation, publication_year, document_id],
            )
            .map_err(err)?;
        if changed != 1 {
            return Err("Dokument nicht gefunden".into());
        }
        self.db
            .execute("UPDATE projects SET updated_at=CURRENT_TIMESTAMP", [])
            .map_err(err)?;
        Ok(())
    }
    pub fn save(&mut self, document_id: &str, expected_revision: i64, text: &str) -> Result<i64> {
        if text.len() as u64 > MAX_BYTES {
            return Err("Text überschreitet das Limit von 20 MiB".into());
        }
        let tx = self.db.transaction().map_err(err)?;
        let (old, revision): (String, i64) = tx
            .query_row(
                "SELECT working_text,revision FROM documents WHERE id=?1",
                [document_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(err)?;
        if revision != expected_revision {
            return Err("Speicherkonflikt: Dokument wurde inzwischen geändert. Lokaler Text bleibt erhalten.".into());
        }
        if old == text {
            return Ok(revision);
        }
        let next = revision + 1;
        let operation_id = id();
        tx.execute("INSERT INTO text_operations(id,document_id,actor,kind,old_text,new_text,revision) VALUES(?1,?2,'manual','edit',?3,?4,?5)", params![operation_id,document_id,old,text,next]).map_err(err)?;
        crate::undo::record(&tx, document_id, revision, operation_id)?;
        tx.execute("UPDATE documents SET working_text=?1,revision=?2,updated_at=CURRENT_TIMESTAMP WHERE id=?3",params![text,next,document_id]).map_err(err)?;
        tx.execute("UPDATE change_suggestions SET status='review_required' WHERE document_id=?1 AND status='pending'", [document_id]).map_err(err)?;
        tx.execute("UPDATE projects SET updated_at=CURRENT_TIMESTAMP", [])
            .map_err(err)?;
        tx.commit().map_err(err)?;
        Ok(next)
    }
    pub fn save_original(
        &mut self,
        document_id: &str,
        expected_revision: i64,
        text: &str,
    ) -> Result<i64> {
        if text.trim().is_empty() || text.contains('\0') || text.len() as u64 > MAX_BYTES {
            return Err("Der neue Originaltext ist leer, ungültig oder größer als 20 MiB".into());
        }
        let tx = self.db.transaction().map_err(err)?;
        let (original, working, revision): (String, String, i64) = tx
            .query_row(
                "SELECT original_text,working_text,revision FROM documents WHERE id=?1",
                [document_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(err)?;
        if revision != expected_revision {
            return Err("Speicherkonflikt: Der Text wurde inzwischen geändert. Der neue Originalentwurf bleibt im Editor erhalten.".into());
        }
        if original == text {
            return Ok(revision);
        }
        let next = revision + 1;
        let operation_id = id();
        tx.execute(
            "INSERT INTO original_versions(id,document_id,text,text_hash) VALUES(?1,?2,?3,?4)",
            params![id(), document_id, original, hash(original.as_bytes())],
        )
        .map_err(err)?;
        tx.execute("INSERT INTO text_operations(id,document_id,actor,kind,old_text,new_text,revision) VALUES(?1,?2,'manual','foundation',?3,?4,?5)", params![operation_id,document_id,working,text,next]).map_err(err)?;
        crate::undo::persist(&tx, document_id, next, &crate::undo::Stacks::default())?;
        tx.execute("UPDATE documents SET original_text=?1,original_text_hash=?2,working_text=?1,revision=?3,updated_at=CURRENT_TIMESTAMP WHERE id=?4",params![text,hash(text.as_bytes()),next,document_id]).map_err(err)?;
        tx.execute(
            "DELETE FROM change_suggestions WHERE document_id=?1",
            [document_id],
        )
        .map_err(err)?;
        tx.execute(
            "DELETE FROM editor_positions WHERE document_id=?1",
            [document_id],
        )
        .map_err(err)?;
        tx.execute("UPDATE projects SET updated_at=CURRENT_TIMESTAMP", [])
            .map_err(err)?;
        tx.commit().map_err(err)?;
        Ok(next)
    }
    pub fn history_status(&self, document_id: &str) -> Result<crate::undo::Status> {
        let revision = self
            .db
            .query_row(
                "SELECT revision FROM documents WHERE id=?1",
                [document_id],
                |r| r.get::<_, i64>(0),
            )
            .map_err(err)?;
        Ok(crate::undo::load(&self.db, document_id, revision)?.status())
    }
    pub fn history_step(
        &mut self,
        document_id: &str,
        expected_revision: i64,
        redo: bool,
    ) -> Result<()> {
        let tx = self.db.transaction().map_err(err)?;
        let (text, revision): (String, i64) = tx
            .query_row(
                "SELECT working_text,revision FROM documents WHERE id=?1",
                [document_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(err)?;
        if revision != expected_revision {
            return Err("Dokument wurde inzwischen geändert. Entwurf bleibt erhalten; Verlauf bitte erneut laden.".into());
        }
        let mut stacks = crate::undo::load(&tx, document_id, revision)?;
        let operation_id = if redo {
            stacks.redo.pop()
        } else {
            stacks.undo.pop()
        }
        .ok_or(if redo {
            "Nichts zum Wiederholen vorhanden"
        } else {
            "Nichts zum Rückgängigmachen vorhanden"
        })?;
        let (old, new): (String, String) = tx
            .query_row(
                "SELECT old_text,new_text FROM text_operations WHERE document_id=?1 AND id=?2",
                params![document_id, operation_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(err)?;
        let (expected, updated) = if redo { (&old, &new) } else { (&new, &old) };
        if &text != expected {
            return Err("Verlauf stimmt nicht mehr mit der Arbeitsfassung überein; Text wurde nicht verändert.".into());
        }
        let next = revision + 1;
        tx.execute("INSERT INTO text_operations(id,document_id,actor,kind,old_text,new_text,revision) VALUES(?1,?2,'manual','edit',?3,?4,?5)",params![id(),document_id,text,updated,next]).map_err(err)?;
        tx.execute("UPDATE documents SET working_text=?1,revision=?2,updated_at=CURRENT_TIMESTAMP WHERE id=?3",params![updated,next,document_id]).map_err(err)?;
        tx.execute("UPDATE change_suggestions SET status='review_required' WHERE document_id=?1 AND status='pending'",[document_id]).map_err(err)?;
        if redo {
            stacks.undo.push(operation_id);
        } else {
            stacks.redo.push(operation_id);
        }
        crate::undo::persist(&tx, document_id, next, &stacks)?;
        tx.execute("UPDATE projects SET updated_at=CURRENT_TIMESTAMP", [])
            .map_err(err)?;
        tx.commit().map_err(err)?;
        Ok(())
    }
    pub fn save_cursor(
        &self,
        document_id: &str,
        expected_revision: i64,
        start: usize,
        end: usize,
    ) -> Result<()> {
        let (text, revision) = self.analysis_input(document_id)?;
        if revision != expected_revision {
            return Err("Text geändert; Cursor nicht gespeichert.".into());
        }
        if start > end || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            return Err("Ungültige Cursorposition".into());
        }
        self.db.execute("INSERT INTO editor_positions(document_id,base_revision,start_byte,end_byte) VALUES(?1,?2,?3,?4) ON CONFLICT(document_id) DO UPDATE SET base_revision=excluded.base_revision,start_byte=excluded.start_byte,end_byte=excluded.end_byte",
            params![document_id, revision, start as i64, end as i64]).map_err(err)?;
        Ok(())
    }
    pub fn cursor(&self, document_id: &str) -> Result<Option<crate::navigation::Cursor>> {
        use rusqlite::OptionalExtension;
        let (text, revision) = self.analysis_input(document_id)?;
        let position = self.db.query_row("SELECT base_revision,start_byte,end_byte FROM editor_positions WHERE document_id=?1", [document_id], |r| Ok((r.get::<_,i64>(0)?, r.get::<_,u32>(1)? as usize, r.get::<_,u32>(2)? as usize))).optional().map_err(err)?;
        let Some((base, mut start, mut end)) = position else {
            return Ok(None);
        };
        if base > revision {
            return Err("Cursor stammt aus einer neueren Textrevision".into());
        }
        let mut stmt = self.db.prepare("SELECT old_text,new_text,revision FROM text_operations WHERE document_id=?1 AND revision>?2 ORDER BY revision").map_err(err)?;
        let rows = stmt
            .query_map(params![document_id, base], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(err)?;
        let mut seen = base;
        for row in rows {
            let (old, new, rev) = row.map_err(err)?;
            if rev != seen + 1 || !old.is_char_boundary(start) || !old.is_char_boundary(end) {
                return Err("Cursorverlauf ist nicht eindeutig zuordenbar".into());
            }
            start = crate::navigation::map_position(&old, &new, start);
            end = crate::navigation::map_position(&old, &new, end);
            seen = rev;
        }
        if seen != revision
            || start > end
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
        {
            return Err("Cursorposition ist nicht mehr zuordenbar".into());
        }
        Ok(Some(crate::navigation::Cursor {
            start_byte: start,
            end_byte: end,
        }))
    }
    pub fn analysis_input(&self, document_id: &str) -> Result<(String, i64)> {
        self.db
            .query_row(
                "SELECT working_text,revision FROM documents WHERE id=?1",
                [document_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(err)
    }
    pub fn changes(&self, document_id: &str) -> Result<Vec<crate::history::Change>> {
        let mut stmt = self.db.prepare("SELECT id,old_text,new_text,revision FROM text_operations WHERE document_id=?1 AND revision>COALESCE((SELECT MAX(revision) FROM text_operations WHERE document_id=?1 AND kind='foundation'),-1) AND kind!='foundation' ORDER BY revision").map_err(err)?;
        let ops = stmt
            .query_map([document_id], |r| {
                Ok(crate::history::Operation {
                    id: r.get(0)?,
                    old: r.get(1)?,
                    new: r.get(2)?,
                    revision: r.get(3)?,
                })
            })
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?;
        Ok(crate::history::replay(ops))
    }
    pub fn restore_version(
        &mut self,
        document_id: &str,
        expected_revision: i64,
        change_id: &str,
        version_index: usize,
    ) -> Result<()> {
        let change = self
            .changes(document_id)?
            .into_iter()
            .find(|c| c.id == change_id)
            .ok_or("Textversion nicht mehr aktuell")?;
        let version = change
            .versions
            .get(version_index)
            .ok_or("Version nicht gefunden")?;
        let (mut text, revision) = self.analysis_input(document_id)?;
        if revision != expected_revision
            || text.get(change.start_byte..change.end_byte)
                != change.versions.last().map(|v| v.text.as_str())
        {
            return Err("Textstelle inzwischen geändert; Versionen bitte erneut öffnen".into());
        }
        text.replace_range(change.start_byte..change.end_byte, &version.text);
        self.save(document_id, expected_revision, &text)?;
        Ok(())
    }
    pub fn suggestions(&self, document_id: &str) -> Result<Vec<Suggestion>> {
        let mut stmt=self.db.prepare("SELECT id,document_id,old_text,proposed_text,rationale,status,start_byte,end_byte,provider_name,model FROM change_suggestions WHERE document_id=?1 ORDER BY created_at,rowid").map_err(err)?;
        stmt.query_map([document_id], |r| {
            Ok(Suggestion {
                id: r.get(0)?,
                document_id: r.get(1)?,
                old_text: r.get(2)?,
                proposed_text: r.get(3)?,
                rationale: r.get(4)?,
                status: r.get(5)?,
                start_byte: r.get(6)?,
                end_byte: r.get(7)?,
                provider_name: r.get(8)?,
                model: r.get(9)?,
            })
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)
    }
    #[cfg(test)]
    pub fn add_suggestions(
        &mut self,
        document_id: &str,
        expected_revision: i64,
        candidates: &[crate::analysis::Candidate],
        provider: &str,
        model: &str,
    ) -> Result<Vec<Suggestion>> {
        let (text, _) = self.analysis_input(document_id)?;
        self.add_scoped_suggestions(
            document_id,
            expected_revision,
            &[crate::analysis::Batch {
                start: 0,
                end: text.len(),
                candidates: candidates.to_vec(),
            }],
            provider,
            model,
            &crate::analysis::Scope::default(),
        )
    }
    pub fn add_scoped_suggestions(
        &mut self,
        document_id: &str,
        expected_revision: i64,
        batches: &[crate::analysis::Batch],
        provider: &str,
        model: &str,
        scope: &crate::analysis::Scope,
    ) -> Result<Vec<Suggestion>> {
        let tx = self.db.transaction().map_err(err)?;
        let (text, revision): (String, i64) = tx
            .query_row(
                "SELECT working_text,revision FROM documents WHERE id=?1",
                [document_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(err)?;
        if revision != expected_revision {
            return Err("Text wurde während der Prüfung geändert. Bitte erneut prüfen.".into());
        }
        // Revalidate at the storage boundary before writing anything.
        let (offset, scoped_text) = scope.text(&text)?;
        let mut previous_end = 0;
        for batch in batches {
            if batch.start != previous_end || batch.end <= batch.start {
                return Err("Ungültige Prüfabschnitte".into());
            }
            let chunk = scoped_text
                .get(batch.start..batch.end)
                .ok_or("Ungültiger Prüfabschnitt")?;
            crate::analysis::parse(
                chunk,
                &serde_json::json!({"suggestions":batch.candidates}).to_string(),
            )?;
            previous_end = batch.end;
        }
        if previous_end != scoped_text.len() {
            return Err("Prüfung hat nicht den gesamten gewählten Text erfasst".into());
        }
        tx.execute("UPDATE change_suggestions SET status='review_required' WHERE document_id=?1 AND status='pending' AND prompt_revision=?2 AND start_byte>=?3 AND end_byte<=?4",params![document_id,scope.prompt_revision(),offset as i64,(offset+scoped_text.len()) as i64]).map_err(err)?;
        for batch in batches {
            for c in &batch.candidates {
                let start = scoped_text[batch.start..batch.end]
                    .find(&c.old_text)
                    .map(|s| s + offset + batch.start)
                    .ok_or("Textstelle nicht gefunden")?;
                tx.execute("INSERT INTO change_suggestions(id,document_id,old_text,proposed_text,rationale,start_byte,end_byte,base_revision,provider_name,model,prompt_revision) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",params![id(),document_id,c.old_text,c.proposed_text,c.rationale,start as i64,(start+c.old_text.len()) as i64,revision,provider,model,scope.prompt_revision()]).map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        self.suggestions(document_id)
    }
    pub fn decide_suggestion(&mut self, suggestion_id: &str, accept: bool) -> Result<String> {
        let tx = self.db.transaction().map_err(err)?;
        let (doc,old,new,start,end,base,status):(String,String,String,i64,i64,i64,String)=tx.query_row("SELECT document_id,old_text,proposed_text,start_byte,end_byte,base_revision,status FROM change_suggestions WHERE id=?1",[suggestion_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).map_err(err)?;
        if !accept {
            if status != "pending" && status != "review_required" {
                return Err("Vorschlag wurde bereits entschieden".into());
            }
            tx.execute(
                "UPDATE change_suggestions SET status='rejected' WHERE id=?1",
                [suggestion_id],
            )
            .map_err(err)?;
        } else {
            if status != "pending" {
                return Err("Dieser Vorschlag ist nicht mehr aktuell. Bitte erneut prüfen.".into());
            }
            let (text, revision): (String, i64) = tx
                .query_row(
                    "SELECT working_text,revision FROM documents WHERE id=?1",
                    [&doc],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(err)?;
            if revision != base
                || start < 0
                || end < start
                || text.get(start as usize..end as usize) != Some(old.as_str())
            {
                return Err("Textanker stimmt nicht mehr. Bitte erneut prüfen.".into());
            }
            let mut updated = text.clone();
            updated.replace_range(start as usize..end as usize, &new);
            if updated.len() as u64 > MAX_BYTES {
                return Err("Ergebnis überschreitet das Textlimit".into());
            }
            let next = revision + 1;
            let operation_id = id();
            tx.execute("INSERT INTO text_operations(id,document_id,actor,kind,old_text,new_text,revision) VALUES(?1,?2,'ai','suggestion_accept',?3,?4,?5)",params![operation_id,doc,text,updated,next]).map_err(err)?;
            crate::undo::record(&tx, &doc, revision, operation_id)?;
            tx.execute("UPDATE documents SET working_text=?1,revision=?2,updated_at=CURRENT_TIMESTAMP WHERE id=?3",params![updated,next,doc]).map_err(err)?;
            tx.execute(
                "UPDATE change_suggestions SET status='accepted' WHERE id=?1",
                [suggestion_id],
            )
            .map_err(err)?;
            tx.execute("UPDATE change_suggestions SET status='review_required' WHERE document_id=?1 AND status='pending' AND start_byte<?2 AND end_byte>?3",params![doc,end,start]).map_err(err)?;
            let delta = new.len() as i64 - old.len() as i64;
            tx.execute("UPDATE change_suggestions SET start_byte=start_byte+?1,end_byte=end_byte+?1 WHERE document_id=?2 AND status='pending' AND start_byte>=?3",params![delta,doc,end]).map_err(err)?;
            tx.execute("UPDATE change_suggestions SET base_revision=?1 WHERE document_id=?2 AND status='pending'",params![next,doc]).map_err(err)?;
            tx.execute("UPDATE projects SET updated_at=CURRENT_TIMESTAMP", [])
                .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        Ok(doc)
    }
}
fn read_limited(path: &Path) -> Result<Vec<u8>> {
    let file = fs::File::open(path).map_err(err)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Datei überschreitet das Limit von 20 MiB".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::create(&dir.path().join("book"), "Test").unwrap();
        (dir, store)
    }
    #[test]
    fn block_section_anchors_follow_the_requested_revision_without_changing_sources() {
        let (dir, mut store) = setup();
        let bytes = crate::epub::fixture("first.xhtml", false);
        let path = dir.path().join("book.epub");
        fs::write(&path, &bytes).unwrap();
        let id = store.import_file(&path).unwrap();
        let original = store.project().unwrap().documents[0].original_text.clone();
        let old = store.block_structure(&id, 0).unwrap();
        let edited = format!("Vorwort 😀\n\n{original}");
        store.save(&id, 0, &edited).unwrap();
        let now = store.block_structure(&id, 1).unwrap();
        assert_eq!(
            now.entries[1].start_byte,
            old.entries[1].start_byte + "Vorwort 😀\n\n".len()
        );
        assert_eq!(
            store.block_structure(&id, 0).unwrap().entries[1].start_byte,
            old.entries[1].start_byte
        );
        assert!(
            now.entries
                .iter()
                .all(|s| edited.is_char_boundary(s.start_byte))
        );
        assert!(store.block_structure(&id, 999).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(
            store.project().unwrap().documents[0].original_text,
            original
        );
        let pasted = store
            .import_bytes(
                "Kapitel",
                "Äpfel\n\nKapitel 1\n\nText\n\nChapter **\n\nEnde".as_bytes(),
            )
            .unwrap();
        let sections = store.block_structure(&pasted, 0).unwrap();
        assert_eq!(sections.entries.len(), 2);
        assert_eq!(sections.entries[0].start_byte, "Äpfel\n\n".len());
        assert_eq!(sections.entries[1].label, "Chapter **");
    }
    #[test]
    fn epub_source_survives_working_edits_restart_and_archive_roundtrip() {
        let (dir, mut store) = setup();
        let bytes = crate::epub::fixture("first.xhtml", false);
        let file = dir.path().join("book.epub");
        fs::write(&file, &bytes).unwrap();
        let id = store.import_file(&file).unwrap();
        let d = store.project().unwrap().documents.remove(0);
        assert_eq!(d.source_kind, "epub");
        assert_eq!(store.source_structure(&id).unwrap().entries.len(), 2);
        store.save(&id, 0, "Bearbeitete Lesefassung").unwrap();
        assert_eq!(fs::read(&file).unwrap(), bytes);
        assert_eq!(fs::read(store.root.join(&d.source_path)).unwrap(), bytes);
        let root = store.root.clone();
        drop(store);
        let mut store = Store::open(&root).unwrap();
        assert_eq!(
            store.project().unwrap().documents[0].original_text,
            d.original_text
        );
        store.history_step(&id, 1, false).unwrap();
        assert_eq!(store.analysis_input(&id).unwrap().0, d.original_text);
        let archive = dir.path().join("book.zip");
        crate::archive::project(&store, &archive).unwrap();
        let imported = crate::archive::import(&archive, &dir.path().join("copies")).unwrap();
        let copy = imported;
        assert_eq!(copy.source_structure(&id).unwrap().entries.len(), 2);
        assert_eq!(
            copy.project().unwrap().documents[0].original_text,
            d.original_text
        );
    }
    #[test]
    fn file_text_and_paste_have_distinct_provenance_and_invalid_epub_is_atomic() {
        let (dir, mut store) = setup();
        let file = dir.path().join("text.txt");
        fs::write(&file, b"Original").unwrap();
        store.import_file(&file).unwrap();
        store.import_bytes("Paste", b"Paste").unwrap();
        let docs = store.project().unwrap().documents;
        assert_eq!(docs[0].source_kind, "txt");
        assert_eq!(docs[1].source_kind, "txt");
        assert_eq!(
            store
                .db
                .query_row(
                    "SELECT mime FROM source_files WHERE path=?1",
                    [&docs[1].source_path],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            "text/plain;source=paste"
        );
        let file = dir.path().join("broken.epub");
        fs::write(&file, b"broken").unwrap();
        assert!(store.import_file(&file).is_err());
        assert_eq!(store.project().unwrap().documents.len(), 2);
        assert_eq!(fs::read_dir(store.root.join("sources")).unwrap().count(), 2);
    }
    #[test]
    fn undo_redo_survive_restart_and_preserve_unicode_original_and_history() {
        let (_dir, mut store) = setup();
        let doc = store
            .import_bytes("Text", "Grüße 👋\r\n".as_bytes())
            .unwrap();
        store.save(&doc, 0, "Grüße 👋\r\nA").unwrap();
        store.save(&doc, 1, "Grüße 👋\r\nAB").unwrap();
        assert_eq!(store.history_status(&doc).unwrap().undo_count, 2);
        store.history_step(&doc, 2, false).unwrap();
        assert_eq!(store.analysis_input(&doc).unwrap().0, "Grüße 👋\r\nA");
        let root = store.root.clone();
        drop(store);
        let mut store = Store::open(&root).unwrap();
        assert!(store.history_status(&doc).unwrap().can_redo);
        store.history_step(&doc, 3, false).unwrap();
        assert_eq!(store.analysis_input(&doc).unwrap().0, "Grüße 👋\r\n");
        assert!(!store.history_status(&doc).unwrap().can_undo);
        store.history_step(&doc, 4, true).unwrap();
        store.history_step(&doc, 5, true).unwrap();
        let d = store.project().unwrap().documents.remove(0);
        assert_eq!(d.working_text, "Grüße 👋\r\nAB");
        assert_eq!(d.original_text, "Grüße 👋\r\n");
        assert_eq!(d.revision, 6);
        assert_eq!(
            store
                .db
                .query_row("SELECT count(*) FROM text_operations", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            6
        );
    }
    #[test]
    fn new_edits_after_undo_clear_redo_and_conflicts_do_not_move_stacks() {
        let (_dir, mut store) = setup();
        let doc = store.import_bytes("Text", b"Original").unwrap();
        store.save(&doc, 0, "A").unwrap();
        store.save(&doc, 1, "B").unwrap();
        assert!(store.history_step(&doc, 1, false).is_err());
        assert_eq!(store.history_status(&doc).unwrap().undo_count, 2);
        store.history_step(&doc, 2, false).unwrap();
        store.save(&doc, 3, "C").unwrap();
        assert!(!store.history_status(&doc).unwrap().can_redo);
        assert!(store.history_step(&doc, 4, true).is_err());
        assert_eq!(store.analysis_input(&doc).unwrap().0, "C");
        store.history_step(&doc, 4, false).unwrap();
        assert_eq!(store.analysis_input(&doc).unwrap().0, "A");
    }
    #[test]
    fn ai_acceptance_and_version_restore_are_undoable_but_rejection_is_not_an_edit() {
        let (_dir, mut store) = setup();
        let doc = store.import_bytes("Text", b"falsch fehla").unwrap();
        let proposals = store
            .add_suggestions(
                &doc,
                0,
                &[candidate("falsch", "richtig"), candidate("fehla", "Fehler")],
                "Test",
                "local",
            )
            .unwrap();
        store.decide_suggestion(&proposals[0].id, true).unwrap();
        assert_eq!(store.history_status(&doc).unwrap().undo_count, 1);
        store.history_step(&doc, 1, false).unwrap();
        assert_eq!(store.analysis_input(&doc).unwrap().0, "falsch fehla");
        assert_eq!(
            store.suggestions(&doc).unwrap()[1].status,
            "review_required"
        );
        store.decide_suggestion(&proposals[1].id, false).unwrap();
        assert_eq!(store.history_status(&doc).unwrap().redo_count, 1);
        store.history_step(&doc, 2, true).unwrap();
        let changes = store.changes(&doc).unwrap();
        store.restore_version(&doc, 3, &changes[0].id, 0).unwrap();
        assert_eq!(store.analysis_input(&doc).unwrap().0, "falsch fehla");
        store.history_step(&doc, 4, false).unwrap();
        assert_eq!(store.analysis_input(&doc).unwrap().0, "richtig fehla");
    }
    #[test]
    fn v2_migration_backs_up_and_bootstraps_legacy_undo_without_altering_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("legacy");
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("sources")).unwrap();
        let db = Connection::open(root.join("project.sqlite3")).unwrap();
        db.execute_batch(include_str!("../migrations/001_initial.sql"))
            .unwrap();
        db.execute_batch(include_str!("../migrations/002_suggestions.sql"))
            .unwrap();
        db.execute(
            "INSERT INTO projects(id,name,schema_version) VALUES('p','Alt',2)",
            [],
        )
        .unwrap();
        let mut legacy = Store {
            root: fs::canonicalize(&root).unwrap(),
            db,
        };
        let doc = legacy.import_bytes("Alt", b"Original").unwrap();
        legacy.db.execute("INSERT INTO text_operations(id,document_id,actor,kind,old_text,new_text,revision) VALUES('edit',?1,'manual','edit','Original','Neu',1)",[&doc]).unwrap();
        legacy
            .db
            .execute(
                "UPDATE documents SET working_text='Neu',revision=1 WHERE id=?1",
                [&doc],
            )
            .unwrap();
        drop(legacy);
        let mut store = Store::open(&root).unwrap();
        assert!(store.history_status(&doc).unwrap().can_undo);
        let backup = fs::read_dir(root.join("backups"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let snapshot = Connection::open(backup).unwrap();
        assert_eq!(
            snapshot
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
        store.history_step(&doc, 1, false).unwrap();
        assert_eq!(store.analysis_input(&doc).unwrap().0, "Original");
        assert_eq!(
            store
                .db
                .query_row(
                    "SELECT new_text FROM text_operations WHERE id='edit'",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
            "Neu"
        );
    }
    #[test]
    fn failing_stack_write_rolls_back_document_and_operation() {
        let (_dir, mut store) = setup();
        let doc = store.import_bytes("Text", b"Original").unwrap();
        store.save(&doc, 0, "A").unwrap();
        store.db.execute_batch("CREATE TRIGGER fail_undo BEFORE UPDATE ON undo_states BEGIN SELECT RAISE(ABORT,'Test rollback'); END;").unwrap();
        assert!(store.history_step(&doc, 1, false).is_err());
        assert_eq!(store.analysis_input(&doc).unwrap(), ("A".into(), 1));
        assert_eq!(store.history_status(&doc).unwrap().undo_count, 1);
        assert_eq!(
            store
                .db
                .query_row("SELECT count(*) FROM text_operations", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
    #[test]
    fn existing_v1_project_migrates_with_backup_and_preserves_history() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("legacy");
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("sources")).unwrap();
        let db = Connection::open(root.join("project.sqlite3")).unwrap();
        db.execute_batch(include_str!("../migrations/001_initial.sql"))
            .unwrap();
        db.execute(
            "INSERT INTO projects(id,name,schema_version) VALUES('p','Alt',1)",
            [],
        )
        .unwrap();
        let mut old = Store {
            root: fs::canonicalize(&root).unwrap(),
            db,
        };
        let doc = old.import_bytes("Alt", b"Original").unwrap();
        // V1 saves did not update a suggestions table.
        old.db.execute("INSERT INTO text_operations(id,document_id,actor,kind,old_text,new_text,revision) VALUES('op',?1,'manual','edit','Original','Bearbeitet',1)",[&doc]).unwrap();
        old.db
            .execute(
                "UPDATE documents SET working_text='Bearbeitet',revision=1 WHERE id=?1",
                [&doc],
            )
            .unwrap();
        drop(old);
        let mut store = Store::open(&root).unwrap();
        let project = store.project().unwrap();
        assert_eq!(project.documents[0].original_text, "Original");
        assert_eq!(project.documents[0].working_text, "Bearbeitet");
        assert_eq!(
            store
                .db
                .query_row("SELECT count(*) FROM text_operations", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        let backup = fs::read_dir(root.join("backups"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let snap = Connection::open(backup).unwrap();
        assert_eq!(
            snap.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(store.save(&doc, 1, "Weiter bearbeitet").unwrap(), 2);
        drop(store);
        Store::open(&root).unwrap();
        assert_eq!(fs::read_dir(root.join("backups")).unwrap().count(), 1);
    }
    fn candidate(old: &str, new: &str) -> crate::analysis::Candidate {
        crate::analysis::Candidate {
            old_text: old.into(),
            proposed_text: new.into(),
            rationale: "Schreibweise".into(),
        }
    }
    #[test]
    fn selected_duplicate_quote_is_anchored_only_in_selection_and_grammar_is_independent() {
        let (_dir, mut store) = setup();
        let text = "Grüße falsch und falsch";
        let doc = store.import_bytes("Text", text.as_bytes()).unwrap();
        let scope = crate::analysis::Scope {
            start: Some("Grüße falsch und ".len()),
            end: Some(text.len()),
            grammar: false,
        };
        let batch = crate::analysis::Batch {
            start: 0,
            end: 6,
            candidates: vec![candidate("falsch", "richtig")],
        };
        let result = store
            .add_scoped_suggestions(&doc, 0, &[batch], "Test", "local", &scope)
            .unwrap();
        let id = result[0].id.clone();
        assert_eq!(result[0].start_byte, "Grüße falsch und ".len() as i64);
        let grammar = crate::analysis::Scope {
            grammar: true,
            ..crate::analysis::Scope::default()
        };
        store
            .add_scoped_suggestions(
                &doc,
                0,
                &[crate::analysis::Batch {
                    start: 0,
                    end: text.len(),
                    candidates: vec![],
                }],
                "Test",
                "local",
                &grammar,
            )
            .unwrap();
        assert_eq!(store.suggestions(&doc).unwrap()[0].status, "pending");
        store.decide_suggestion(&id, true).unwrap();
        assert_eq!(
            store.analysis_input(&doc).unwrap().0,
            "Grüße falsch und richtig"
        );
    }
    #[test]
    fn history_versions_restore_after_restart_without_changing_original_or_overwriting_newer_text()
    {
        let (_dir, mut store) = setup();
        let doc = store
            .import_bytes("Text", "Grüße fehla".as_bytes())
            .unwrap();
        store.save(&doc, 0, "Grüße Fehler").unwrap();
        store.save(&doc, 1, "Grüße Fehlers").unwrap();
        let root = store.root.clone();
        drop(store);
        let mut store = Store::open(&root).unwrap();
        let changes = store.changes(&doc).unwrap();
        assert_eq!(changes[0].versions.len(), 3);
        assert!(store.restore_version(&doc, 1, &changes[0].id, 0).is_err());
        store.restore_version(&doc, 2, &changes[0].id, 0).unwrap();
        let d = store.project().unwrap().documents.remove(0);
        assert_eq!(d.original_text, "Grüße fehla");
        assert_eq!(d.working_text, "Grüße fehla");
        assert_eq!(d.revision, 3);
        assert_eq!(store.changes(&doc).unwrap()[0].versions.len(), 4);
    }
    #[test]
    fn chunk_batches_cover_every_byte_atomically_and_allow_duplicate_words_in_different_chunks() {
        let (_dir, mut store) = setup();
        let doc = store.import_bytes("Text", b"falsch falsch").unwrap();
        let scope = crate::analysis::Scope::default();
        let batches = vec![
            crate::analysis::Batch {
                start: 0,
                end: 7,
                candidates: vec![candidate("falsch", "richtig")],
            },
            crate::analysis::Batch {
                start: 7,
                end: 13,
                candidates: vec![candidate("falsch", "richtig")],
            },
        ];
        assert!(
            store
                .add_scoped_suggestions(&doc, 0, &batches[..1], "Test", "local", &scope)
                .is_err()
        );
        assert!(store.suggestions(&doc).unwrap().is_empty());
        let proposals = store
            .add_scoped_suggestions(&doc, 0, &batches, "Test", "local", &scope)
            .unwrap();
        store.decide_suggestion(&proposals[0].id, true).unwrap();
        store.decide_suggestion(&proposals[1].id, true).unwrap();
        assert_eq!(store.analysis_input(&doc).unwrap().0, "richtig richtig");
    }
    #[test]
    fn ai_proposals_need_acceptance_and_preserve_remaining_unicode_anchors() {
        let (_dir, mut store) = setup();
        let doc = store
            .import_bytes("Text", "Grüße falsch und fehla.".as_bytes())
            .unwrap();
        let suggestions = store
            .add_suggestions(
                &doc,
                0,
                &[
                    candidate("falsch", "richtig geschrieben"),
                    candidate("fehla", "Fehler"),
                ],
                "Test",
                "local",
            )
            .unwrap();
        assert_eq!(
            store.analysis_input(&doc).unwrap().0,
            "Grüße falsch und fehla."
        );
        store.decide_suggestion(&suggestions[0].id, true).unwrap();
        store.decide_suggestion(&suggestions[1].id, true).unwrap();
        let p = store.project().unwrap();
        assert_eq!(
            p.documents[0].working_text,
            "Grüße richtig geschrieben und Fehler."
        );
        assert_eq!(p.documents[0].original_text, "Grüße falsch und fehla.");
        assert_eq!(
            store
                .db
                .query_row(
                    "SELECT count(*) FROM text_operations WHERE actor='ai'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            2
        );
        assert!(store.decide_suggestion(&suggestions[0].id, true).is_err());
    }
    #[test]
    fn manual_edit_invalidates_proposals_and_reject_never_edits_text() {
        let (_dir, mut store) = setup();
        let doc = store.import_bytes("Text", b"falsch").unwrap();
        let s = store
            .add_suggestions(&doc, 0, &[candidate("falsch", "richtig")], "Test", "local")
            .unwrap();
        store.save(&doc, 0, "Neue Stelle falsch").unwrap();
        assert!(store.decide_suggestion(&s[0].id, true).is_err());
        assert_eq!(
            store.suggestions(&doc).unwrap()[0].status,
            "review_required"
        );
        store.decide_suggestion(&s[0].id, false).unwrap();
        assert_eq!(store.analysis_input(&doc).unwrap().0, "Neue Stelle falsch");
        assert!(
            store
                .add_suggestions(&doc, 0, &[candidate("falsch", "richtig")], "Test", "local")
                .is_err()
        );
    }
    #[test]
    fn suggestions_survive_restart_without_changing_working_text() {
        let (_dir, mut store) = setup();
        let doc = store.import_bytes("Text", b"falsch").unwrap();
        store
            .add_suggestions(&doc, 0, &[candidate("falsch", "richtig")], "Test", "local")
            .unwrap();
        let root = store.root.clone();
        drop(store);
        let store = Store::open(&root).unwrap();
        assert_eq!(store.suggestions(&doc).unwrap().len(), 1);
        assert_eq!(store.analysis_input(&doc).unwrap().0, "falsch");
    }
    #[test]
    fn migration_is_repeatable_and_rejects_future_schema() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&mut db).unwrap();
        migrate(&mut db).unwrap();
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            SCHEMA
        );
        db.execute_batch("PRAGMA user_version=99").unwrap();
        assert!(migrate(&mut db).is_err());
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            99
        );
    }
    #[test]
    fn v10_character_migration_preserves_figure_and_adds_voice_preset_link() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE projects(id TEXT PRIMARY KEY,schema_version INTEGER); INSERT INTO projects VALUES('p',10); CREATE TABLE characters(id TEXT PRIMARY KEY,name TEXT,provider TEXT,model TEXT,voice_id TEXT,direction TEXT); INSERT INTO characters VALUES('c','Diana','profile:one','gpt-4o-mini-tts','coral','Leise sprechen'); PRAGMA user_version=10;").unwrap();
        migrate(&mut db).unwrap();
        let row: (String, String, Option<String>, f64, u32) = db
            .query_row(
                "SELECT name,direction,voice_preset_id,pace,pause_ms FROM characters WHERE id='c'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(row, ("Diana".into(), "Leise sprechen".into(), None, 1.0, 0));
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            SCHEMA
        );
    }
    #[test]
    fn restart_retains_text_history_and_exact_source_bytes() {
        let (_dir, mut store) = setup();
        let bytes = b"\xef\xbb\xbfHallo\r\nWelt";
        let doc = store.import_bytes("Kapitel", bytes).unwrap();
        assert_eq!(store.save(&doc, 0, "Neue Fassung").unwrap(), 1);
        assert!(store.save(&doc, 0, "Veraltetes Fenster").is_err());
        let root = store.root.clone();
        drop(store);
        let store = Store::open(&root).unwrap();
        let project = store.project().unwrap();
        let d = &project.documents[0];
        assert_eq!(d.working_text, "Neue Fassung");
        assert_eq!(d.original_text, "Hallo\r\nWelt");
        assert_eq!(d.revision, 1);
        assert_eq!(
            fs::read(relative_file(&root, &d.source_path).unwrap()).unwrap(),
            bytes
        );
        assert_eq!(
            store
                .db
                .query_row("SELECT old_text FROM text_operations", [], |r| r
                    .get::<_, String>(0))
                .unwrap(),
            d.original_text
        );
        assert!(store.db.execute("DELETE FROM source_files", []).is_err());
        assert!(store.db.execute("DELETE FROM text_operations", []).is_err());
    }
    #[test]
    fn invalid_import_and_duplicate_create_do_not_damage_project() {
        let (_dir, mut store) = setup();
        assert!(store.import_bytes("Bad", &[0xff]).is_err());
        assert!(store.import_bytes("Empty", b" ").is_err());
        assert!(Store::create(&store.root, "Overwrite").is_err());
        assert!(store.project().unwrap().documents.is_empty());
        assert_eq!(fs::read_dir(store.root.join("sources")).unwrap().count(), 0);
    }
    #[test]
    fn unchanged_save_does_not_create_history() {
        let (_dir, mut store) = setup();
        let doc = store.import_bytes("Text", b"Original").unwrap();
        assert_eq!(store.save(&doc, 0, "Original").unwrap(), 0);
        assert_eq!(
            store
                .db
                .query_row("SELECT count(*) FROM text_operations", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
    #[test]
    fn document_source_metadata_roundtrips_without_changing_text() {
        let (_dir, mut store) = setup();
        let doc = store.import_bytes("Text", b"Original").unwrap();
        store
            .save_metadata(&doc, "Erika Beispiel", "Beispielausgabe", Some(1925))
            .unwrap();
        let document = &store.project().unwrap().documents[0];
        assert_eq!(document.author, "Erika Beispiel");
        assert_eq!(document.source_citation, "Beispielausgabe");
        assert_eq!(document.publication_year, Some(1925));
        assert_eq!(document.original_text, "Original");
        assert_eq!(document.revision, 0);
    }
    #[test]
    fn new_original_keeps_source_bytes_and_becomes_the_working_foundation() {
        let (_dir, mut store) = setup();
        let doc = store.import_bytes("Text", b"Erstes Original").unwrap();
        assert_eq!(store.save(&doc, 0, "Lesefassung").unwrap(), 1);
        assert_eq!(store.save_original(&doc, 1, "Neues Original").unwrap(), 2);
        let project = store.project().unwrap();
        let current = &project.documents[0];
        assert_eq!(current.original_text, "Neues Original");
        assert_eq!(current.working_text, "Neues Original");
        assert_eq!(current.revision, 2);
        assert!(store.changes(&doc).unwrap().is_empty());
        assert!(!store.history_status(&doc).unwrap().can_undo);
        assert_eq!(
            store.save(&doc, 2, "Neues Original mit Änderung").unwrap(),
            3
        );
        assert!(!store.changes(&doc).unwrap().is_empty());
        assert_eq!(
            fs::read(relative_file(&store.root, &current.source_path).unwrap()).unwrap(),
            b"Erstes Original"
        );
        assert_eq!(
            store
                .db
                .query_row("SELECT text FROM original_versions", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "Erstes Original"
        );
        store.validate_archive().unwrap();
    }
    #[test]
    fn unsafe_paths_and_damaged_sources_are_rejected() {
        let (_dir, mut store) = setup();
        store.import_bytes("Text", b"Original").unwrap();
        assert!(relative_file(&store.root, "../outside").is_err());
        assert!(relative_file(&store.root, "/etc/passwd").is_err());
        assert!(relative_file(&store.root, "sources\\evil").is_err());
        let d = store.project().unwrap().documents.remove(0);
        let root = store.root.clone();
        fs::write(root.join(d.source_path), b"Changed").unwrap();
        drop(store);
        assert!(Store::open(&root).is_err());
    }
    #[test]
    fn txt_import_never_changes_input_file() {
        let (dir, mut store) = setup();
        let file = dir.path().join("source.txt");
        fs::write(&file, "Grüße\n").unwrap();
        store.import_file(&file).unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), "Grüße\n");
    }
}
