use crate::{
    audio, blocks,
    store::{Result, Store},
};
use rusqlite::{Connection, params};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    path::Path,
};

pub const LIBRARY_BLOCK: &str = "__timeline__";
const MAX_MS: i64 = 28_800_000;
type StoredClip = (String, String, String, i64, i64);
fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}
fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Clone, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub kind: String,
    pub source_id: String,
    pub block_id: Option<String>,
    pub start_ms: u64,
    pub duration_ms: u64,
    pub gain_percent: u8,
    pub label: String,
    pub text: String,
    pub note: String,
    pub take_id: Option<String>,
}

fn active(store: &Store, doc: &str) -> Result<HashMap<String, (String, u64)>> {
    let mut stmt=store.db.prepare("SELECT a.block_id,a.take_id,t.duration_ms FROM active_audio a JOIN audio_takes t ON t.id=a.take_id WHERE a.document_id=?1").map_err(err)?;
    stmt.query_map([doc], |r| {
        Ok((
            r.get::<_, String>(0)?,
            (r.get::<_, String>(1)?, r.get::<_, i64>(2)? as u64),
        ))
    })
    .map_err(err)?
    .map(|row| row.map_err(err))
    .collect()
}
fn raw(store: &Store, doc: &str) -> Result<Vec<StoredClip>> {
    let mut stmt=store.db.prepare("SELECT id,kind,source_id,start_ms,gain_percent FROM timeline_clips WHERE document_id=?1 ORDER BY start_ms,id").map_err(err)?;
    stmt.query_map([doc], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
    })
    .map_err(err)?
    .map(|row| row.map_err(err))
    .collect()
}
fn insert(
    db: &Connection,
    doc: &str,
    kind: &str,
    source: &str,
    start: i64,
    gain: i64,
) -> Result<String> {
    if !(0..=MAX_MS).contains(&start) {
        return Err("Position liegt außerhalb der achtstündigen Timeline".into());
    }
    let id = new_id();
    db.execute(
        "INSERT INTO timeline_clips(id,document_id,kind,source_id,start_ms,gain_percent) VALUES(?1,?2,?3,?4,?5,?6)",
        params![id, doc, kind, source, start, gain],
    )
    .map_err(err)?;
    Ok(id)
}
fn ensure(store: &mut Store, doc: &str) -> Result<()> {
    let workspace = blocks::workspace(&mut store.db, doc)?;
    let current = active(store, doc)?;
    let sounds = audio::snippets(store, doc)?;
    let initialized: bool = store
        .db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM timeline_documents WHERE document_id=?1)",
            [doc],
            |r| r.get(0),
        )
        .map_err(err)?;
    let existing = raw(store, doc)?;
    let mut known_speech: HashSet<String> = existing
        .iter()
        .filter(|(_, kind, _, _, _)| kind == "speech")
        .map(|(_, _, source, _, _)| source.clone())
        .collect();
    let mut known_sound: HashSet<String> = existing
        .iter()
        .filter(|(_, kind, _, _, _)| kind == "sound")
        .map(|(_, _, source, _, _)| source.clone())
        .collect();
    let mut positions: HashMap<String, (i64, i64)> = existing
        .iter()
        .filter(|(_, kind, _, _, _)| kind == "speech")
        .map(|(_, _, source, start, _)| {
            (
                source.clone(),
                (
                    *start,
                    current.get(source).map(|(_, d)| *d as i64).unwrap_or(0),
                ),
            )
        })
        .collect();
    let mut cursor = if initialized {
        existing
            .iter()
            .map(|(_, kind, source, start, _)| {
                let duration = if kind == "speech" {
                    current.get(source).map(|(_, d)| *d).unwrap_or(0)
                } else {
                    sounds
                        .iter()
                        .find(|s| &s.id == source)
                        .map(|s| s.duration_ms)
                        .unwrap_or(0)
                };
                start.saturating_add(duration as i64)
            })
            .max()
            .unwrap_or(0)
    } else {
        0
    };
    let tx = store.db.transaction().map_err(err)?;
    if !initialized {
        tx.execute(
            "INSERT INTO timeline_documents(document_id) VALUES(?1)",
            [doc],
        )
        .map_err(err)?;
    }
    for (index, block) in workspace.blocks.iter().enumerate() {
        if !initialized {
            for sound in sounds
                .iter()
                .filter(|s| s.block_id == block.block.id && s.position == "before")
            {
                insert(&tx, doc, "sound", &sound.id, cursor, 100)?;
                known_sound.insert(sound.id.clone());
                cursor += sound.duration_ms as i64;
            }
        }
        if let Some((_, duration)) = current.get(&block.block.id)
            && known_speech.insert(block.block.id.clone())
        {
            let duration = *duration as i64;
            let next = workspace.blocks[index + 1..]
                .iter()
                .find_map(|later| positions.get(&later.block.id).map(|(start, _)| *start));
            let previous_end = workspace.blocks[..index]
                .iter()
                .filter_map(|earlier| positions.get(&earlier.block.id))
                .map(|(start, length)| start + length)
                .max()
                .unwrap_or(0);
            let start = if initialized {
                if let Some(next_start) = next {
                    let start = next_start.max(previous_end);
                    let shift = start - next_start + duration;
                    tx.execute("UPDATE timeline_clips SET start_ms=start_ms+?1 WHERE document_id=?2 AND start_ms>=?3",params![shift,doc,next_start]).map_err(err)?;
                    for (position, _) in positions.values_mut() {
                        if *position >= next_start {
                            *position += shift;
                        }
                    }
                    cursor += shift;
                    start
                } else {
                    cursor.max(previous_end)
                }
            } else {
                cursor
            };
            insert(&tx, doc, "speech", &block.block.id, start, 100)?;
            positions.insert(block.block.id.clone(), (start, duration));
            cursor = cursor.max(start + duration);
        }
        if !initialized {
            for sound in sounds
                .iter()
                .filter(|s| s.block_id == block.block.id && s.position == "after")
            {
                insert(&tx, doc, "sound", &sound.id, cursor, 100)?;
                known_sound.insert(sound.id.clone());
                cursor += sound.duration_ms as i64;
            }
        }
    }
    for sound in &sounds {
        if known_sound.insert(sound.id.clone()) {
            insert(&tx, doc, "sound", &sound.id, cursor, 100)?;
            cursor += sound.duration_ms as i64;
        }
    }
    tx.commit().map_err(err)
}
pub fn clips(store: &mut Store, doc: &str) -> Result<Vec<Clip>> {
    ensure(store, doc)?;
    let workspace = blocks::workspace(&mut store.db, doc)?;
    let current = active(store, doc)?;
    let sounds = audio::snippets(store, doc)?;
    Ok(raw(store, doc)?
        .into_iter()
        .filter_map(|(id, kind, source, start, gain)| {
            if kind == "speech" {
                let block = workspace.blocks.iter().find(|b| b.block.id == source)?;
                let take = current.get(&source);
                Some(Clip {
                    id,
                    kind,
                    source_id: source.clone(),
                    block_id: Some(source),
                    start_ms: start as u64,
                    duration_ms: take.map(|(_, d)| *d).unwrap_or(0),
                    gain_percent: gain as u8,
                    label: format!(
                        "Block {:04}",
                        workspace
                            .blocks
                            .iter()
                            .position(|b| b.block.id == block.block.id)
                            .unwrap_or(0)
                            + 1
                    ),
                    text: block.text.clone(),
                    note: block.block.note.clone(),
                    take_id: take.map(|(id, _)| id.clone()),
                })
            } else {
                let sound = sounds.iter().find(|s| s.id == source)?;
                Some(Clip {
                    id,
                    kind,
                    source_id: source,
                    block_id: if sound.block_id == LIBRARY_BLOCK {
                        None
                    } else {
                        Some(sound.block_id.clone())
                    },
                    start_ms: start as u64,
                    duration_ms: sound.duration_ms,
                    gain_percent: gain as u8,
                    label: sound.label.clone(),
                    text: String::new(),
                    note: String::new(),
                    take_id: None,
                })
            }
        })
        .collect::<Vec<_>>())
}

// Timeline positions are an edit decision; they never change the source block order.
pub fn move_clip(store: &mut Store, doc: &str, id: &str, requested_ms: i64) -> Result<Vec<Clip>> {
    let items = clips(store, doc)?;
    let selected = items
        .iter()
        .find(|clip| clip.id == id)
        .ok_or("Timeline-Clip fehlt")?;
    let target = requested_ms.clamp(0, MAX_MS);
    if target + selected.duration_ms as i64 > MAX_MS {
        return Err("Clip überschreitet die achtstündige Timeline".into());
    }
    if target == selected.start_ms as i64 {
        return Ok(items);
    }
    store
        .db
        .execute(
            "UPDATE timeline_clips SET start_ms=?1 WHERE id=?2 AND document_id=?3",
            params![target, id, doc],
        )
        .map_err(err)?;
    clips(store, doc)
}

pub fn move_clips(
    store: &mut Store,
    doc: &str,
    ids: &[String],
    delta_ms: i64,
) -> Result<Vec<Clip>> {
    if ids.is_empty() {
        return Err("Keine Timeline-Clips ausgewählt".into());
    }
    let unique: HashSet<&str> = ids.iter().map(String::as_str).collect();
    if unique.len() != ids.len() {
        return Err("Timeline-Auswahl enthält doppelte Clips".into());
    }
    let items = clips(store, doc)?;
    let selected: Vec<_> = items
        .iter()
        .filter(|clip| unique.contains(clip.id.as_str()))
        .collect();
    if selected.len() != ids.len() {
        return Err("Mindestens ein Timeline-Clip fehlt".into());
    }
    for clip in &selected {
        let target = (clip.start_ms as i64)
            .checked_add(delta_ms)
            .ok_or("Timeline-Position ist zu groß")?;
        let end = target
            .checked_add(clip.duration_ms as i64)
            .ok_or("Timeline-Position ist zu groß")?;
        if target < 0 || end > MAX_MS {
            return Err("Auswahl überschreitet die achtstündige Timeline".into());
        }
    }
    if delta_ms == 0 {
        return Ok(items);
    }
    let tx = store.db.transaction().map_err(err)?;
    for id in ids {
        let changed = tx
            .execute(
                "UPDATE timeline_clips SET start_ms=start_ms+?1 WHERE id=?2 AND document_id=?3",
                params![delta_ms, id, doc],
            )
            .map_err(err)?;
        if changed != 1 {
            return Err("Timeline-Clip fehlt".into());
        }
    }
    tx.commit().map_err(err)?;
    clips(store, doc)
}

pub fn pack_clips(store: &mut Store, doc: &str, gap_ms: u32) -> Result<Vec<Clip>> {
    if gap_ms > 60_000 {
        return Err("Die Pause darf höchstens 60 Sekunden betragen".into());
    }
    let items = clips(store, doc)?;
    let mut cursor = 0i64;
    for (index, clip) in items.iter().enumerate() {
        if index > 0 {
            cursor += i64::from(gap_ms);
        }
        cursor = cursor
            .checked_add(clip.duration_ms as i64)
            .ok_or("Timeline ist zu lang")?;
        if cursor > MAX_MS {
            return Err("Timeline überschreitet acht Stunden".into());
        }
    }
    let tx = store.db.transaction().map_err(err)?;
    cursor = 0;
    for (index, clip) in items.iter().enumerate() {
        if index > 0 {
            cursor += i64::from(gap_ms);
        }
        tx.execute(
            "UPDATE timeline_clips SET start_ms=?1 WHERE id=?2 AND document_id=?3",
            params![cursor, clip.id, doc],
        )
        .map_err(err)?;
        cursor += clip.duration_ms as i64;
    }
    tx.commit().map_err(err)?;
    clips(store, doc)
}
pub fn set_sound_gain(
    store: &mut Store,
    doc: &str,
    id: &str,
    gain_percent: i64,
) -> Result<Vec<Clip>> {
    if !(0..=100).contains(&gain_percent) {
        return Err("Lautstärke muss zwischen 0 und 100 Prozent liegen".into());
    }
    let changed = store.db.execute(
        "UPDATE timeline_clips SET gain_percent=?1 WHERE id=?2 AND document_id=?3 AND kind='sound'",
        params![gain_percent, id, doc],
    ).map_err(err)?;
    if changed != 1 {
        return Err("Soundclip fehlt oder ist eine Sprachaufnahme".into());
    }
    clips(store, doc)
}
pub fn copy_clip(store: &mut Store, doc: &str, id: &str) -> Result<Vec<Clip>> {
    let items = clips(store, doc)?;
    let clip = items
        .iter()
        .find(|item| item.id == id)
        .ok_or("Timeline-Clip fehlt")?;
    if clip.kind != "sound" {
        return Err("Nur Soundschnipsel können kopiert werden".into());
    }
    let start = clip.start_ms as i64 + clip.duration_ms as i64;
    if start + clip.duration_ms as i64 > MAX_MS {
        return Err("Kopie überschreitet die achtstündige Timeline".into());
    }
    insert(
        &store.db,
        doc,
        "sound",
        &clip.source_id,
        start,
        clip.gain_percent as i64,
    )?;
    clips(store, doc)
}
pub fn remove_clip(store: &mut Store, doc: &str, id: &str) -> Result<Vec<Clip>> {
    let items = clips(store, doc)?;
    let clip = items
        .iter()
        .find(|item| item.id == id)
        .ok_or("Timeline-Clip fehlt")?;
    if clip.kind != "sound" {
        return Err("Blockaufnahmen werden in Blatt 04 verwaltet".into());
    }
    store
        .db
        .execute(
            "DELETE FROM timeline_clips WHERE id=?1 AND document_id=?2",
            params![id, doc],
        )
        .map_err(err)?;
    let still_used: bool = store
        .db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM timeline_clips WHERE kind='sound' AND source_id=?1)",
            [&clip.source_id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !still_used {
        audio::delete_snippet(store, &clip.source_id)?;
    }
    clips(store, doc)
}
pub fn upload_sound(store: &mut Store, doc: &str, path: &Path, at_ms: i64) -> Result<Vec<Clip>> {
    if !(0..=MAX_MS).contains(&at_ms) {
        return Err("Position liegt außerhalb der achtstündigen Timeline".into());
    }
    ensure(store, doc)?;
    let source = audio::add_snippet(store, doc, LIBRARY_BLOCK, path, "after")?;
    if at_ms + source.duration_ms as i64 > MAX_MS {
        let _ = audio::delete_snippet(store, &source.id);
        return Err("Sound überschreitet die achtstündige Timeline".into());
    }
    if let Err(error) = insert(&store.db, doc, "sound", &source.id, at_ms, 100) {
        let _ = audio::delete_snippet(store, &source.id);
        return Err(error);
    }
    clips(store, doc)
}

pub fn validate(store: &Store) -> Result<()> {
    let mut block_ids: HashMap<String, HashSet<String>> = HashMap::new();
    let mut stmt = store
        .db
        .prepare("SELECT document_id,kind,source_id,start_ms,gain_percent FROM timeline_clips")
        .map_err(err)?;
    for row in stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        })
        .map_err(err)?
    {
        let (doc, kind, source, start, gain) = row.map_err(err)?;
        if !(0..=MAX_MS).contains(&start) {
            return Err("Ungültige Timeline-Position".into());
        }
        if !(0..=100).contains(&gain) || (kind == "speech" && gain != 100) {
            return Err("Ungültige Lautstärke im Hörbuchschnitt".into());
        }
        let exists: bool = if kind == "sound" {
            store
                .db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM audio_snippets WHERE document_id=?1 AND id=?2)",
                    params![doc, source],
                    |r| r.get(0),
                )
                .map_err(err)?
        } else {
            if !block_ids.contains_key(&doc) {
                let raw: String = store
                    .db
                    .query_row(
                        "SELECT blocks_json FROM block_documents WHERE document_id=?1",
                        [&doc],
                        |r| r.get(0),
                    )
                    .map_err(err)?;
                let parsed: Vec<blocks::Block> = serde_json::from_str(&raw).map_err(err)?;
                block_ids.insert(
                    doc.clone(),
                    parsed.into_iter().map(|block| block.id).collect(),
                );
            }
            block_ids.get(&doc).is_some_and(|ids| ids.contains(&source))
        };
        if !exists {
            return Err("Timeline verweist auf fehlendes Audio oder einen fehlenden Block".into());
        }
    }
    Ok(())
}

pub fn export(store: &mut Store, doc: &str, path: &Path) -> Result<String> {
    let items = clips(store, doc)?;
    let playable: Vec<_> = items
        .into_iter()
        .filter(|item| item.duration_ms > 0 && (item.kind == "sound" || item.take_id.is_some()))
        .collect();
    if playable.is_empty() {
        return Err("Keine aktiven Blockaufnahmen oder Soundschnipsel vorhanden".into());
    }
    let total_ms = playable
        .iter()
        .map(|item| item.start_ms + item.duration_ms + 2)
        .max()
        .unwrap_or(0);
    if total_ms > MAX_MS as u64 {
        return Err("Gesamtexport überschreitet acht Stunden".into());
    }
    let target = crate::archive::target(path, "wav", &store.root)?;
    let mut temp =
        tempfile::NamedTempFile::new_in(target.parent().ok_or("Ungültiger Exportordner")?)
            .map_err(err)?;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let total_frames = total_ms * 48;
    {
        let mut writer = hound::WavWriter::new(&mut temp, spec).map_err(err)?;
        let chunk_size = 48000u64 * 20;
        let mut base = 0u64;
        while base < total_frames {
            let end = (base + chunk_size).min(total_frames);
            let mut mixed = vec![0f64; (end - base) as usize];
            for item in &playable {
                let start = item.start_ms * 48;
                let item_end = (item.start_ms + item.duration_ms + 2) * 48;
                if start >= end || item_end <= base {
                    continue;
                }
                let bytes = if item.kind == "sound" {
                    audio::read_snippet(store, &item.source_id)?
                } else {
                    audio::read(store, item.take_id.as_deref().ok_or("Aufnahme fehlt")?)?
                };
                let mut reader = hound::WavReader::new(Cursor::new(bytes)).map_err(err)?;
                let source = reader.spec();
                if source.bits_per_sample != 16
                    || source.sample_format != hound::SampleFormat::Int
                    || !(1..=2).contains(&source.channels)
                {
                    return Err("Audio hat kein unterstütztes PCM-Format".into());
                }
                let samples = reader
                    .samples::<i16>()
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(err)?;
                let frames = samples.len() / source.channels as usize;
                let actual_end = start + (frames as u64 * 48000 / source.sample_rate as u64);
                let overlap_start = base.max(start);
                let overlap_end = end.min(actual_end);
                let gain = if item.kind == "sound" {
                    item.gain_percent as f64 / 100.0
                } else {
                    1.0
                };
                for frame in overlap_start..overlap_end {
                    let position = (frame - start) as f64 * source.sample_rate as f64 / 48000.0;
                    let first = position.floor() as usize;
                    let sample = |i: usize| -> f64 {
                        let index = i.min(frames.saturating_sub(1)) * source.channels as usize;
                        if source.channels == 2 {
                            (samples[index] as f64 + samples[index + 1] as f64) / 2.0
                        } else {
                            samples[index] as f64
                        }
                    };
                    mixed[(frame - base) as usize] += (sample(first) * (1.0 - position.fract())
                        + sample(first + 1) * position.fract())
                        * gain;
                }
            }
            for value in mixed {
                writer
                    .write_sample(value.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16)
                    .map_err(err)?;
            }
            base = end;
        }
        writer.finalize().map_err(err)?;
    }
    temp.as_file().sync_all().map_err(err)?;
    temp.persist(&target).map_err(err)?;
    Ok(target.to_string_lossy().into_owned())
}
