use crate::store::{Result, Store, relative_file};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: String,
    pub label: String,
    pub count: usize,
    pub examples: Vec<String>,
    pub origin: String,
}
fn key(line: &str, numbers: bool) -> String {
    let mut output = String::new();
    let mut digit = false;
    for ch in line
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
    {
        if numbers && (ch.is_ascii_digit() || ch.is_control()) {
            if !digit {
                output.push('#');
            }
            digit = true;
        } else {
            output.push(ch);
            digit = false;
        }
    }
    output
}
fn groups(text: &str, pages: &[String], selected: Option<&str>) -> Vec<Candidate> {
    let mut patterns: BTreeMap<String, (String, bool, String)> = BTreeMap::new();
    let mut margins: BTreeMap<String, (BTreeSet<usize>, String)> = BTreeMap::new();
    for (index, page) in pages.iter().enumerate() {
        let lines: Vec<_> = page
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        for line in lines.iter().take(3).chain(lines.iter().rev().take(3)) {
            if line.chars().count() > 160 {
                continue;
            }
            let entry = margins.entry(key(line, true)).or_default();
            entry.0.insert(index);
            entry.1 = (*line).to_string();
        }
    }
    let threshold = 2.max(pages.len().div_ceil(3));
    for (pattern, (occurrences, label)) in margins {
        if occurrences.len() >= threshold {
            patterns.insert(format!("margin:{pattern}"), (pattern, true, label));
        }
    }
    // The full PDF extractor can join a page footer and next page header on one
    // text line. Recognize their combination only when no body text remains.
    let margin_texts: Vec<String> = patterns
        .values()
        .map(|(pattern, _, _)| key(&pattern.replace('#', ""), false))
        .filter(|s| !s.is_empty())
        .collect();
    for line in text.lines().filter(|l| l.chars().count() <= 320) {
        let pattern = key(line, true);
        let mut remainder = key(&pattern.replace('#', ""), false);
        let mut matched = false;
        for margin in &margin_texts {
            if remainder.contains(margin) {
                matched = true;
                remainder = remainder.replace(margin, "");
            }
        }
        if matched && !remainder.chars().any(char::is_alphanumeric) {
            patterns
                .entry(format!("margin:{pattern}"))
                .or_insert_with(|| (pattern.clone(), true, pattern.replace('#', "…")));
        }
    }
    if let Some(line) = selected
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains(['\n', '\r']) && s.chars().count() <= 160)
    {
        patterns.insert(
            format!("selected:{}", key(line, false)),
            (key(line, false), false, line.to_string()),
        );
    }
    patterns
        .into_iter()
        .filter_map(|(id, (pattern, numbers, label))| {
            let found: Vec<_> = text
                .lines()
                .enumerate()
                .filter(|(_, line)| key(line, numbers) == pattern)
                .collect();
            if found.is_empty() {
                return None;
            }
            let examples = found
                .iter()
                .take(4)
                .map(|(i, line)| format!("Zeile {}: {}", i + 1, line.trim()))
                .collect();
            let label = if label.chars().any(char::is_control) {
                pattern.replace('#', "…")
            } else {
                label
            };
            Some(Candidate {
                origin: if numbers {
                    "Wiederkehrender PDF-Seitenrand"
                } else {
                    "Markierte Zeile"
                }
                .into(),
                id,
                label,
                count: found.len(),
                examples,
            })
        })
        .collect()
}
fn current(store: &Store, doc: &str, revision: i64) -> Result<(String, String)> {
    let document = store
        .project()?
        .documents
        .into_iter()
        .find(|d| d.id == doc)
        .ok_or("Dokument fehlt")?;
    if document.revision != revision {
        return Err("Text hat sich geändert. Bitte die PDF-Zeilen erneut erkennen.".into());
    }
    if !document.source_path.ends_with(".pdf") {
        return Err("Diese Funktion ist für importierte PDFs verfügbar".into());
    }
    Ok((document.working_text, document.source_path))
}
pub fn inspect(
    store: &Store,
    doc: &str,
    revision: i64,
    selected: Option<&str>,
) -> Result<Vec<Candidate>> {
    let (text, path) = current(store, doc, revision)?;
    let path = relative_file(&store.root, &path)?;
    if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 20 * 1024 * 1024 {
        return Err("PDF überschreitet 20 MiB".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let pages = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(&bytes))
        .map_err(|_| "PDF-Seiten konnten nicht gelesen werden")?
        .map_err(|_| "PDF-Seiten konnten nicht gelesen werden")?;
    Ok(groups(&text, &pages, selected))
}
pub fn apply(
    store: &mut Store,
    doc: &str,
    revision: i64,
    ids: &[String],
    selected: Option<&str>,
) -> Result<()> {
    if ids.is_empty() {
        return Err("Bitte mindestens eine Zeilengruppe auswählen".into());
    }
    let allowed = inspect(store, doc, revision, selected)?;
    if ids.iter().any(|id| !allowed.iter().any(|c| &c.id == id)) {
        return Err("Die Auswahl ist nicht mehr gültig. Bitte erneut erkennen.".into());
    }
    let (text, _) = current(store, doc, revision)?;
    let mut cleaned = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let hide = ids.iter().any(|id| {
            if let Some(pattern) = id.strip_prefix("margin:") {
                key(line, true) == pattern
            } else if let Some(pattern) = id.strip_prefix("selected:") {
                key(line, false) == pattern
            } else {
                false
            }
        });
        if !hide {
            cleaned.push_str(line);
        }
    }
    if cleaned.trim().is_empty() {
        return Err("Die Auswahl würde den gesamten Text ausblenden. Bitte eingrenzen.".into());
    }
    store.save(doc, revision, &cleaned)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_pdf_margins_are_detected_and_excluded_from_synced_blocks_and_zip() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(&dir.path().join("book"), "Buch").unwrap();
        let path = dir.path().join("margin.pdf");
        std::fs::write(&path, include_bytes!("../tests/fixtures/margins.pdf")).unwrap();
        let id = store.import_file(&path).unwrap();
        let candidates = inspect(&store, &id, 0, None).unwrap();
        assert!(
            candidates
                .iter()
                .any(|c| c.id == "margin:Kopfzeile" && c.count == 3)
        );
        assert!(
            candidates
                .iter()
                .any(|c| c.id == "margin:Seite #" && c.count == 3)
        );
        let workspace = crate::blocks::workspace(&mut store.db, &id).unwrap();
        apply(
            &mut store,
            &id,
            0,
            &["margin:Kopfzeile".into(), "margin:Seite #".into()],
            None,
        )
        .unwrap();
        assert!(crate::blocks::workspace(&mut store.db, &id).unwrap().stale);
        let synced = crate::blocks::edit(
            &mut store.db,
            &id,
            workspace.generation,
            1,
            crate::blocks::Edit::Sync,
        )
        .unwrap();
        assert!(
            synced
                .blocks
                .iter()
                .all(|b| !b.text.contains("Kopfzeile") && !b.text.contains("Seite"))
        );
        assert!(
            store.project().unwrap().documents[0]
                .working_text
                .contains("Kapitel B Inhalt")
        );
        let zip = dir.path().join("book.zip");
        crate::archive::project(&store, &zip).unwrap();
        let restored = crate::archive::import(&zip, &dir.path().join("restored")).unwrap();
        restored.validate_archive().unwrap();
        assert!(
            !restored.project().unwrap().documents[0]
                .working_text
                .contains("Kopfzeile")
        );
        assert!(
            restored.project().unwrap().documents[0]
                .original_text
                .contains("Kopfzeile")
        );
    }
    #[test]
    fn repeats_numbers_and_manual_lines_require_explicit_selection() {
        let pages = vec![
            "Buchname\nKapiteltext A\nSeite 1".into(),
            "Buchname\nKapiteltext B\nSeite 2".into(),
            "Buchname\nKapiteltext C\nSeite 3".into(),
        ];
        let text = pages.join("\n");
        let candidates = groups(&text, &pages, None);
        assert_eq!(candidates.len(), 2);
        assert!(
            candidates
                .iter()
                .any(|c| c.id == "margin:Seite #" && c.count == 3)
        );
        assert_eq!(groups("X\nInhalt\nX", &[], Some("X"))[0].count, 2);
        assert!(groups("Keine Wiederholung", &[], None).is_empty());
        let glyph_pages = vec![
            "Kopf\u{8} \u{18}\nInhalt A".into(),
            "Kopf\u{8} \u{18}0\nInhalt B".into(),
            "Kopf\u{8} \u{18}\u{18}\nInhalt C".into(),
        ];
        let detected = groups(&glyph_pages.join("\n"), &glyph_pages, None);
        assert_eq!(detected.len(), 1);
        assert_eq!(detected[0].count, 3);
        assert!(!detected[0].label.chars().any(char::is_control));
        let pages = vec![
            "x Buchtitel \u{8} \u{18}".into(),
            "\u{18} Buchtitel x\nInhalt A".into(),
            "x Buchtitel \u{8} \u{18}".into(),
            "\u{18} Buchtitel x\nInhalt B".into(),
        ];
        let joined = "x Buchtitel \u{8} \u{18}\u{18} Buchtitel x\nInhalt A\nx Buchtitel \u{8} \u{18}\u{18} Buchtitel x\nInhalt B";
        let combined = groups(joined, &pages, None);
        assert_eq!(combined.len(), 1);
        assert_eq!(combined[0].count, 2);
        assert!(
            groups(
                "Inhalt vor x Buchtitel \u{8} \u{18} Buchtitel x",
                &pages,
                None
            )
            .is_empty()
        );
        assert!(groups("X\nInhalt", &[], Some("X\nInhalt")).is_empty());
    }
    #[test]
    fn exclusion_is_undoable_keeps_pdf_and_revision_conflicts_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(&dir.path().join("book"), "Buch").unwrap();
        let path = dir.path().join("text.pdf");
        let bytes = include_bytes!("../tests/fixtures/text.pdf");
        std::fs::write(&path, bytes).unwrap();
        let id = store.import_file(&path).unwrap();
        store
            .save(&id, 0, "Kopf\r\nGrüße 😀\r\nKopf\r\nEnde")
            .unwrap();
        let candidates = inspect(&store, &id, 1, Some("Kopf")).unwrap();
        assert_eq!(candidates[0].count, 2);
        assert!(apply(&mut store, &id, 0, &["selected:Kopf".into()], Some("Kopf")).is_err());
        assert!(
            apply(
                &mut store,
                &id,
                1,
                &["selected:Grüße 😀".into()],
                Some("Kopf")
            )
            .is_err()
        );
        apply(&mut store, &id, 1, &["selected:Kopf".into()], Some("Kopf")).unwrap();
        let doc = &store.project().unwrap().documents[0];
        assert_eq!(doc.working_text, "Grüße 😀\r\nEnde");
        assert_eq!(
            std::fs::read(store.root.join(&doc.source_path)).unwrap(),
            bytes
        );
        store.history_step(&id, 2, false).unwrap();
        assert_eq!(
            store.project().unwrap().documents[0].working_text,
            "Kopf\r\nGrüße 😀\r\nKopf\r\nEnde"
        );
    }
}
