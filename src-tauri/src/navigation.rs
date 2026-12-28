use crate::store::{Result, Store};
use serde::Serialize;
use similar::{ChangeTag, TextDiff};

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Cursor {
    pub start_byte: usize,
    pub end_byte: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    document_id: String,
    title: String,
    revision: i64,
    start_byte: usize,
    end_byte: usize,
    context: String,
    change_id: Option<String>,
    versions: Vec<crate::history::Version>,
}
#[derive(Serialize)]
pub struct Search {
    hits: Vec<Hit>,
    truncated: bool,
}

// Byte offsets are mapped through the actual edit, never by looking for a repeated word.
pub fn map_position(old: &str, new: &str, position: usize) -> usize {
    map_positions(old, new, &[position])[0]
}
pub fn map_positions(old: &str, new: &str, positions: &[usize]) -> Vec<usize> {
    let (mut before, mut after) = (0, 0);
    let mut spans = Vec::new();
    for change in TextDiff::from_chars(old, new).iter_all_changes() {
        let len = change.value().len();
        match change.tag() {
            ChangeTag::Equal | ChangeTag::Delete => {
                spans.push((
                    before,
                    before + len,
                    after,
                    change.tag() == ChangeTag::Equal,
                ));
                before += len;
                if change.tag() == ChangeTag::Equal {
                    after += len;
                }
            }
            ChangeTag::Insert => after += len,
        }
    }
    positions
        .iter()
        .map(|position| {
            let index = spans.partition_point(|s| s.1 <= *position);
            spans
                .get(index)
                .map_or(after, |s| if s.3 { s.2 + position - s.0 } else { s.2 })
        })
        .collect()
}
fn ranges(text: &str, query: &str, sensitive: bool) -> Vec<(usize, usize)> {
    if sensitive {
        return text
            .match_indices(query)
            .take(201)
            .map(|(s, q)| (s, s + q.len()))
            .collect();
    }
    // Keep only the bounded result list; a per-byte Unicode offset table would
    // consume hundreds of MiB for a large manuscript.
    let folded = text.to_lowercase();
    let needle = query.to_lowercase();
    let mut chars = text.char_indices();
    let mut current = chars.next();
    let mut folded_start = 0;
    let mut found = Vec::new();
    for (start, matched) in folded.match_indices(&needle).take(201) {
        while let Some((_, c)) = current {
            let len: usize = c.to_lowercase().map(char::len_utf8).sum();
            if folded_start + len > start {
                break;
            }
            folded_start += len;
            current = chars.next();
        }
        let Some((original_start, _)) = current else {
            break;
        };
        let end = start + matched.len();
        while let Some((offset, c)) = current {
            let len: usize = c.to_lowercase().map(char::len_utf8).sum();
            if folded_start + len >= end {
                found.push((original_start, offset + c.len_utf8()));
                break;
            }
            folded_start += len;
            current = chars.next();
        }
    }
    found.dedup();
    found
}
fn context(text: &str, start: usize, end: usize) -> String {
    let before: String = text[..start]
        .chars()
        .rev()
        .take(60)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let after: String = text[end..].chars().take(60).collect();
    format!("{}{}{}", before, &text[start..end], after).replace(['\r', '\n'], " ")
}
pub fn search(store: &Store, query: &str, changes_only: bool, sensitive: bool) -> Result<Search> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 200 {
        return Err("Suchbegriff muss 1–200 Zeichen enthalten".into());
    }
    let mut hits = Vec::new();
    for doc in store.project()?.documents {
        if changes_only {
            for change in store.changes(&doc.id)? {
                if change
                    .versions
                    .iter()
                    .any(|v| !ranges(&v.text, query, sensitive).is_empty())
                {
                    hits.push(Hit {
                        document_id: doc.id.clone(),
                        title: doc.title.clone(),
                        revision: doc.revision,
                        start_byte: change.start_byte,
                        end_byte: change.end_byte,
                        context: context(&doc.working_text, change.start_byte, change.end_byte),
                        change_id: Some(change.id),
                        versions: change.versions,
                    });
                }
                if hits.len() > 200 {
                    hits.truncate(200);
                    return Ok(Search {
                        hits,
                        truncated: true,
                    });
                }
            }
        } else {
            for (start, end) in ranges(&doc.working_text, query, sensitive) {
                hits.push(Hit {
                    document_id: doc.id.clone(),
                    title: doc.title.clone(),
                    revision: doc.revision,
                    start_byte: start,
                    end_byte: end,
                    context: context(&doc.working_text, start, end),
                    change_id: None,
                    versions: vec![],
                });
                if hits.len() > 200 {
                    hits.truncate(200);
                    return Ok(Search {
                        hits,
                        truncated: true,
                    });
                }
            }
        }
    }
    Ok(Search {
        hits,
        truncated: false,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_case_folding_keeps_original_byte_ranges() {
        let text = "😀 Äpfel äPFEL İ";
        assert_eq!(ranges(text, "äpfel", false), vec![(5, 11), (12, 18)]);
        assert_eq!(ranges(text, "äpfel", true), vec![]);
        assert_eq!(ranges(text, "i", false), vec![(19, 21)]);
        assert_eq!(map_position("😀 eins eins", "Ä 😀 eins eins", 13), 16);
        assert_eq!(map_position("abc verschwunden def", "abc def", 10), 4);
    }
    #[test]
    fn searches_old_versions_deleted_words_and_caps_results() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::create(&temp.path().join("book"), "Suche").unwrap();
        store
            .import_bytes("Text", "😀 alte Wörter\r\n\r\nNoch ein Absatz".as_bytes())
            .unwrap();
        let id = store.project().unwrap().documents[0].id.clone();
        store
            .save(&id, 0, "😀 neue Wörter\r\n\r\nNoch ein Absatz")
            .unwrap();
        let found = search(&store, "alte", true, false).unwrap();
        assert_eq!(found.hits.len(), 1);
        assert_eq!(found.hits[0].versions.last().unwrap().text, "neue");
        assert_eq!(
            &store.project().unwrap().documents[0].working_text
                [found.hits[0].start_byte..found.hits[0].end_byte],
            "neue"
        );
        assert!(
            search(&store, "alte", false, false)
                .unwrap()
                .hits
                .is_empty()
        );
        store
            .save(&id, 1, "😀 Wörter\r\n\r\nNoch ein Absatz")
            .unwrap();
        assert_eq!(
            search(&store, "neue", true, false).unwrap().hits[0].start_byte,
            search(&store, "neue", true, false).unwrap().hits[0].end_byte
        );
        store
            .import_bytes("Viele", "Wort ".repeat(250).as_bytes())
            .unwrap();
        let found = search(&store, "Wort", false, false).unwrap();
        assert!(found.truncated);
        assert_eq!(found.hits.len(), 200);
        assert!(search(&store, "", false, false).is_err());
    }
    #[test]
    fn v3_migration_keeps_original_history_and_creates_one_backup() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("legacy");
        let mut store = Store::create(&root, "Alt").unwrap();
        let id = store.import_bytes("Text", "Grüße".as_bytes()).unwrap();
        store.save(&id, 0, "Grüße neu").unwrap();
        drop(store);
        let db = rusqlite::Connection::open(root.join("project.sqlite3")).unwrap();
        db.execute_batch("DROP TABLE audio_originals; DROP TABLE audio_takes; DROP TABLE block_documents; DROP TABLE block_operations; DROP TABLE characters; DROP TABLE editor_positions; UPDATE projects SET schema_version=3; PRAGMA user_version=3;").unwrap();
        drop(db);
        let store = Store::open(&root).unwrap();
        assert_eq!(store.project().unwrap().documents[0].original_text, "Grüße");
        assert_eq!(store.project().unwrap().documents[0].revision, 1);
        assert!(store.history_status(&id).unwrap().can_undo);
        store.save_cursor(&id, 1, 7, 11).unwrap();
        drop(store);
        let store = Store::open(&root).unwrap();
        assert_eq!(store.cursor(&id).unwrap().unwrap().start_byte, 7);
        assert_eq!(std::fs::read_dir(root.join("backups")).unwrap().count(), 1);
    }
    #[test]
    fn cursor_survives_restart_and_edits_with_revision_and_unicode_guards() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("book");
        let mut store = Store::create(&root, "Cursor").unwrap();
        store
            .import_bytes("Text", "😀 eins eins".as_bytes())
            .unwrap();
        let id = store.project().unwrap().documents[0].id.clone();
        assert!(store.cursor(&id).unwrap().is_none());
        assert!(store.save_cursor(&id, 0, 1, 4).is_err());
        store.save_cursor(&id, 0, 10, 14).unwrap();
        store.save(&id, 0, "Ä 😀 eins eins").unwrap();
        assert!(store.save_cursor(&id, 0, 0, 0).is_err());
        drop(store);
        let mut store = Store::open(&root).unwrap();
        let cursor = store.cursor(&id).unwrap().unwrap();
        assert_eq!((cursor.start_byte, cursor.end_byte), (13, 17));
        store.history_step(&id, 1, false).unwrap();
        let cursor = store.cursor(&id).unwrap().unwrap();
        assert_eq!((cursor.start_byte, cursor.end_byte), (10, 14));
        assert_eq!(
            store.project().unwrap().documents[0].original_text,
            "😀 eins eins"
        );
    }
}
