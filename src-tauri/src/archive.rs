use crate::store::{Result, Store};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};
const MAX_ENTRY: u64 = 128 * 1024 * 1024;
const MAX_TOTAL: u64 = 512 * 1024 * 1024;
const MAX_FILES: usize = 10000;
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    format: String,
    archive_version: u32,
    project_id: String,
    project_schema: i64,
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub(crate) fn target(path: &Path, extension: &str, root: &Path) -> Result<PathBuf> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(extension))
    {
        return Err(format!(
            "Bitte eine .{extension}-Datei als Exportziel wählen"
        ));
    }
    let parent = fs::canonicalize(path.parent().ok_or("Exportordner fehlt")?).map_err(err)?;
    let target = parent.join(path.file_name().ok_or("Exportdateiname fehlt")?);
    if parent.starts_with(root)
        || parent
            .ancestors()
            .any(|p| p.join("project.sqlite3").is_file())
    {
        return Err("Export bitte außerhalb der internen Projektordner speichern".into());
    }
    if fs::symlink_metadata(&target).is_ok_and(|m| m.file_type().is_symlink() || !m.is_file()) {
        return Err("Exportziel muss eine normale Datei sein".into());
    }
    Ok(target)
}
pub fn text(store: &Store, document_id: &str, revision: i64, path: &Path) -> Result<String> {
    let (text, actual) = store.analysis_input(document_id)?;
    if actual != revision {
        return Err("Text während des Exports geändert; bitte erneut exportieren".into());
    }
    let target = target(path, "txt", &store.root)?;
    let mut file = tempfile::NamedTempFile::new_in(target.parent().unwrap()).map_err(err)?;
    file.write_all(text.as_bytes())
        .and_then(|_| file.as_file().sync_all())
        .map_err(err)?;
    file.persist(&target).map_err(err)?;
    Ok(target.to_string_lossy().into())
}
pub fn project(store: &Store, path: &Path) -> Result<String> {
    let target = target(path, "zip", &store.root)?;
    let snapshot = tempfile::tempdir().map_err(err)?;
    let db_path = snapshot.path().join("project.sqlite3");
    store.snapshot(&db_path)?;
    let db =
        rusqlite::Connection::open_with_flags(&db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(err)?;
    let project_id = db
        .query_row("SELECT id FROM projects", [], |r| r.get(0))
        .map_err(err)?;
    let project_schema = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(err)?;
    let manifest = Manifest {
        format: "audiobook-studio".into(),
        archive_version: 1,
        project_id,
        project_schema,
    };
    let mut paths = vec![("project.sqlite3".to_string(), db_path)];
    let mut stmt = db
        .prepare("SELECT path FROM source_files ORDER BY path")
        .map_err(err)?;
    for source in stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
        let name = source.map_err(err)?;
        if !name.starts_with("sources/") || !allowed(&name, false) {
            return Err("Ungültiger interner Quellpfad".into());
        }
        paths.push((
            name.clone(),
            crate::store::relative_file(&store.root, &name)?,
        ));
    }
    let mut audio = db
        .prepare(
            "SELECT path FROM audio_takes UNION SELECT path FROM audio_originals UNION SELECT path FROM audio_snippets ORDER BY path",
        )
        .map_err(err)?;
    for row in audio
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(err)?
    {
        let name = row.map_err(err)?;
        if !crate::audio::valid_path(&name) {
            return Err("Ungültiger Audiopfad".into());
        }
        paths.push((
            name.clone(),
            crate::store::relative_file(&store.root, &name)?,
        ));
    }
    if paths.len() + 1 > MAX_FILES {
        return Err("Projekt hat zu viele Dateien für diesen Export".into());
    }
    let mut total = 0;
    for (_, path) in &paths {
        let size = fs::metadata(path).map_err(err)?.len();
        total += size;
        if size > MAX_ENTRY || total > MAX_TOTAL {
            return Err(
                "Projekt überschreitet die Exportgrenze (128 MiB je Datei, 512 MiB insgesamt)"
                    .into(),
            );
        }
    }
    let mut output = tempfile::NamedTempFile::new_in(target.parent().unwrap()).map_err(err)?;
    {
        let mut zip = ZipWriter::new(output.as_file_mut());
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o600);
        zip.start_file("manifest.json", options).map_err(err)?;
        zip.write_all(&serde_json::to_vec(&manifest).map_err(err)?)
            .map_err(err)?;
        for (name, path) in paths {
            zip.start_file(name, options).map_err(err)?;
            io::copy(&mut fs::File::open(path).map_err(err)?, &mut zip).map_err(err)?;
        }
        zip.finish().map_err(err)?;
    }
    output.as_file().sync_all().map_err(err)?;
    output.persist(&target).map_err(err)?;
    Ok(target.to_string_lossy().into())
}
fn allowed(name: &str, directory: bool) -> bool {
    if directory {
        return name == "sources/" || name == "audio/";
    }
    if name == "manifest.json" || name == "project.sqlite3" {
        return true;
    }
    if crate::audio::valid_path(name) {
        return true;
    }
    name.strip_prefix("sources/")
        .and_then(|s| {
            s.strip_suffix(".txt")
                .or_else(|| s.strip_suffix(".pdf"))
                .or_else(|| s.strip_suffix(".epub"))
        })
        .is_some_and(|s| s.len() == 36 && uuid::Uuid::parse_str(s).is_ok())
}
pub fn import(path: &Path, parent: &Path) -> Result<Store> {
    if fs::metadata(path).map_err(err)?.len() > MAX_TOTAL {
        return Err("Projektarchiv ist zu groß".into());
    }
    let mut zip = ZipArchive::new(fs::File::open(path).map_err(err)?)
        .map_err(|_| "Keine gültige Projekt-ZIP-Datei")?;
    if zip.len() > MAX_FILES {
        return Err("Projektarchiv enthält zu viele Dateien".into());
    }
    fs::create_dir_all(parent).map_err(err)?;
    let staging = tempfile::Builder::new()
        .prefix(".projekt-import-")
        .tempdir_in(parent)
        .map_err(err)?;
    fs::create_dir(staging.path().join("sources")).map_err(err)?;
    fs::create_dir(staging.path().join("audio")).map_err(err)?;
    let mut names = HashSet::new();
    let mut total = 0u64;
    for index in 0..zip.len() {
        let file = zip.by_index(index).map_err(err)?;
        let name = file.name().map_err(err)?.into_owned();
        let size = file.size();
        let directory = file.is_dir();
        let kind = file.unix_mode().unwrap_or(0) & 0o170000;
        if !allowed(&name, directory)
            || ![0, 0o100000, 0o040000].contains(&kind)
            || !names.insert(name.to_lowercase())
        {
            return Err("Projektarchiv enthält unsichere oder doppelte Dateipfade".into());
        }
        total = total.checked_add(size).ok_or("Projektarchiv ist zu groß")?;
        if size > MAX_ENTRY || total > MAX_TOTAL || (name == "manifest.json" && size > 4096) {
            return Err("Projektarchiv überschreitet die Importgrenzen".into());
        }
        if directory {
            continue;
        }
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(staging.path().join(&name))
            .map_err(err)?;
        let count = io::copy(&mut file.take(MAX_ENTRY + 1), &mut output).map_err(err)?;
        if count != size || count > MAX_ENTRY {
            return Err("Beschädigte oder zu große Archivdatei".into());
        }
        output.sync_all().map_err(err)?;
    }
    let manifest: Manifest = serde_json::from_slice(
        &fs::read(staging.path().join("manifest.json")).map_err(|_| "Projektmanifest fehlt")?,
    )
    .map_err(|_| "Ungültiges Projektmanifest")?;
    if manifest.format != "audiobook-studio"
        || manifest.archive_version != 1
        || !(1..=crate::store::SCHEMA).contains(&manifest.project_schema)
    {
        return Err("Nicht unterstütztes Projektarchiv".into());
    }
    let source_schema: i64 = rusqlite::Connection::open_with_flags(
        staging.path().join("project.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(err)?
    .query_row("PRAGMA user_version", [], |r| r.get(0))
    .map_err(err)?;
    if source_schema != manifest.project_schema {
        return Err("Projektmanifest passt nicht zur Datenbank".into());
    }
    let store = Store::open(staging.path())?;
    store.validate_archive()?;
    if store.project()?.id != manifest.project_id {
        return Err("Projektkennung passt nicht zum Archiv".into());
    }
    drop(store);
    let root = parent.join(uuid::Uuid::new_v4().to_string());
    if fs::symlink_metadata(&root).is_ok() {
        return Err("Importziel existiert bereits".into());
    }
    fs::rename(staging.path(), &root).map_err(err)?;
    match Store::open(&root) {
        Ok(store) => Ok(store),
        Err(e) => {
            let _ = fs::remove_dir_all(root);
            Err(e)
        }
    }
}
pub fn write_audio(store: &Store, path: &Path, bytes: &[u8]) -> Result<String> {
    let target = target(path, "wav", &store.root)?;
    let mut file = tempfile::NamedTempFile::new_in(target.parent().unwrap()).map_err(err)?;
    file.write_all(bytes)
        .and_then(|_| file.as_file().sync_all())
        .map_err(err)?;
    file.persist(&target).map_err(err)?;
    Ok(target.to_string_lossy().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example(root: &Path) -> Store {
        crate::catalog::create_from_text(&root.join("projects"), "Geschichte", "Grüße 👋\r\n")
            .unwrap()
    }
    #[test]
    fn zip_roundtrip_keeps_original_working_text_versions_and_persistent_redo() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = example(dir.path());
        let doc = store.project().unwrap().documents[0].id.clone();
        store.save(&doc, 0, "Grüße 👋\r\nNeu").unwrap();
        store.history_step(&doc, 1, false).unwrap();
        store
            .add_suggestions(
                &doc,
                2,
                &[crate::analysis::Candidate {
                    old_text: "Grüße".into(),
                    proposed_text: "Gruß".into(),
                    rationale: "Test".into(),
                }],
                "Test",
                "local",
            )
            .unwrap();
        store.save_cursor(&doc, 2, 0, 7).unwrap();
        let archive = dir.path().join("Geschichte.zip");
        project(&store, &archive).unwrap();
        let mut imported = import(&archive, &dir.path().join("imports")).unwrap();
        assert_eq!(imported.cursor(&doc).unwrap().unwrap().end_byte, 7);
        assert!(imported.history_status(&doc).unwrap().can_redo);
        assert_eq!(imported.suggestions(&doc).unwrap()[0].status, "pending");
        imported.history_step(&doc, 2, true).unwrap();
        let d = imported.project().unwrap().documents.remove(0);
        assert_eq!(d.original_text, "Grüße 👋\r\n");
        assert_eq!(d.working_text, "Grüße 👋\r\nNeu");
        assert_eq!(d.revision, 3);
        assert_ne!(imported.root, store.root);
        assert_eq!(store.analysis_input(&doc).unwrap().1, 2);
        let mut zip = ZipArchive::new(fs::File::open(archive).unwrap()).unwrap();
        let mut names = vec![];
        for i in 0..zip.len() {
            names.push(zip.by_index(i).unwrap().name().unwrap().into_owned());
        }
        assert!(names.contains(&"project.sqlite3".into()));
        assert!(
            !names
                .iter()
                .any(|n| n.contains("settings") || n.contains("key") || n.contains("-wal"))
        );
    }
    #[test]
    fn txt_exports_current_exact_text_without_changing_original_and_rejects_internal_targets() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = example(dir.path());
        let doc = store.project().unwrap().documents[0].id.clone();
        store.save(&doc, 0, "Neu 👋\r\n\r\n").unwrap();
        let path = dir.path().join("Text.txt");
        text(&store, &doc, 1, &path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "Neu 👋\r\n\r\n");
        assert!(text(&store, &doc, 0, &path).is_err());
        assert!(text(&store, &doc, 1, &store.root.join("sources/x.txt")).is_err());
        assert_eq!(
            store.project().unwrap().documents[0].original_text,
            "Grüße 👋\r\n"
        );
    }
    fn bad_zip(path: &Path, name: &str) {
        let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(b"bad").unwrap();
        zip.finish().unwrap();
    }
    #[test]
    fn unsafe_missing_and_invalid_archives_leave_no_project_or_outside_files() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("imports");
        for (index, name) in [
            "../outside.txt",
            "/outside.txt",
            "sources/../../outside.txt",
            "settings.json",
            "project.sqlite3",
        ]
        .iter()
        .enumerate()
        {
            let path = dir.path().join(format!("bad{index}.zip"));
            bad_zip(&path, name);
            assert!(import(&path, &parent).is_err());
            assert_eq!(fs::read_dir(&parent).unwrap().count(), 0);
        }
        assert!(!dir.path().join("outside.txt").exists());
    }
    #[cfg(unix)]
    #[test]
    fn export_rejects_symlink_target_without_overwriting_its_destination() {
        let dir = tempfile::tempdir().unwrap();
        let store = example(dir.path());
        let doc = store.project().unwrap().documents[0].id.clone();
        let original = dir.path().join("Original.txt");
        fs::write(&original, "Erhalten").unwrap();
        let link = dir.path().join("Link.txt");
        std::os::unix::fs::symlink(&original, &link).unwrap();
        assert!(text(&store, &doc, 0, &link).is_err());
        assert_eq!(fs::read_to_string(original).unwrap(), "Erhalten");
    }
    #[test]
    fn symlink_duplicate_case_paths_and_oversized_manifest_are_rejected_before_activation() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("imports");
        let id = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        for kind in 0..3 {
            let path = dir.path().join(format!("bad-{kind}.zip"));
            let mut zip = ZipWriter::new(fs::File::create(&path).unwrap());
            match kind {
                0 => {
                    zip.add_symlink(
                        format!("sources/{id}.txt"),
                        "../../outside.txt",
                        SimpleFileOptions::default(),
                    )
                    .unwrap();
                }
                1 => {
                    for name in [
                        format!("sources/{id}.txt"),
                        format!("sources/{}.txt", id.to_uppercase()),
                    ] {
                        zip.start_file(name, SimpleFileOptions::default()).unwrap();
                        zip.write_all(b"test").unwrap();
                    }
                }
                _ => {
                    zip.start_file("manifest.json", SimpleFileOptions::default())
                        .unwrap();
                    zip.write_all(&[b' '; 8192]).unwrap();
                }
            }
            zip.finish().unwrap();
            assert!(import(&path, &parent).is_err());
            assert_eq!(fs::read_dir(&parent).unwrap().count(), 0);
        }
    }
    #[test]
    fn damaged_original_in_an_otherwise_valid_archive_is_rejected_and_staging_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let store = example(dir.path());
        let path = dir.path().join("valid.zip");
        project(&store, &path).unwrap();
        let mut input = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
        let damaged = dir.path().join("damaged.zip");
        let mut output = ZipWriter::new(fs::File::create(&damaged).unwrap());
        for i in 0..input.len() {
            let mut file = input.by_index(i).unwrap();
            let name = file.name().unwrap().into_owned();
            output
                .start_file(&name, SimpleFileOptions::default())
                .unwrap();
            if name.starts_with("sources/") {
                output.write_all(b"Beschaedigt").unwrap();
            } else {
                io::copy(&mut file, &mut output).unwrap();
            }
        }
        output.finish().unwrap();
        let parent = dir.path().join("imports");
        assert!(import(&damaged, &parent).is_err());
        assert_eq!(fs::read_dir(parent).unwrap().count(), 0);
    }
}
