use crate::store::Result;
use scraper::{ElementRef, Html, Node, Selector};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
};
use zip::ZipArchive;
const MAX: u64 = 20 * 1024 * 1024;
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub label: String,
    pub start_byte: usize,
    pub end_byte: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Structure {
    pub kind: String,
    pub entries: Vec<Section>,
    pub warnings: Vec<String>,
}
pub struct Book {
    pub text: String,
    pub structure: Structure,
}
fn read(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Vec<u8>> {
    let file = zip
        .by_name(name)
        .map_err(|_| format!("EPUB-Datei fehlt oder ist verschlüsselt: {name}"))?;
    if file.size() > MAX {
        return Err("EPUB-Eintrag überschreitet 20 MiB".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "EPUB-Eintrag konnte nicht gelesen werden")?;
    if bytes.len() as u64 > MAX {
        return Err("EPUB-Eintrag zu groß".into());
    }
    Ok(bytes)
}
fn decode(bytes: Vec<u8>) -> Result<String> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        if !bytes.len().is_multiple_of(2) {
            return Err("Ungültiger UTF-16-Text im EPUB".into());
        }
        let le = bytes[0] == 0xff;
        let words: Vec<_> = bytes[2..]
            .chunks_exact(2)
            .map(|c| {
                if le {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        String::from_utf16(&words).map_err(|_| "Ungültiger UTF-16-Text im EPUB".into())
    } else {
        String::from_utf8(bytes)
            .map(|s| s.trim_start_matches('\u{feff}').to_string())
            .map_err(|_| "EPUB-Text muss UTF-8 oder UTF-16 sein".into())
    }
}
fn xml(text: &str) -> Result<roxmltree::Document<'_>> {
    roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 100_000,
            ..Default::default()
        },
    )
    .map_err(|_| "EPUB-Struktur-XML ist ungültig oder enthält nicht erlaubte DTDs".into())
}
fn path(base: &str, href: &str) -> Result<String> {
    let href = href.split('#').next().unwrap_or("");
    if href.is_empty() || href.starts_with('/') || href.contains(['\\', ':', '?', '\0']) {
        return Err("Ungültiger EPUB-Ressourcenpfad".into());
    }
    let mut decoded = Vec::new();
    let bytes = href.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let h = bytes.get(i + 1..i + 3).ok_or("Ungültiger EPUB-Pfad")?;
            decoded.push(
                u8::from_str_radix(
                    std::str::from_utf8(h).map_err(|_| "Ungültiger EPUB-Pfad")?,
                    16,
                )
                .map_err(|_| "Ungültiger EPUB-Pfad")?,
            );
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    let href = String::from_utf8(decoded).map_err(|_| "Ungültiger EPUB-Pfad")?;
    if href.starts_with('/') || href.contains(['\\', ':', '?', '\0']) {
        return Err("Ungültiger EPUB-Pfad".into());
    }
    let mut parts: Vec<_> = base.split('/').filter(|s| !s.is_empty()).collect();
    for p in href.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop().ok_or("EPUB-Pfad verlässt das Archiv")?;
            }
            _ => parts.push(p),
        }
    }
    Ok(parts.join("/"))
}
fn separator(out: &mut String) {
    while out.ends_with(' ') {
        out.pop();
    }
    if !out.is_empty() && !out.ends_with("\n\n") {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
    }
}
fn render(el: ElementRef<'_>, out: &mut String, depth: usize) -> Result<()> {
    if depth > 128 {
        return Err("EPUB-HTML ist zu tief verschachtelt".into());
    }
    let name = el.value().name();
    if matches!(name, "script" | "style" | "head" | "noscript" | "template")
        || el.attr("hidden").is_some()
        || el.attr("aria-hidden") == Some("true")
    {
        return Ok(());
    }
    let block = matches!(
        name,
        "p" | "div"
            | "section"
            | "article"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "li"
            | "blockquote"
            | "tr"
            | "dt"
            | "dd"
            | "figcaption"
    );
    if block {
        separator(out);
    }
    if name == "br" {
        out.push('\n');
    }
    for child in el.children() {
        match child.value() {
            Node::Text(t) => {
                for c in t.chars() {
                    if c.is_whitespace() {
                        if !out.is_empty() && !out.ends_with([' ', '\n']) {
                            out.push(' ');
                        }
                    } else {
                        out.push(c);
                    }
                }
            }
            Node::Element(_) => {
                if let Some(el) = ElementRef::wrap(child) {
                    render(el, out, depth + 1)?;
                }
            }
            _ => {}
        }
        if out.len() as u64 > MAX {
            return Err("EPUB-Text überschreitet 20 MiB".into());
        }
    }
    if block {
        separator(out);
    }
    if matches!(name, "td" | "th") {
        out.push(' ');
    }
    Ok(())
}
pub fn extract(bytes: &[u8]) -> Result<Book> {
    if bytes.len() as u64 > MAX {
        return Err("EPUB überschreitet 20 MiB".into());
    }
    let mut zip =
        ZipArchive::new(Cursor::new(bytes)).map_err(|_| "Keine gültige EPUB-ZIP-Datei")?;
    if zip.len() > 10_000 {
        return Err("EPUB enthält zu viele Dateien".into());
    }
    let mut names = BTreeSet::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let f = zip.by_index(i).map_err(|_| "EPUB-ZIP ist beschädigt")?;
        let name = f.name().map_err(|_| "EPUB-Pfad ist ungültig")?;
        if name.starts_with('/')
            || name.contains(['\\', ':', '\0'])
            || name.split('/').any(|p| p == "..")
            || f.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000)
            || !names.insert(name.to_lowercase())
        {
            return Err("EPUB enthält unsichere oder doppelte Pfade".into());
        }
        total = total.checked_add(f.size()).ok_or("EPUB ist zu groß")?;
        if total > 128 * 1024 * 1024 || f.size() > MAX {
            return Err("Entpacktes EPUB überschreitet die Größenlimits".into());
        }
    }
    if read(&mut zip, "mimetype")? != b"application/epub+zip" {
        return Err("EPUB-Medientyp fehlt oder ist ungültig".into());
    }
    let container = decode(read(&mut zip, "META-INF/container.xml")?)?;
    let doc = xml(&container)?;
    let package = doc
        .descendants()
        .find(|n| n.has_tag_name("rootfile"))
        .and_then(|n| n.attribute("full-path"))
        .ok_or("EPUB-Paketdatei fehlt")?;
    let package = path("", package)?;
    let base = package.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
    let opf = decode(read(&mut zip, &package)?)?;
    let doc = xml(&opf)?;
    let mut manifest = BTreeMap::new();
    for item in doc.descendants().filter(|n| n.has_tag_name("item")) {
        let id = item.attribute("id").ok_or("EPUB-Manifest-ID fehlt")?;
        if manifest
            .insert(
                id,
                (
                    item.attribute("href")
                        .ok_or("EPUB-Ressourcenadresse fehlt")?,
                    item.attribute("media-type").unwrap_or(""),
                ),
            )
            .is_some()
        {
            return Err("Doppelte EPUB-Manifest-ID".into());
        }
    }
    let mut encrypted = BTreeSet::new();
    if names.contains("meta-inf/encryption.xml") {
        let data = decode(read(&mut zip, "META-INF/encryption.xml")?)?;
        let doc = xml(&data)?;
        for n in doc
            .descendants()
            .filter(|n| n.has_tag_name("CipherReference"))
        {
            if let Some(uri) = n.attribute("URI") {
                encrypted.insert(path("", uri)?);
            }
        }
    }
    let spine = doc
        .descendants()
        .find(|n| n.has_tag_name("spine"))
        .ok_or("EPUB-Lesereihenfolge fehlt")?;
    let mut text = String::new();
    let mut entries = Vec::new();
    let mut empty = 0;
    let mut nonlinear = 0;
    let mut seen = BTreeSet::new();
    for item in spine.children().filter(|n| n.has_tag_name("itemref")) {
        if item.attribute("linear") == Some("no") {
            nonlinear += 1;
            continue;
        }
        let id = item.attribute("idref").ok_or("EPUB-Leseverweis fehlt")?;
        let (href, mime) = manifest
            .get(id)
            .ok_or("EPUB-Leseverweis nicht im Manifest")?;
        let resource = path(base, href)?;
        if !seen.insert(resource.clone()) {
            return Err("EPUB-Lesereihenfolge enthält doppelte Kapitel".into());
        }
        if encrypted.contains(&resource) {
            return Err(
                "Dieses EPUB hat verschlüsselten Text (DRM) und kann nicht eingelesen werden"
                    .into(),
            );
        }
        if !matches!(*mime, "application/xhtml+xml" | "text/html") {
            return Err("EPUB enthält nicht unterstützte Dokumente in der Lesereihenfolge".into());
        }
        let html = Html::parse_document(&decode(read(&mut zip, &resource)?)?);
        let body = html
            .select(&Selector::parse("body").unwrap())
            .next()
            .ok_or("EPUB-Kapitel hat keinen Textkörper")?;
        let mut chapter = String::new();
        render(body, &mut chapter, 0)?;
        let chapter = chapter.trim();
        if chapter.is_empty() {
            empty += 1;
            continue;
        }
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        let start = text.len();
        text.push_str(chapter);
        if text.len() as u64 > MAX {
            return Err("EPUB-Text überschreitet 20 MiB".into());
        }
        let label = body
            .select(&Selector::parse("h1,h2,h3,h4,h5,h6").unwrap())
            .next()
            .map(|h| {
                h.text()
                    .collect::<String>()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                format!(
                    "Kapitel {} · {}",
                    entries.len() + 1,
                    resource.rsplit('/').next().unwrap_or("Abschnitt")
                )
            });
        entries.push(Section {
            label: label.chars().take(160).collect(),
            start_byte: start,
            end_byte: text.len(),
        });
    }
    if entries.is_empty() {
        return Err("EPUB enthält keinen lesbaren Text in der Lesereihenfolge".into());
    }
    let mut warnings = Vec::new();
    if empty > 0 {
        warnings.push(format!(
            "{empty} Abschnitte ohne Text (z. B. Bildseiten); keine OCR."
        ));
    }
    if nonlinear > 0 {
        warnings.push(format!(
            "{nonlinear} Zusatzabschnitte außerhalb der linearen Lesereihenfolge."
        ));
    }
    Ok(Book {
        text,
        structure: Structure {
            kind: "chapters".into(),
            entries,
            warnings,
        },
    })
}

#[cfg(test)]
pub(crate) fn fixture(href: &str, encrypted: bool) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut files = vec![
        ("mimetype", "application/epub+zip".to_string()),
        ("META-INF/container.xml", "<container><rootfiles><rootfile full-path=\"book/content.opf\"/></rootfiles></container>".into()),
        ("book/content.opf", format!("<package><manifest><item id=\"b\" href=\"second.xhtml\" media-type=\"application/xhtml+xml\"/><item id=\"a\" href=\"{href}\" media-type=\"application/xhtml+xml\"/></manifest><spine><itemref idref=\"a\"/><itemref idref=\"b\"/></spine></package>")),
        ("book/second.xhtml", "<html><body><h1>Zweites Kapitel</h1><p>Weiter.</p></body></html>".into()),
        ("book/first.xhtml", "<html><head><title>Ignorieren</title></head><body><h1>Äpfel</h1><p>Ein <em>schönes</em> Buch &amp; mehr.</p><script>Geheim</script><p hidden=\"hidden\">Unsichtbar</p></body></html>".into()),
    ];
    if encrypted {
        files.push((
            "META-INF/encryption.xml",
            "<encryption><CipherReference URI=\"book/first.xhtml\"/></encryption>".into(),
        ));
    }
    for (name, text) in files {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_spine_preserves_unicode_paragraphs_and_ignores_scripts() {
        let book = extract(&fixture("first.xhtml", false)).unwrap();
        assert_eq!(
            book.text,
            "Äpfel\n\nEin schönes Buch & mehr.\n\nZweites Kapitel\n\nWeiter."
        );
        assert_eq!(book.structure.entries.len(), 2);
        let second = &book.structure.entries[1];
        assert_eq!(
            &book.text[second.start_byte..second.end_byte],
            "Zweites Kapitel\n\nWeiter."
        );
    }
    #[test]
    fn rejects_external_paths_traversal_missing_chapters_and_drm() {
        for href in [
            "https://example.com/book",
            "../../outside.xhtml",
            "%2foutside.xhtml",
            "missing.xhtml",
        ] {
            assert!(extract(&fixture(href, false)).is_err(), "{href}");
        }
        assert!(
            extract(&fixture("first.xhtml", true))
                .err()
                .unwrap()
                .contains("DRM")
        );
        assert!(extract(b"not an epub").is_err());
    }
    #[test]
    fn percent_encoded_internal_paths_are_supported() {
        assert!(extract(&fixture("%66irst.xhtml", false)).is_ok());
    }
}
