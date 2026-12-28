use crate::store::{Result, Store};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::fs;
use uuid::Uuid;
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn id() -> String {
    Uuid::new_v4().to_string()
}
fn json<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(error)
}
fn default_pace() -> f64 {
    1.0
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub model: String,
    pub voice_id: String,
    #[serde(default)]
    pub direction: String,
    #[serde(default)]
    pub voice_preset_id: Option<String>,
    #[serde(default = "default_pace")]
    pub pace: f64,
    #[serde(default)]
    pub pause_ms: u32,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceAssignment {
    pub provider: String,
    pub provider_name: String,
    pub model: String,
    pub voice_id: String,
    pub name: String,
    pub age: String,
    pub gender: String,
    pub description: String,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioCue {
    pub at_byte: usize,
    pub tag: String,
    pub provider: String,
    pub character_id: Option<String>,
}
impl VoiceAssignment {
    fn validate(&self) -> Result<()> {
        crate::voice_library::validate_info(
            &self.name,
            &self.age,
            &self.gender,
            &self.description,
        )?;
        if self.provider.trim().is_empty()
            || self.provider.len() > 100
            || self.provider_name.chars().count() > 200
            || self.model.trim().is_empty()
            || self.model.len() > 200
            || self.voice_id.trim().is_empty()
            || self.voice_id.len() > 200
            || self.voice_id.contains('\0')
        {
            return Err("Blockstimme benötigt Anbieter, Modell und Voice-ID".into());
        }
        Ok(())
    }
    pub fn character(&self) -> Character {
        Character {
            id: String::new(),
            name: self.name.clone(),
            provider: self.provider.clone(),
            model: self.model.clone(),
            voice_id: self.voice_id.clone(),
            direction: String::new(),
            voice_preset_id: None,
            pace: 1.0,
            pause_ms: 0,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub id: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub character_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceAssignment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cues: Vec<AudioCue>,
    pub direction: String,
    #[serde(default)]
    pub note: String,
    pub pace: f64,
    pub pause_ms: u32,
    pub review_required: bool,
    #[serde(default)]
    pub excluded: bool,
}
impl Block {
    fn new(length: usize) -> Self {
        Self {
            id: id(),
            start_byte: 0,
            end_byte: length,
            character_id: None,
            voice: None,
            cues: vec![],
            direction: String::new(),
            note: String::new(),
            pace: 1.0,
            pause_ms: 0,
            review_required: false,
            excluded: false,
        }
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockView {
    #[serde(flatten)]
    pub(crate) block: Block,
    pub(crate) text: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub generation: i64,
    pub revision: i64,
    pub current_revision: i64,
    pub stale: bool,
    pub blocks: Vec<BlockView>,
    pub characters: Vec<Character>,
    pub can_undo: bool,
    pub can_redo: bool,
}
struct State {
    revision: i64,
    generation: i64,
    blocks: Vec<Block>,
    undo: Vec<String>,
    redo: Vec<String>,
}
type CharacterDefaults = (String, f64, u32);
#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Edit {
    Split {
        block_id: String,
        start_byte: usize,
        end_byte: usize,
    },
    Paragraphs,
    Merge {
        block_id: String,
        #[serde(default)]
        use_first_settings: bool,
    },
    Configure {
        block_id: String,
        character_id: Option<String>,
        direction: String,
        #[serde(default)]
        note: String,
        pace: f64,
        pause_ms: u32,
        #[serde(default)]
        voice: Option<Box<VoiceAssignment>>,
        #[serde(default)]
        override_voice: bool,
        #[serde(default)]
        cues: Vec<AudioCue>,
        #[serde(default)]
        override_cues: bool,
    },
    SetExcluded {
        block_id: String,
        excluded: bool,
    },
    ConfirmAssignments {
        block_ids: Vec<String>,
    },
    Undo,
    Redo,
    Sync,
    AutoSpeakers,
    SplitSpeakers,
}
fn current(db: &Connection, doc: &str) -> Result<(String, i64)> {
    db.query_row(
        "SELECT working_text,revision FROM documents WHERE id=?1",
        [doc],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .map_err(error)
}
pub(crate) fn text_at(db: &Connection, doc: &str, revision: i64) -> Result<String> {
    let (text, now) = current(db, doc)?;
    if revision == now {
        return Ok(text);
    }
    if revision == 0 {
        let historical = db
            .query_row(
                "SELECT old_text FROM text_operations WHERE document_id=?1 AND revision=1 ORDER BY rowid LIMIT 1",
                [doc],
                |r| r.get(0),
            )
            .optional()
            .map_err(error)?;
        return historical.map(Ok).unwrap_or_else(|| {
            db.query_row(
                "SELECT original_text FROM documents WHERE id=?1",
                [doc],
                |r| r.get(0),
            )
            .map_err(error)
        });
    }
    db.query_row(
        "SELECT new_text FROM text_operations WHERE document_id=?1 AND revision=?2",
        params![doc, revision],
        |r| r.get(0),
    )
    .map_err(error)
}
fn load(db: &Connection, doc: &str) -> Result<State> {
    let raw:(i64,i64,String,String,String)=db.query_row("SELECT base_revision,generation,blocks_json,undo_json,redo_json FROM block_documents WHERE document_id=?1",[doc],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).map_err(error)?;
    Ok(State {
        revision: raw.0,
        generation: raw.1,
        blocks: serde_json::from_str(&raw.2).map_err(error)?,
        undo: serde_json::from_str(&raw.3).map_err(error)?,
        redo: serde_json::from_str(&raw.4).map_err(error)?,
    })
}
fn validate(db: &Connection, text: &str, blocks: &[Block]) -> Result<()> {
    if blocks.is_empty() || blocks.len() > 10000 {
        return Err("Aufteilung muss 1–10.000 Blöcke enthalten".into());
    }
    let mut offset = 0;
    let mut ids = std::collections::HashSet::new();
    for b in blocks {
        if let Some(v) = &b.voice {
            v.validate()?;
        }
        if b.cues.len() > 100
            || b.cues.iter().any(|cue| {
                cue.at_byte < b.start_byte
                    || cue.at_byte > b.end_byte
                    || !text.is_char_boundary(cue.at_byte)
                    || !crate::config::valid_audio_tag(&cue.tag)
                    || cue.provider.len() > 100
            })
        {
            return Err("Ungültige Audio-Markierung im Block".into());
        }
        if !ids.insert(&b.id)
            || b.start_byte != offset
            || b.end_byte < b.start_byte
            || !text.is_char_boundary(b.start_byte)
            || !text.is_char_boundary(b.end_byte)
        {
            return Err("Blockgrenzen sind beschädigt oder verändern die Textreihenfolge".into());
        }
        if !b.pace.is_finite()
            || !(0.5..=2.0).contains(&b.pace)
            || b.pause_ms > 10000
            || b.direction.chars().count() > 500
        {
            return Err("Ungültige Regie-/Tempo-/Pauseneinstellung".into());
        }
        if let Some(character) = &b.character_id {
            let exists: bool = db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM characters WHERE id=?1)",
                    [character],
                    |r| r.get(0),
                )
                .map_err(error)?;
            if !exists {
                return Err("Figur nicht gefunden".into());
            }
        }
        offset = b.end_byte;
    }
    if offset != text.len() {
        return Err("Aufteilung deckt den Text nicht vollständig ab".into());
    }
    Ok(())
}
pub fn workspace(db: &mut Connection, doc: &str) -> Result<Workspace> {
    let (text, revision) = current(db, doc)?;
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM block_documents WHERE document_id=?1)",
            [doc],
            |r| r.get(0),
        )
        .map_err(error)?;
    if !exists {
        db.execute(
            "INSERT INTO block_documents VALUES(?1,?2,0,?3,'[]','[]')",
            params![doc, revision, json(&vec![Block::new(text.len())])?],
        )
        .map_err(error)?;
    }
    let state = load(db, doc)?;
    let base = text_at(db, doc, state.revision)?;
    validate(db, &base, &state.blocks)?;
    let characters = characters(db)?;
    Ok(Workspace {
        generation: state.generation,
        revision: state.revision,
        current_revision: revision,
        stale: revision != state.revision,
        can_undo: !state.undo.is_empty() && revision == state.revision,
        can_redo: !state.redo.is_empty() && revision == state.revision,
        characters,
        blocks: state
            .blocks
            .into_iter()
            .map(|b| BlockView {
                text: base[b.start_byte..b.end_byte].to_string(),
                block: b,
            })
            .collect(),
    })
}

pub fn open_workspace(db: &mut Connection, doc: &str) -> Result<Workspace> {
    let current_workspace = workspace(db, doc)?;
    let state = load(db, doc)?;
    let pristine = state.generation == 0
        && state.undo.is_empty()
        && state.redo.is_empty()
        && state.blocks.len() == 1
        && {
            let block = &state.blocks[0];
            let mut initial = Block::new(block.end_byte);
            initial.id = block.id.clone();
            *block == initial
        };
    let script = crate::figure_script::load(db, doc)?;
    if pristine && !script.stale && !script.blocks.is_empty() && !has_audio(db, doc)? {
        return apply_figure_script(db, doc, script.current_revision);
    }
    Ok(current_workspace)
}

fn has_audio(db: &Connection, doc: &str) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM audio_takes WHERE document_id=?1 UNION ALL SELECT 1 FROM audio_snippets WHERE document_id=?1 UNION ALL SELECT 1 FROM timeline_clips WHERE document_id=?1)",
        [doc],
        |row| row.get(0),
    ).map_err(error)
}

pub fn apply_figure_script(
    db: &mut Connection,
    doc: &str,
    expected_revision: i64,
) -> Result<Workspace> {
    let (text, revision) = current(db, doc)?;
    if revision != expected_revision {
        return Err("Text wurde geändert. Figuren-Skript bitte erneut öffnen.".into());
    }
    let script = crate::figure_script::load(db, doc)?;
    if script.stale || script.blocks.is_empty() {
        return Err("Zuerst ein aktuelles Figuren-Skript in Blatt 02 aktivieren.".into());
    }
    if has_audio(db, doc)? {
        return Err("Für dieses Dokument gibt es bereits Aufnahmen oder Sounds. Die Blockaufteilung wurde nicht ersetzt.".into());
    }
    let characters = characters(db)?;
    let mut positions = Vec::with_capacity(script.blocks.len());
    let mut cursor = 0;
    for item in &script.blocks {
        let relative = text[cursor..].find(&item.text).ok_or(
            "Figuren-Skript passt nicht mehr exakt zum Text. Bitte in Blatt 02 neu erzeugen.",
        )?;
        let start = cursor + relative;
        positions.push(start);
        cursor = start + item.text.len();
    }
    let blocks = script
        .blocks
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let character = characters.iter().find(|character| {
                character.name.to_lowercase()
                    == item.speaker.trim_end_matches('?').trim().to_lowercase()
            });
            let character_id = character.map(|character| character.id.clone());
            Block {
                id: id(),
                start_byte: if index == 0 { 0 } else { positions[index] },
                end_byte: positions.get(index + 1).copied().unwrap_or(text.len()),
                character_id: character_id.clone(),
                voice: None,
                cues: vec![],
                direction: String::new(),
                note: String::new(),
                pace: character.map(|character| character.pace).unwrap_or(1.0),
                pause_ms: character.map(|character| character.pause_ms).unwrap_or(0),
                review_required: character_id.is_none(),
                excluded: item.skip,
            }
        })
        .collect::<Vec<_>>();
    validate(db, &text, &blocks)?;
    let tx = db.transaction().map_err(error)?;
    tx.execute("DELETE FROM block_operations WHERE document_id=?1", [doc])
        .map_err(error)?;
    tx.execute(
        "INSERT INTO block_documents(document_id,base_revision,generation,blocks_json,undo_json,redo_json) VALUES(?1,?2,0,?3,'[]','[]') ON CONFLICT(document_id) DO UPDATE SET base_revision=excluded.base_revision,generation=0,blocks_json=excluded.blocks_json,undo_json='[]',redo_json='[]'",
        params![doc, revision, json(&blocks)?],
    )
    .map_err(error)?;
    tx.execute("UPDATE projects SET updated_at=CURRENT_TIMESTAMP", [])
        .map_err(error)?;
    tx.commit().map_err(error)?;
    workspace(db, doc)
}

pub fn characters(db: &Connection) -> Result<Vec<Character>> {
    let mut stmt = db
        .prepare(
            "SELECT id,name,provider,model,voice_id,direction,voice_preset_id,pace,pause_ms FROM characters ORDER BY name COLLATE NOCASE",
        )
        .map_err(error)?;
    stmt.query_map([], |r| {
        Ok(Character {
            id: r.get(0)?,
            name: r.get(1)?,
            provider: r.get(2)?,
            model: r.get(3)?,
            voice_id: r.get(4)?,
            direction: r.get(5)?,
            voice_preset_id: r.get(6)?,
            pace: r.get(7)?,
            pause_ms: r.get(8)?,
        })
    })
    .map_err(error)?
    .collect::<std::result::Result<Vec<_>, _>>()
    .map_err(error)
}
pub fn edit_store(
    store: &mut Store,
    doc: &str,
    generation: i64,
    revision: i64,
    operation: Edit,
) -> Result<Workspace> {
    let files = if let Edit::Merge { block_id, .. } = &operation {
        let current = workspace(&mut store.db, doc)?;
        if current.generation != generation || current.current_revision != revision || current.stale
        {
            return Err("Block- oder Textstand geändert. Bitte neu laden.".into());
        }
        let index = current
            .blocks
            .iter()
            .position(|b| &b.block.id == block_id)
            .ok_or("Block nicht gefunden")?;
        let next = current
            .blocks
            .get(index + 1)
            .ok_or("Kein nächster Block vorhanden")?;
        crate::audio::block_file_paths(store, doc, block_id, &next.block.id)?
    } else {
        Vec::new()
    };
    let result = edit(&mut store.db, doc, generation, revision, operation)?;
    let mut failed = Vec::new();
    for file in files {
        if let Err(error) = fs::remove_file(&file) {
            failed.push(format!("{}: {error}", file.display()));
        }
    }
    if !failed.is_empty() {
        return Err(format!(
            "Blöcke wurden verbunden, aber Audiodateien konnten nicht gelöscht werden: {}",
            failed.join("; ")
        ));
    }
    Ok(result)
}
fn split(block: &Block, cuts: &[usize]) -> Vec<Block> {
    let mut last = block.start_byte;
    let mut result = vec![];
    for end in cuts.iter().copied().chain(std::iter::once(block.end_byte)) {
        let mut b = block.clone();
        if !result.is_empty() {
            b.id = id();
        }
        b.start_byte = last;
        b.end_byte = end;
        b.cues.retain(|cue| {
            cue.at_byte >= last
                && (cue.at_byte < end || end == block.end_byte && cue.at_byte == end)
        });
        result.push(b);
        last = end;
    }
    result
}
fn paragraph_cuts(text: &str, block: &Block) -> Vec<usize> {
    let mut offset = block.start_byte;
    let mut seen = false;
    let mut blank = false;
    let mut cuts = vec![];
    for line in text[block.start_byte..block.end_byte].split_inclusive('\n') {
        if line.trim().is_empty() {
            blank = seen;
        } else {
            if seen && blank {
                cuts.push(offset);
            }
            seen = true;
            blank = false;
        }
        offset += line.len();
    }
    cuts
}
pub fn edit(
    db: &mut Connection,
    doc: &str,
    generation: i64,
    revision: i64,
    operation: Edit,
) -> Result<Workspace> {
    let tx = db.transaction().map_err(error)?;
    let (text, now) = current(&tx, doc)?;
    let mut state = load(&tx, doc)?;
    if state.generation != generation || now != revision {
        return Err("Block- oder Textstand geändert. Bitte neu laden.".into());
    }
    let sync = matches!(operation, Edit::Sync);
    let split_all_speakers = matches!(operation, Edit::SplitSpeakers);
    if state.revision != now && !sync {
        return Err("Text geändert. Zuerst Textänderungen in die Blöcke übernehmen.".into());
    }
    let before_revision = state.revision;
    let before = json(&state.blocks)?;
    let kind;
    match operation {
        Edit::Split {
            block_id,
            start_byte,
            end_byte,
        } => {
            let index = state
                .blocks
                .iter()
                .position(|b| b.id == block_id)
                .ok_or("Block nicht gefunden")?;
            let b = &state.blocks[index];
            if start_byte > end_byte
                || start_byte < b.start_byte
                || end_byte > b.end_byte
                || !text.is_char_boundary(start_byte)
                || !text.is_char_boundary(end_byte)
            {
                return Err(
                    "Auswahl muss innerhalb dieses Blocks liegen und gültige Zeichen umfassen"
                        .into(),
                );
            }
            let mut cuts = vec![start_byte, end_byte];
            cuts.sort_unstable();
            cuts.dedup();
            cuts.retain(|p| *p > b.start_byte && *p < b.end_byte);
            if cuts.is_empty() {
                return Err("Cursor im Block platzieren oder eine Passage auswählen.".into());
            }
            let parts = split(b, &cuts);
            state.blocks.splice(index..=index, parts);
            kind = "split";
        }
        Edit::Paragraphs => {
            state.blocks = state
                .blocks
                .iter()
                .flat_map(|b| split(b, &paragraph_cuts(&text, b)))
                .collect();
            kind = "paragraphs";
        }
        Edit::AutoSpeakers | Edit::SplitSpeakers => {
            let mut stmt = tx
                .prepare("SELECT id,name,pace,pause_ms FROM characters")
                .map_err(error)?;
            let characters = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, f64>(2)?,
                        row.get::<_, u32>(3)?,
                    ))
                })
                .map_err(error)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(error)?;
            // Script speaker labels are metadata and do not occur in the reading text.
            // Use their saved positions when the user explicitly splits all speakers.
            let script = crate::figure_script::load(&tx, doc)?;
            let mut script_markers: Vec<(usize, Option<CharacterDefaults>)> = Vec::new();
            if split_all_speakers && !script.stale && !script.blocks.is_empty() {
                let mut cursor = 0;
                for item in &script.blocks {
                    let relative = text[cursor..].find(&item.text).ok_or(
                        "Figuren-Skript passt nicht mehr exakt zum Text. Bitte in Blatt 02 neu erzeugen.",
                    )?;
                    let start = cursor + relative;
                    cursor = start + item.text.len();
                    let figure = characters
                        .iter()
                        .find(|(_, name, _, _)| {
                            name.to_lowercase()
                                == item.speaker.trim_end_matches('?').trim().to_lowercase()
                        })
                        .map(|(id, _, pace, pause_ms)| (id.clone(), *pace, *pause_ms));
                    script_markers
                        .push((if script_markers.is_empty() { 0 } else { start }, figure));
                }
            }
            let mut blocks = Vec::new();
            for block in &state.blocks {
                if (!split_all_speakers && block.character_id.is_some())
                    || block.voice.is_some()
                    || (block.review_required && script_markers.is_empty())
                    || !block.cues.is_empty()
                    || !block.direction.is_empty()
                    || !block.note.is_empty()
                    || block.pace != 1.0
                    || block.pause_ms != 0
                    || block.excluded
                {
                    blocks.push(block.clone());
                    continue;
                }
                let audio:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM audio_takes WHERE document_id=?1 AND block_id=?2 UNION ALL SELECT 1 FROM audio_snippets WHERE document_id=?1 AND block_id=?2)",params![doc,block.id],|row|row.get(0)).map_err(error)?;
                if audio {
                    blocks.push(block.clone());
                    continue;
                }
                let source = &text[block.start_byte..block.end_byte];
                let mut offset = block.start_byte;
                let mut markers: Vec<(usize, Option<CharacterDefaults>)> = Vec::new();
                if !script_markers.is_empty() {
                    if let Some((_, figure)) = script_markers
                        .iter()
                        .rev()
                        .find(|(at, _)| *at <= block.start_byte)
                    {
                        markers.push((block.start_byte, figure.clone()));
                    }
                    markers.extend(
                        script_markers
                            .iter()
                            .filter(|(at, _)| *at > block.start_byte && *at < block.end_byte)
                            .cloned(),
                    );
                } else {
                    for line in source.split_inclusive('\n') {
                        let trimmed = line.trim_start_matches([' ', '\t']);
                        let name = trimmed
                            .strip_prefix('[')
                            .and_then(|rest| rest.split_once(']').map(|(name, _)| name))
                            .or_else(|| trimmed.split_once(':').map(|(name, _)| name));
                        if let Some(name) = name.map(str::trim).filter(|name| {
                            !name.is_empty()
                                && name.chars().count() <= 80
                                && name.chars().next().is_some_and(char::is_uppercase)
                                && name.chars().all(|c| {
                                    c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’')
                                })
                        }) {
                            let figure = characters
                                .iter()
                                .find(|(_, candidate, _, _)| {
                                    candidate.to_lowercase() == name.to_lowercase()
                                })
                                .map(|(id, _, pace, pause_ms)| (id.clone(), *pace, *pause_ms));
                            markers.push((offset, figure));
                        }
                        offset += line.len();
                    }
                }
                if markers.is_empty()
                    || (!split_all_speakers && !markers.iter().any(|(_, id)| id.is_some()))
                {
                    blocks.push(block.clone());
                    continue;
                }
                let cuts = markers
                    .iter()
                    .map(|(at, _)| *at)
                    .filter(|at| *at > block.start_byte && *at < block.end_byte)
                    .collect::<Vec<_>>();
                for mut part in split(block, &cuts) {
                    let assigned = markers
                        .iter()
                        .rev()
                        .find(|(at, _)| *at <= part.start_byte)
                        .and_then(|(_, character)| character.clone());
                    if let Some((id, pace, pause_ms)) = assigned {
                        part.character_id = Some(id);
                        part.pace = pace;
                        part.pause_ms = pause_ms;
                        if !script_markers.is_empty() {
                            part.review_required = false;
                        }
                    } else if !script_markers.is_empty() {
                        part.character_id = None;
                        part.review_required = true;
                    }
                    blocks.push(part);
                }
            }
            state.blocks = blocks;
            kind = if split_all_speakers {
                "split_speakers"
            } else {
                "auto_speakers"
            };
        }
        Edit::Merge {
            block_id,
            use_first_settings,
        } => {
            let _ = use_first_settings;
            let index = state
                .blocks
                .iter()
                .position(|b| b.id == block_id)
                .ok_or("Block nicht gefunden")?;
            let next = state
                .blocks
                .get(index + 1)
                .ok_or("Kein nächster Block vorhanden")?
                .clone();
            let note = match (state.blocks[index].note.trim(), next.note.trim()) {
                ("", second) => second.to_string(),
                (first, "") => first.to_string(),
                (first, second) => format!("{first}\n\n{second}"),
            };
            if note.chars().count() > 5000 {
                return Err(
                    "Blockinfos sind zusammen zu lang. Bitte vor dem Verbinden kürzen.".into(),
                );
            }
            tx.execute("DELETE FROM timeline_clips WHERE document_id=?1 AND ((kind='speech' AND source_id IN (?2,?3)) OR (kind='sound' AND source_id IN (SELECT id FROM audio_snippets WHERE document_id=?1 AND block_id IN (?2,?3))))",params![doc,block_id,next.id]).map_err(error)?;
            tx.execute(
                "DELETE FROM active_audio WHERE document_id=?1 AND block_id IN (?2,?3)",
                params![doc, block_id, next.id],
            )
            .map_err(error)?;
            tx.execute("DELETE FROM audio_originals WHERE take_id IN (SELECT id FROM audio_takes WHERE document_id=?1 AND block_id IN (?2,?3))",params![doc,block_id,next.id]).map_err(error)?;
            tx.execute(
                "DELETE FROM audio_takes WHERE document_id=?1 AND block_id IN (?2,?3)",
                params![doc, block_id, next.id],
            )
            .map_err(error)?;
            tx.execute(
                "DELETE FROM audio_snippets WHERE document_id=?1 AND block_id IN (?2,?3)",
                params![doc, block_id, next.id],
            )
            .map_err(error)?;
            state.blocks[index].end_byte = next.end_byte;
            state.blocks[index].character_id = None;
            state.blocks[index].voice = None;
            state.blocks[index].direction.clear();
            state.blocks[index].pace = 1.0;
            state.blocks[index].pause_ms = 0;
            state.blocks[index].cues.clear();
            state.blocks[index].note = note;
            state.blocks[index].review_required = false;
            state.blocks[index].excluded = state.blocks[index].excluded && next.excluded;
            state.blocks.remove(index + 1);
            kind = "merge";
        }
        Edit::SetExcluded { block_id, excluded } => {
            let block = state
                .blocks
                .iter_mut()
                .find(|block| block.id == block_id)
                .ok_or("Block nicht gefunden")?;
            block.excluded = excluded;
            kind = "set_excluded";
        }
        Edit::ConfirmAssignments { block_ids } => {
            let requested = block_ids
                .into_iter()
                .collect::<std::collections::HashSet<_>>();
            if requested.is_empty() || requested.len() > state.blocks.len() {
                return Err("Zu bestätigende Blöcke fehlen oder sind ungültig".into());
            }
            let mut found = 0;
            for block in &mut state.blocks {
                if requested.contains(&block.id) {
                    if block.character_id.is_none() && block.voice.is_none() {
                        return Err("Ein markierter Block hat noch keine Figur oder Stimme".into());
                    }
                    block.review_required = false;
                    found += 1;
                }
            }
            if found != requested.len() {
                return Err("Mindestens ein markierter Block wurde nicht gefunden".into());
            }
            kind = "confirm_assignments";
        }
        Edit::Configure {
            block_id,
            character_id,
            direction,
            note,
            pace,
            pause_ms,
            voice,
            override_voice,
            cues,
            override_cues,
        } => {
            let b = state
                .blocks
                .iter_mut()
                .find(|b| b.id == block_id)
                .ok_or("Block nicht gefunden")?;
            if override_voice {
                if let Some(v) = &voice {
                    v.validate()?;
                }
                b.voice = voice.map(|v| *v);
            }
            if override_cues {
                b.cues = cues;
            }
            b.character_id = character_id;
            b.direction = direction.trim().into();
            if note.chars().count() > 5000 || note.contains('\0') {
                return Err("Blockinfo ist zu lang oder ungültig".into());
            }
            b.note = note;
            b.pace = pace;
            b.pause_ms = pause_ms;
            b.review_required = false;
            kind = "configure";
        }
        Edit::Undo | Edit::Redo => {
            let redo = matches!(operation, Edit::Redo);
            let source = if redo {
                state.redo.pop()
            } else {
                state.undo.pop()
            }
            .ok_or("Kein Blockschritt vorhanden")?;
            let (old,new,base):(String,String,i64)=tx.query_row("SELECT before_json,after_json,base_revision FROM block_operations WHERE id=?1 AND document_id=?2",params![source,doc],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(error)?;
            if base != now || before != if redo { old.clone() } else { new.clone() } {
                return Err("Blockverlauf passt nicht zur aktuellen Aufteilung".into());
            }
            state.blocks = serde_json::from_str(if redo { &new } else { &old }).map_err(error)?;
            if redo {
                state.undo.push(source);
            } else {
                state.redo.push(source);
            }
            kind = if redo { "redo" } else { "undo" };
        }
        Edit::Sync => {
            if state.revision == now {
                return Err("Text ist bereits aktuell".into());
            }
            let mut old = text_at(&tx, doc, state.revision)?;
            let mut stmt=tx.prepare("SELECT old_text,new_text,revision FROM text_operations WHERE document_id=?1 AND revision>?2 ORDER BY revision").map_err(error)?;
            let rows = stmt
                .query_map(params![doc, state.revision], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                })
                .map_err(error)?;
            for row in rows {
                let (previous, new, next) = row.map_err(error)?;
                if previous != old || next != state.revision + 1 {
                    return Err("Textverlauf nicht eindeutig zuordenbar".into());
                }
                let offsets: Vec<_> = state
                    .blocks
                    .iter()
                    .flat_map(|b| {
                        std::iter::once(b.start_byte)
                            .chain(std::iter::once(b.end_byte))
                            .chain(b.cues.iter().map(|c| c.at_byte))
                    })
                    .collect();
                let mapped = crate::navigation::map_positions(&old, &new, &offsets);
                let mut mapped = mapped.into_iter();
                for b in state.blocks.iter_mut() {
                    b.start_byte = mapped.next().ok_or("Blockposition fehlt")?;
                    b.end_byte = mapped.next().ok_or("Blockposition fehlt")?;
                    for cue in &mut b.cues {
                        cue.at_byte = mapped.next().ok_or("Markierungsposition fehlt")?;
                    }
                    b.review_required = true;
                }
                if let Some(first) = state.blocks.first_mut() {
                    first.start_byte = 0;
                }
                if let Some(last) = state.blocks.last_mut() {
                    last.end_byte = new.len();
                }
                for block in &mut state.blocks {
                    for cue in &mut block.cues {
                        cue.at_byte = cue.at_byte.clamp(block.start_byte, block.end_byte);
                    }
                }
                old = new;
                state.revision = next;
            }
            state.undo.clear();
            state.redo.clear();
            kind = "sync";
        }
    }
    validate(&tx, &text, &state.blocks)?;
    let after = json(&state.blocks)?;
    if before == after && !sync {
        tx.commit().map_err(error)?;
        return workspace(db, doc);
    }
    state.generation += 1;
    let op = id();
    tx.execute("INSERT INTO block_operations(id,document_id,generation,base_revision,before_revision,kind,before_json,after_json) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![op,doc,state.generation,now,before_revision,kind,before,after]).map_err(error)?;
    if !["undo", "redo", "sync"].contains(&kind) {
        state.undo.push(op);
        state.redo.clear();
    }
    tx.execute("UPDATE block_documents SET base_revision=?1,generation=?2,blocks_json=?3,undo_json=?4,redo_json=?5 WHERE document_id=?6",params![now,state.generation,after,json(&state.undo)?,json(&state.redo)?,doc]).map_err(error)?;
    tx.execute("UPDATE projects SET updated_at=CURRENT_TIMESTAMP", [])
        .map_err(error)?;
    tx.commit().map_err(error)?;
    workspace(db, doc)
}
pub fn save_character(db: &mut Connection, mut character: Character) -> Result<()> {
    character.name = character.name.trim().into();
    character.provider = character.provider.trim().into();
    character.model = character.model.trim().into();
    character.voice_id = character.voice_id.trim().into();
    character.direction = character.direction.trim().into();
    if character
        .voice_preset_id
        .as_ref()
        .is_some_and(|id| Uuid::parse_str(id).is_err())
    {
        return Err("Ungültiges Voice-Profil für Figur".into());
    }
    if character.name.is_empty()
        || character.name.chars().count() > 100
        || character.provider.len() > 100
        || character.model.len() > 200
        || character.voice_id.len() > 200
        || character.direction.chars().count() > 500
        || !character.pace.is_finite()
        || !(0.5..=2.0).contains(&character.pace)
        || character.pause_ms > 10000
    {
        return Err("Name und Stimmenkonfiguration prüfen (Name maximal 100 Zeichen)".into());
    }
    if character.id.is_empty() {
        character.id = id();
    } else {
        let exists: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM characters WHERE id=?1)",
                [&character.id],
                |r| r.get(0),
            )
            .map_err(error)?;
        if !exists {
            return Err("Figur nicht gefunden".into());
        }
    }
    let tx = db.transaction().map_err(error)?;
    tx.execute("INSERT INTO characters(id,name,provider,model,voice_id,direction,voice_preset_id,pace,pause_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT(id) DO UPDATE SET name=excluded.name,provider=excluded.provider,model=excluded.model,voice_id=excluded.voice_id,direction=excluded.direction,voice_preset_id=excluded.voice_preset_id,pace=excluded.pace,pause_ms=excluded.pause_ms",params![character.id,character.name,character.provider,character.model,character.voice_id,character.direction,character.voice_preset_id,character.pace,character.pause_ms]).map_err(error)?;
    tx.execute("UPDATE projects SET updated_at=CURRENT_TIMESTAMP", [])
        .map_err(error)?;
    tx.commit().map_err(error)?;
    Ok(())
}
pub fn validate_archive(db: &Connection) -> Result<()> {
    let mut stmt = db
        .prepare("SELECT document_id FROM block_documents")
        .map_err(error)?;
    let docs = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(error)?;
    for doc in docs {
        let doc = doc.map_err(error)?;
        let state = load(db, &doc)?;
        let mut operations=db.prepare("SELECT generation,before_revision,base_revision,before_json,after_json FROM block_operations WHERE document_id=?1 ORDER BY generation").map_err(error)?;
        let history = operations
            .query_map([&doc], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(error)?;
        let mut generation = 0;
        let mut previous: Option<String> = None;
        for row in history {
            let (next, before_revision, after_revision, before, after) = row.map_err(error)?;
            if next != generation + 1
                || after_revision < before_revision
                || previous.as_ref().is_some_and(|value| value != &before)
            {
                return Err("Blockhistorie ist beschädigt".into());
            }
            validate(
                db,
                &text_at(db, &doc, before_revision)?,
                &serde_json::from_str::<Vec<Block>>(&before).map_err(error)?,
            )?;
            validate(
                db,
                &text_at(db, &doc, after_revision)?,
                &serde_json::from_str::<Vec<Block>>(&after).map_err(error)?,
            )?;
            generation = next;
            previous = Some(after);
        }
        if generation != state.generation
            || previous
                .is_some_and(|value| json(&state.blocks).is_ok_and(|current| value != current))
        {
            return Err("Blockzustand passt nicht zur Historie".into());
        }

        let text = text_at(db, &doc, state.revision)?;
        validate(db, &text, &state.blocks)?;
        for op in state.undo.iter().chain(state.redo.iter()) {
            let raw:Option<(String,String,i64)>=db.query_row("SELECT before_json,after_json,base_revision FROM block_operations WHERE id=?1 AND document_id=?2",params![op,doc],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(error)?;
            let (before, after, revision) = raw.ok_or("Blockverlauf fehlt")?;
            let text = text_at(db, &doc, revision)?;
            validate(
                db,
                &text,
                &serde_json::from_str::<Vec<Block>>(&before).map_err(error)?,
            )?;
            validate(
                db,
                &text,
                &serde_json::from_str::<Vec<Block>>(&after).map_err(error)?,
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    fn setup(text: &str) -> (tempfile::TempDir, Store, String) {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::create(&temp.path().join("book"), "Blöcke").unwrap();
        let doc = store.import_bytes("Text", text.as_bytes()).unwrap();
        workspace(&mut store.db, &doc).unwrap();
        (temp, store, doc)
    }
    fn apply(store: &mut Store, doc: &str, op: Edit) -> Workspace {
        let w = workspace(&mut store.db, doc).unwrap();
        edit(&mut store.db, doc, w.generation, w.current_revision, op).unwrap()
    }
    fn joined(w: &Workspace) -> String {
        w.blocks.iter().map(|b| b.text.as_str()).collect()
    }
    #[test]
    fn opening_blocks_imports_current_script_into_untouched_layout() {
        let (_dir, mut store, doc) = setup("Hallo.\n\nAntwort.");
        save_character(
            &mut store.db,
            Character {
                id: String::new(),
                name: "Anna".into(),
                provider: String::new(),
                model: String::new(),
                voice_id: String::new(),
                direction: String::new(),
                voice_preset_id: None,
                pace: 1.0,
                pause_ms: 0,
            },
        )
        .unwrap();
        crate::figure_script::save(
            &store.db,
            &doc,
            0,
            vec![
                crate::figure_script::ScriptBlock {
                    id: "1".into(),
                    speaker: "Anna".into(),
                    text: "Hallo.".into(),
                    confidence: "certain".into(),
                    skip: false,
                },
                crate::figure_script::ScriptBlock {
                    id: "2".into(),
                    speaker: "?".into(),
                    text: "Antwort.".into(),
                    confidence: "open".into(),
                    skip: false,
                },
            ],
        )
        .unwrap();
        crate::figure_script::select_view(&store.db, &doc, "text").unwrap();
        let result = open_workspace(&mut store.db, &doc).unwrap();
        assert_eq!(result.blocks.len(), 2);
        assert!(result.blocks[0].block.character_id.is_some());
        assert!(result.blocks[1].block.review_required);
        assert_eq!(joined(&result), "Hallo.\n\nAntwort.");
    }
    #[test]
    fn opening_blocks_preserves_an_edited_layout() {
        let (_dir, mut store, doc) = setup("Hallo.\n\nAntwort.");
        let before = apply(&mut store, &doc, Edit::Paragraphs);
        let ids = before
            .blocks
            .iter()
            .map(|b| b.block.id.clone())
            .collect::<Vec<_>>();
        crate::figure_script::save(
            &store.db,
            &doc,
            0,
            vec![crate::figure_script::ScriptBlock {
                id: "1".into(),
                speaker: "?".into(),
                text: "Hallo.".into(),
                confidence: "open".into(),
                skip: false,
            }],
        )
        .unwrap();
        let result = open_workspace(&mut store.db, &doc).unwrap();
        assert_eq!(
            result
                .blocks
                .iter()
                .map(|b| b.block.id.clone())
                .collect::<Vec<_>>(),
            ids
        );
    }
    #[test]
    fn splitting_existing_blocks_uses_saved_script_speakers_without_text_labels() {
        let (_dir, mut store, doc) = setup("Erzählt. „Hallo.“ Antwort.\n\nMehr Text.");
        save_character(
            &mut store.db,
            Character {
                id: String::new(),
                name: "Anna".into(),
                provider: String::new(),
                model: String::new(),
                voice_id: String::new(),
                direction: String::new(),
                voice_preset_id: None,
                pace: 1.0,
                pause_ms: 0,
            },
        )
        .unwrap();
        apply(&mut store, &doc, Edit::Paragraphs);
        crate::figure_script::save(
            &store.db,
            &doc,
            0,
            vec![
                crate::figure_script::ScriptBlock {
                    id: "1".into(),
                    speaker: "?".into(),
                    text: "Erzählt.".into(),
                    confidence: "open".into(),
                    skip: false,
                },
                crate::figure_script::ScriptBlock {
                    id: "2".into(),
                    speaker: "Anna".into(),
                    text: "„Hallo.“".into(),
                    confidence: "certain".into(),
                    skip: false,
                },
                crate::figure_script::ScriptBlock {
                    id: "3".into(),
                    speaker: "?".into(),
                    text: "Antwort.".into(),
                    confidence: "open".into(),
                    skip: false,
                },
                crate::figure_script::ScriptBlock {
                    id: "4".into(),
                    speaker: "Anna".into(),
                    text: "Mehr Text.".into(),
                    confidence: "certain".into(),
                    skip: false,
                },
            ],
        )
        .unwrap();
        let result = apply(&mut store, &doc, Edit::SplitSpeakers);
        assert_eq!(result.blocks.len(), 4);
        assert_eq!(joined(&result), "Erzählt. „Hallo.“ Antwort.\n\nMehr Text.");
        assert!(result.blocks[0].block.review_required);
        assert!(result.blocks[1].block.character_id.is_some());
        assert!(result.blocks[2].block.review_required);
        assert!(result.blocks[3].block.character_id.is_some());
        store.validate_archive().unwrap();
    }
    #[test]
    fn figures_remain_available_when_old_block_boundaries_are_stale() {
        let (_dir, mut store, doc) = setup("Ein längerer Ausgangstext");
        save_character(
            &mut store.db,
            Character {
                id: String::new(),
                name: "Erzähler".into(),
                provider: String::new(),
                model: String::new(),
                voice_id: String::new(),
                direction: String::new(),
                voice_preset_id: None,
                pace: 1.0,
                pause_ms: 0,
            },
        )
        .unwrap();
        store
            .db
            .execute(
                "UPDATE documents SET original_text='Kurz',working_text='Kurz',revision=1 WHERE id=?1",
                [&doc],
            )
            .unwrap();

        assert!(workspace(&mut store.db, &doc).is_err());
        assert_eq!(characters(&store.db).unwrap()[0].name, "Erzähler");
    }
    #[test]
    fn activated_figure_script_becomes_the_block_layout_with_character_assignments() {
        let (_dir, mut store, doc) = setup("Erster Teil.\n\nZweiter Teil.");
        for name in ["Erzähler", "Diana"] {
            save_character(
                &mut store.db,
                Character {
                    id: String::new(),
                    name: name.into(),
                    provider: String::new(),
                    model: String::new(),
                    voice_id: String::new(),
                    direction: String::new(),
                    voice_preset_id: None,
                    pace: if name == "Diana" { 0.9 } else { 1.0 },
                    pause_ms: if name == "Diana" { 700 } else { 0 },
                },
            )
            .unwrap();
        }
        crate::figure_script::save(
            &store.db,
            &doc,
            0,
            vec![
                crate::figure_script::ScriptBlock {
                    id: "script-0".into(),
                    speaker: "Erzähler".into(),
                    text: "Erster Teil.".into(),
                    confidence: "certain".into(),
                    skip: false,
                },
                crate::figure_script::ScriptBlock {
                    id: "script-1".into(),
                    speaker: "Diana".into(),
                    text: "Zweiter Teil.".into(),
                    confidence: "suggested".into(),
                    skip: false,
                },
            ],
        )
        .unwrap();
        let result = apply_figure_script(&mut store.db, &doc, 0).unwrap();
        assert_eq!(result.blocks.len(), 2);
        assert_eq!(joined(&result), "Erster Teil.\n\nZweiter Teil.");
        assert!(
            result
                .blocks
                .iter()
                .all(|block| block.block.character_id.is_some())
        );
        assert_ne!(
            result.blocks[0].block.character_id,
            result.blocks[1].block.character_id
        );
        assert_eq!(result.blocks[0].block.pace, 1.0);
        assert_eq!(result.blocks[0].block.pause_ms, 0);
        assert_eq!(result.blocks[1].block.pace, 0.9);
        assert_eq!(result.blocks[1].block.pause_ms, 700);
        assert!(!result.blocks[1].block.review_required);
        store.validate_archive().unwrap();
    }
    #[test]
    fn a_new_original_keeps_revision_zero_blocks_loadable_for_explicit_sync() {
        let (_dir, mut store, doc) = setup("Ein längerer Ausgangstext");
        let initial = apply(&mut store, &doc, Edit::Paragraphs);
        store.save(&doc, 0, "Kurz").unwrap();
        store.save_original(&doc, 1, "Kurz").unwrap();

        let stale = workspace(&mut store.db, &doc).unwrap();
        assert!(stale.stale);
        assert_eq!(stale.revision, 0);
        assert_eq!(joined(&stale), "Ein längerer Ausgangstext");
        let synced = edit(
            &mut store.db,
            &doc,
            initial.generation,
            stale.current_revision,
            Edit::Sync,
        )
        .unwrap();
        assert!(!synced.stale);
        assert_eq!(joined(&synced), "Kurz");
    }
    #[test]
    fn auto_speakers_split_known_labels_and_leave_unknown_labels_unassigned() {
        let source = "Vorspann\n[Matt] Hallo.\n[Unbekannt] Wer ist da?\nMatt: Ich bin es.";
        let (_dir, mut store, doc) = setup(source);
        save_character(
            &mut store.db,
            Character {
                id: String::new(),
                name: "Matt".into(),
                provider: "profile:test".into(),
                model: "tts".into(),
                voice_id: "voice".into(),
                direction: String::new(),
                voice_preset_id: None,
                pace: 0.85,
                pause_ms: 600,
            },
        )
        .unwrap();
        let figure = workspace(&mut store.db, &doc).unwrap().characters[0]
            .id
            .clone();
        let result = apply(&mut store, &doc, Edit::AutoSpeakers);
        assert_eq!(joined(&result), source);
        assert_eq!(result.blocks.len(), 4);
        assert!(result.can_undo);
        assert_eq!(result.blocks[0].block.character_id, None);
        assert_eq!(result.blocks[1].block.character_id, Some(figure.clone()));
        assert_eq!(result.blocks[2].block.character_id, None);
        assert_eq!(result.blocks[3].block.character_id, Some(figure));
        assert_eq!(result.blocks[1].block.pace, 0.85);
        assert_eq!(result.blocks[1].block.pause_ms, 600);
        assert_eq!(result.blocks[3].block.pace, 0.85);
        assert_eq!(result.blocks[3].block.pause_ms, 600);
        assert_eq!(
            apply(&mut store, &doc, Edit::AutoSpeakers).generation,
            result.generation
        );
    }
    #[test]
    fn batch_speaker_split_handles_unknown_labels_and_preserves_configured_blocks() {
        let source = "[Mara] Hallo.\n[Matt] Antwort.";
        let (_dir, mut store, doc) = setup(source);
        let result = apply(&mut store, &doc, Edit::SplitSpeakers);
        assert_eq!(joined(&result), source);
        assert_eq!(result.blocks.len(), 2);
        assert!(
            result
                .blocks
                .iter()
                .all(|block| block.block.character_id.is_none())
        );
        let undone = apply(&mut store, &doc, Edit::Undo);
        assert_eq!(undone.blocks.len(), 1);
        let configured = apply(
            &mut store,
            &doc,
            Edit::Configure {
                block_id: undone.blocks[0].block.id.clone(),
                character_id: None,
                direction: "ruhig".into(),
                note: String::new(),
                pace: 1.0,
                pause_ms: 0,
                voice: None,
                override_voice: false,
                cues: vec![],
                override_cues: false,
            },
        );
        let unchanged = apply(&mut store, &doc, Edit::SplitSpeakers);
        assert_eq!(unchanged.generation, configured.generation);
        assert_eq!(unchanged.blocks.len(), 1);
        assert_eq!(unchanged.blocks[0].block.direction, "ruhig");

        let (_dir, mut store, doc) = setup(source);
        for name in ["Mara", "Matt"] {
            save_character(
                &mut store.db,
                Character {
                    id: String::new(),
                    name: name.into(),
                    provider: "profile:test".into(),
                    model: "tts".into(),
                    voice_id: "v".into(),
                    direction: String::new(),
                    voice_preset_id: None,
                    pace: 1.0,
                    pause_ms: 0,
                },
            )
            .unwrap();
        }
        let before = workspace(&mut store.db, &doc).unwrap();
        let mara = before
            .characters
            .iter()
            .find(|c| c.name == "Mara")
            .unwrap()
            .id
            .clone();
        let matt = before
            .characters
            .iter()
            .find(|c| c.name == "Matt")
            .unwrap()
            .id
            .clone();
        apply(
            &mut store,
            &doc,
            Edit::Configure {
                block_id: before.blocks[0].block.id.clone(),
                character_id: Some(mara.clone()),
                direction: String::new(),
                note: String::new(),
                pace: 1.0,
                pause_ms: 0,
                voice: None,
                override_voice: false,
                cues: vec![],
                override_cues: false,
            },
        );
        let result = apply(&mut store, &doc, Edit::SplitSpeakers);
        assert_eq!(result.blocks.len(), 2);
        assert_eq!(result.blocks[0].block.character_id, Some(mara));
        assert_eq!(result.blocks[1].block.character_id, Some(matt));
    }
    #[test]
    fn invalid_voice_assignment_rolls_back_the_entire_configuration() {
        let (_dir, mut store, doc) = setup("Original");
        let w = workspace(&mut store.db, &doc).unwrap();
        let block = w.blocks[0].block.id.clone();
        let invalid = VoiceAssignment {
            provider: "profile:studio".into(),
            provider_name: "Studio".into(),
            model: "tts-1".into(),
            voice_id: "nova".into(),
            name: "Erika".into(),
            age: "invented".into(),
            gender: "female".into(),
            description: String::new(),
        };
        assert!(
            edit(
                &mut store.db,
                &doc,
                w.generation,
                w.current_revision,
                Edit::Configure {
                    block_id: block,
                    character_id: None,
                    direction: "Nicht speichern".into(),
                    note: String::new(),
                    pace: 1.,
                    pause_ms: 0,
                    voice: Some(Box::new(invalid)),
                    override_voice: true,
                    cues: vec![],
                    override_cues: false
                }
            )
            .is_err()
        );
        let after = workspace(&mut store.db, &doc).unwrap();
        assert_eq!(after.generation, w.generation);
        assert!(after.blocks[0].block.voice.is_none());
        assert!(after.blocks[0].block.direction.is_empty());
        assert!(!after.can_undo);
    }
    #[test]
    fn independent_voice_snapshots_split_undo_restart_and_transport_without_changing_figures() {
        let (dir, mut store, doc) = setup("Ein Absatz.\n\nNoch ein Absatz.");
        let w = workspace(&mut store.db, &doc).unwrap();
        let block = w.blocks[0].block.id.clone();
        let voice = VoiceAssignment {
            provider: "profile:studio".into(),
            provider_name: "Studio".into(),
            model: "tts-1".into(),
            voice_id: "nova".into(),
            name: "Erika".into(),
            age: "senior".into(),
            gender: "female".into(),
            description: "Warme Stimme".into(),
        };
        let w = apply(
            &mut store,
            &doc,
            Edit::Configure {
                block_id: block,
                character_id: None,
                direction: String::new(),
                note: String::new(),
                pace: 1.,
                pause_ms: 0,
                voice: Some(Box::new(voice.clone())),
                override_voice: true,
                cues: vec![],
                override_cues: false,
            },
        );
        assert!(w.characters.is_empty());
        let w = apply(&mut store, &doc, Edit::Paragraphs);
        assert_eq!(w.blocks.len(), 2);
        assert!(
            w.blocks
                .iter()
                .all(|b| b.block.voice.as_ref() == Some(&voice))
        );
        let mut other = voice.clone();
        other.voice_id = "coral".into();
        other.name = "Alex".into();
        let second = w.blocks[1].block.id.clone();
        let w = apply(
            &mut store,
            &doc,
            Edit::Configure {
                block_id: second,
                character_id: None,
                direction: String::new(),
                note: String::new(),
                pace: 1.,
                pause_ms: 0,
                voice: Some(Box::new(other)),
                override_voice: true,
                cues: vec![],
                override_cues: false,
            },
        );
        assert_eq!(w.blocks[0].block.voice.as_ref(), Some(&voice));
        let root = store.root.clone();
        drop(store);
        let mut store = Store::open(&root).unwrap();
        let w = apply(&mut store, &doc, Edit::Undo);
        assert_eq!(w.blocks[1].block.voice.as_ref(), Some(&voice));
        let settings = crate::config::Settings {
            tts_profiles: vec![crate::config::TtsProfile {
                id: "studio".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(
            crate::audio::block_input(&mut store, &doc, &w.blocks[0].block.id, &settings)
                .unwrap()
                .voice_id,
            "nova"
        );
        let path = dir.path().join("voices.zip");
        crate::archive::project(&store, &path).unwrap();
        let mut imported = crate::archive::import(&path, &dir.path().join("copies")).unwrap();
        let copied = workspace(&mut imported.db, &doc).unwrap();
        assert_eq!(copied.blocks[0].block.voice.as_ref(), Some(&voice));
        assert!(copied.can_redo);
        validate_archive(&imported.db).unwrap();
        let original = store.project().unwrap().documents[0].original_text.clone();
        assert_eq!(original, "Ein Absatz.\n\nNoch ein Absatz.");
    }
    #[test]
    fn cues_are_cleared_by_merge_and_restored_by_block_undo() {
        let (dir, mut store, doc) = setup("Hallo 👋 Welt.");
        let w = workspace(&mut store.db, &doc).unwrap();
        let id = w.blocks[0].block.id.clone();
        let cue = AudioCue {
            at_byte: "Hallo ".len(),
            tag: "[laughs]".into(),
            provider: "profile:eleven".into(),
            character_id: None,
        };
        let w = apply(
            &mut store,
            &doc,
            Edit::Configure {
                block_id: id.clone(),
                character_id: None,
                direction: String::new(),
                note: String::new(),
                pace: 1.,
                pause_ms: 0,
                voice: None,
                override_voice: false,
                cues: vec![cue.clone()],
                override_cues: true,
            },
        );
        let w = edit(
            &mut store.db,
            &doc,
            w.generation,
            w.current_revision,
            Edit::Split {
                block_id: id.clone(),
                start_byte: "Hallo ".len(),
                end_byte: "Hallo ".len(),
            },
        )
        .unwrap();
        assert_eq!(w.blocks.len(), 2);
        assert!(w.blocks[0].block.cues.is_empty());
        assert_eq!(
            w.blocks[1].block.cues.as_slice(),
            std::slice::from_ref(&cue)
        );
        let w = apply(
            &mut store,
            &doc,
            Edit::Merge {
                block_id: id,
                use_first_settings: true,
            },
        );
        assert!(w.blocks[0].block.cues.is_empty());
        let w = apply(&mut store, &doc, Edit::Undo);
        assert_eq!(
            w.blocks[1].block.cues.as_slice(),
            std::slice::from_ref(&cue)
        );
        let root = store.root.clone();
        drop(store);
        let mut reopened = Store::open(&root).unwrap();
        let w = workspace(&mut reopened.db, &doc).unwrap();
        assert_eq!(
            w.blocks[1].block.cues.as_slice(),
            std::slice::from_ref(&cue)
        );
        let path = dir.path().join("cues.zip");
        crate::archive::project(&reopened, &path).unwrap();
        let mut copy = crate::archive::import(&path, &dir.path().join("copies")).unwrap();
        assert_eq!(
            workspace(&mut copy.db, &doc).unwrap().blocks[1].block.cues,
            [cue]
        );
    }
    #[test]
    fn merge_removes_both_blocks_audio_files_and_assignments_but_keeps_project_figures() {
        let (dir, mut store, doc) = setup("eins zwei");
        for name in ["Erzähler", "Gast"] {
            save_character(
                &mut store.db,
                Character {
                    id: String::new(),
                    name: name.into(),
                    provider: "OpenAI".into(),
                    model: "gpt-4o-mini-tts".into(),
                    voice_id: "nova".into(),
                    direction: String::new(),
                    voice_preset_id: None,
                    pace: 1.0,
                    pause_ms: 0,
                },
            )
            .unwrap();
        }
        let start = workspace(&mut store.db, &doc).unwrap();
        let first = start.blocks[0].block.id.clone();
        let divided = edit(
            &mut store.db,
            &doc,
            start.generation,
            start.current_revision,
            Edit::Split {
                block_id: first.clone(),
                start_byte: 5,
                end_byte: 5,
            },
        )
        .unwrap();
        let second = divided.blocks[1].block.id.clone();
        for (block, figure, note) in [
            (&first, &divided.characters[0].id, "Erster Hinweis"),
            (&second, &divided.characters[1].id, "Zweiter Hinweis"),
        ] {
            let current = workspace(&mut store.db, &doc).unwrap();
            edit(
                &mut store.db,
                &doc,
                current.generation,
                current.current_revision,
                Edit::Configure {
                    block_id: block.clone(),
                    character_id: Some(figure.clone()),
                    direction: String::new(),
                    note: note.into(),
                    pace: 1.0,
                    pause_ms: 0,
                    voice: None,
                    override_voice: false,
                    cues: vec![],
                    override_cues: false,
                },
            )
            .unwrap();
        }
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut writer = hound::WavWriter::new(
                &mut cursor,
                hound::WavSpec {
                    channels: 1,
                    sample_rate: 48000,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                },
            )
            .unwrap();
            for _ in 0..4800 {
                writer.write_sample(0i16).unwrap();
            }
            writer.finalize().unwrap();
        }
        let bytes = cursor.into_inner();
        let settings = crate::config::Settings::default();
        let first_input = crate::audio::block_input(&mut store, &doc, &first, &settings).unwrap();
        let second_input = crate::audio::block_input(&mut store, &doc, &second, &settings).unwrap();
        crate::audio::save_rendered(
            &mut store,
            &doc,
            Some(&first),
            &first_input,
            &crate::audio::Rendered {
                wav: bytes.clone(),
                original: bytes.clone(),
                format: "wav".into(),
            },
        )
        .unwrap();
        crate::audio::save(&mut store, &doc, Some(&second), &second_input, &bytes).unwrap();
        let source = dir.path().join("atmo.wav");
        fs::write(&source, &bytes).unwrap();
        crate::audio::add_snippet(&mut store, &doc, &first, &source, "before").unwrap();
        crate::audio::add_snippet(&mut store, &doc, &second, &source, "after").unwrap();
        let files = crate::audio::block_file_paths(&store, &doc, &first, &second).unwrap();
        assert_eq!(files.len(), 5);
        let before = workspace(&mut store.db, &doc).unwrap();
        assert!(
            edit_store(
                &mut store,
                &doc,
                before.generation - 1,
                before.current_revision,
                Edit::Merge {
                    block_id: first.clone(),
                    use_first_settings: false
                }
            )
            .is_err()
        );
        assert!(files.iter().all(|file| file.exists()));
        let merged = edit_store(
            &mut store,
            &doc,
            before.generation,
            before.current_revision,
            Edit::Merge {
                block_id: first.clone(),
                use_first_settings: false,
            },
        )
        .unwrap();
        assert_eq!(merged.blocks.len(), 1);
        assert_eq!(merged.blocks[0].block.character_id, None);
        assert_eq!(merged.blocks[0].block.voice, None);
        assert_eq!(
            merged.blocks[0].block.note,
            "Erster Hinweis\n\nZweiter Hinweis"
        );
        assert_eq!(merged.characters.len(), 2);
        assert!(files.iter().all(|file| !file.exists()));
        assert!(
            crate::audio::list_document(&mut store, &doc, &settings)
                .unwrap()
                .is_empty()
        );
        assert!(crate::audio::snippets(&store, &doc).unwrap().is_empty());
        let restored = edit_store(
            &mut store,
            &doc,
            merged.generation,
            merged.current_revision,
            Edit::Undo,
        )
        .unwrap();
        assert_eq!(restored.blocks.len(), 2);
        assert!(
            restored
                .blocks
                .iter()
                .all(|block| block.block.character_id.is_some())
        );
        assert!(
            crate::audio::list_document(&mut store, &doc, &settings)
                .unwrap()
                .is_empty()
        );
        crate::archive::project(&store, &dir.path().join("merged.zip")).unwrap();
    }
    #[test]
    fn v7_upgrade_preserves_old_block_json_and_creates_one_recoverable_backup() {
        let (_dir, mut store, doc) = setup("Original");
        workspace(&mut store.db, &doc).unwrap();
        let before: String = store
            .db
            .query_row("SELECT blocks_json FROM block_documents", [], |r| r.get(0))
            .unwrap();
        store
            .db
            .execute_batch("UPDATE projects SET schema_version=7; PRAGMA user_version=7;")
            .unwrap();
        let root = store.root.clone();
        drop(store);
        let store = Store::open(&root).unwrap();
        let after: String = store
            .db
            .query_row("SELECT blocks_json FROM block_documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(before, after);
        assert_eq!(
            store
                .db
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            crate::store::SCHEMA
        );
        drop(store);
        Store::open(&root).unwrap();
        assert_eq!(std::fs::read_dir(root.join("backups")).unwrap().count(), 1);
    }
    #[test]
    fn unicode_selection_splits_three_blocks_inherits_voice_and_merges_with_undo_after_restart() {
        let text = "Anfang 😀 Mitte\r\n\r\nÄ Ende";
        let (_temp, mut store, doc) = setup(text);
        save_character(
            &mut store.db,
            Character {
                id: String::new(),
                name: "Erzähler".into(),
                provider: "OpenAI".into(),
                model: "gpt-4o-mini-tts".into(),
                voice_id: "coral".into(),
                direction: String::new(),
                voice_preset_id: None,
                pace: 1.0,
                pause_ms: 0,
            },
        )
        .unwrap();
        let w = workspace(&mut store.db, &doc).unwrap();
        let character = w.characters[0].id.clone();
        let block = w.blocks[0].block.id.clone();
        apply(
            &mut store,
            &doc,
            Edit::Configure {
                block_id: block.clone(),
                character_id: Some(character.clone()),
                direction: "ruhig".into(),
                note: String::new(),
                pace: 0.9,
                pause_ms: 300,
                voice: None,
                override_voice: false,
                cues: vec![],
                override_cues: false,
            },
        );
        let w = apply(
            &mut store,
            &doc,
            Edit::Split {
                block_id: block,
                start_byte: 7,
                end_byte: 11,
            },
        );
        assert_eq!(w.blocks.len(), 3);
        assert_eq!(w.blocks[1].text, "😀");
        assert_eq!(joined(&w), text);
        assert!(
            w.blocks
                .iter()
                .all(|b| b.block.character_id.as_ref() == Some(&character) && b.block.pace == 0.9)
        );
        let root = store.root.clone();
        drop(store);
        let mut store = Store::open(&root).unwrap();
        let w = workspace(&mut store.db, &doc).unwrap();
        let first = w.blocks[0].block.id.clone();
        let w = apply(
            &mut store,
            &doc,
            Edit::Merge {
                block_id: first,
                use_first_settings: false,
            },
        );
        assert_eq!(w.blocks.len(), 2);
        let w = apply(&mut store, &doc, Edit::Undo);
        assert_eq!(w.blocks.len(), 3);
        assert_eq!(joined(&w), text);
        let w = apply(&mut store, &doc, Edit::Undo);
        assert_eq!(w.blocks.len(), 1);
        assert_eq!(w.blocks[0].block.character_id.as_ref(), Some(&character));
        let w = apply(&mut store, &doc, Edit::Redo);
        assert_eq!(w.blocks.len(), 3);
        assert_eq!(joined(&w), text);
        assert_eq!(store.project().unwrap().documents[0].revision, 0);
        assert_eq!(store.project().unwrap().documents[0].original_text, text);
        validate_archive(&store.db).unwrap();
    }
    #[test]
    fn merge_accepts_conflicting_settings_and_invalid_edits_are_atomic() {
        let (_temp, mut store, doc) = setup("eins\n\nzwei");
        let w = apply(&mut store, &doc, Edit::Paragraphs);
        assert_eq!(joined(&w), "eins\n\nzwei");
        assert_eq!(w.blocks.len(), 2);
        let second = w.blocks[1].block.id.clone();
        let w = apply(
            &mut store,
            &doc,
            Edit::Configure {
                block_id: second,
                direction: "laut".into(),
                note: String::new(),
                character_id: None,
                pace: 1.0,
                pause_ms: 0,
                voice: None,
                override_voice: false,
                cues: vec![],
                override_cues: false,
            },
        );
        let first = w.blocks[0].block.id.clone();
        let generation = w.generation;
        assert_eq!(
            workspace(&mut store.db, &doc).unwrap().generation,
            generation
        );
        assert!(edit(&mut store.db, &doc, generation - 1, 0, Edit::Paragraphs).is_err());
        assert!(
            edit(
                &mut store.db,
                &doc,
                generation,
                0,
                Edit::Configure {
                    block_id: first.clone(),
                    direction: String::new(),
                    note: String::new(),
                    character_id: Some("missing".into()),
                    pace: 1.0,
                    pause_ms: 0,
                    voice: None,
                    override_voice: false,
                    cues: vec![],
                    override_cues: false,
                }
            )
            .is_err()
        );
        let w = apply(
            &mut store,
            &doc,
            Edit::Merge {
                block_id: first.clone(),
                use_first_settings: false,
            },
        );
        assert_eq!(w.blocks.len(), 1);
        assert_eq!(w.blocks[0].block.direction, "");
        let w = apply(&mut store, &doc, Edit::Undo);
        assert!(w.can_redo);
        let w = apply(
            &mut store,
            &doc,
            Edit::Configure {
                block_id: first,
                direction: "neu".into(),
                note: String::new(),
                character_id: None,
                pace: 1.0,
                pause_ms: 0,
                voice: None,
                override_voice: false,
                cues: vec![],
                override_cues: false,
            },
        );
        assert!(!w.can_redo);
    }
    #[test]
    fn changed_text_is_stale_until_explicit_sync_retains_assignments_and_handles_deleted_blocks() {
        let (_temp, mut store, doc) = setup("😀 eins\r\n\r\nzwei");
        let w = apply(&mut store, &doc, Edit::Paragraphs);
        let first = w.blocks[0].block.id.clone();
        store.save(&doc, 0, "Neu 😀 eins\r\n\r\nzwei").unwrap();
        let w = workspace(&mut store.db, &doc).unwrap();
        assert!(w.stale);
        assert!(!w.can_undo);
        assert_eq!(joined(&w), "😀 eins\r\n\r\nzwei");
        assert!(
            edit(
                &mut store.db,
                &doc,
                w.generation,
                1,
                Edit::Split {
                    block_id: first,
                    start_byte: 4,
                    end_byte: 4
                }
            )
            .is_err()
        );
        let w = apply(&mut store, &doc, Edit::Sync);
        assert!(!w.stale);
        assert_eq!(joined(&w), "Neu 😀 eins\r\n\r\nzwei");
        assert!(w.blocks.iter().all(|b| b.block.review_required));
        assert!(!w.can_undo);
        store.save(&doc, 1, "").unwrap();
        let w = apply(&mut store, &doc, Edit::Sync);
        assert_eq!(joined(&w), "");
        assert_eq!(w.blocks.len(), 2);
        validate_archive(&store.db).unwrap();
    }
    #[test]
    fn batch_confirmation_clears_existing_review_flag_for_named_blocks() {
        let (_temp, mut store, doc) = setup("Erster Satz.");
        save_character(
            &mut store.db,
            Character {
                id: String::new(),
                name: "Anna".into(),
                provider: "profile:test".into(),
                model: "tts".into(),
                voice_id: "voice".into(),
                direction: String::new(),
                voice_preset_id: None,
                pace: 1.0,
                pause_ms: 0,
            },
        )
        .unwrap();
        let w = workspace(&mut store.db, &doc).unwrap();
        let block_id = w.blocks[0].block.id.clone();
        let character_id = w.characters[0].id.clone();
        apply(
            &mut store,
            &doc,
            Edit::Configure {
                block_id: block_id.clone(),
                character_id: Some(character_id),
                direction: String::new(),
                note: String::new(),
                pace: 1.0,
                pause_ms: 0,
                voice: None,
                override_voice: false,
                cues: vec![],
                override_cues: false,
            },
        );
        store.save(&doc, 0, "Neu: Erster Satz.").unwrap();
        let synced = apply(&mut store, &doc, Edit::Sync);
        assert!(synced.blocks[0].block.review_required);
        let confirmed = apply(
            &mut store,
            &doc,
            Edit::ConfirmAssignments {
                block_ids: vec![block_id],
            },
        );
        assert!(!confirmed.blocks[0].block.review_required);
        assert!(confirmed.can_undo);
    }
    #[test]
    fn thousands_of_paragraphs_roundtrip_and_v4_migration_keeps_sources() {
        let text = (0..2000)
            .map(|i| format!("Absatz {i} 😀\r\n\r\n"))
            .collect::<String>();
        let (_temp, mut store, doc) = setup(&text);
        let w = apply(&mut store, &doc, Edit::Paragraphs);
        assert_eq!(w.blocks.len(), 2000);
        assert_eq!(joined(&w), text);
        let w = apply(&mut store, &doc, Edit::Undo);
        assert_eq!(w.blocks.len(), 1);
        let w = apply(&mut store, &doc, Edit::Redo);
        assert_eq!(joined(&w), text);
        store.save(&doc, 0, &format!("Neu {text}")).unwrap();
        let w = apply(&mut store, &doc, Edit::Sync);
        assert_eq!(w.blocks.len(), 2000);
        assert_eq!(joined(&w), format!("Neu {text}"));
        let root = store.root.clone();
        drop(store);
        let db = Connection::open(root.join("project.sqlite3")).unwrap();
        db.execute_batch("DROP TABLE audio_originals; DROP TABLE audio_takes; DROP TABLE block_documents; DROP TABLE block_operations; DROP TABLE characters; UPDATE projects SET schema_version=4; PRAGMA user_version=4;").unwrap();
        drop(db);
        let mut store = Store::open(&root).unwrap();
        assert_eq!(workspace(&mut store.db, &doc).unwrap().blocks.len(), 1);
        assert_eq!(store.project().unwrap().documents[0].original_text, text);
        assert_eq!(std::fs::read_dir(root.join("backups")).unwrap().count(), 1);
    }
    #[test]
    fn portable_project_keeps_characters_blocks_settings_and_redo() {
        let (temp, mut store, doc) = setup("Hallo\r\n\r\nGrüße 😀");
        save_character(
            &mut store.db,
            Character {
                id: String::new(),
                name: "Anna".into(),
                provider: "ElevenLabs".into(),
                model: "eleven_multilingual_v2".into(),
                voice_id: "local-voice-id".into(),
                direction: String::new(),
                voice_preset_id: None,
                pace: 1.0,
                pause_ms: 0,
            },
        )
        .unwrap();
        let w = workspace(&mut store.db, &doc).unwrap();
        let voice = w.characters[0].id.clone();
        apply(
            &mut store,
            &doc,
            Edit::Configure {
                block_id: w.blocks[0].block.id.clone(),
                character_id: Some(voice.clone()),
                direction: "traurig".into(),
                note: String::new(),
                pace: 0.8,
                pause_ms: 700,
                voice: None,
                override_voice: false,
                cues: vec![],
                override_cues: false,
            },
        );
        apply(&mut store, &doc, Edit::Paragraphs);
        apply(&mut store, &doc, Edit::Undo);
        let archive = temp.path().join("book.zip");
        crate::archive::project(&store, &archive).unwrap();
        let mut imported = crate::archive::import(&archive, &temp.path().join("imports")).unwrap();
        let w = apply(&mut imported, &doc, Edit::Redo);
        assert_eq!(w.blocks.len(), 2);
        assert_eq!(w.characters[0].voice_id, "local-voice-id");
        assert!(
            w.blocks
                .iter()
                .all(|b| b.block.character_id.as_ref() == Some(&voice) && b.block.pause_ms == 700)
        );
        imported
            .db
            .execute("UPDATE block_documents SET blocks_json='[]'", [])
            .unwrap();
        assert!(imported.validate_archive().is_err());
    }
    #[test]
    fn failing_log_write_rolls_back_split_and_invalid_unicode_boundaries() {
        let (_temp, mut store, doc) = setup("😀 Text");
        let w = workspace(&mut store.db, &doc).unwrap();
        let block = w.blocks[0].block.id.clone();
        assert!(
            edit(
                &mut store.db,
                &doc,
                0,
                0,
                Edit::Split {
                    block_id: block.clone(),
                    start_byte: 2,
                    end_byte: 2
                }
            )
            .is_err()
        );
        store.db.execute_batch("CREATE TRIGGER fail_block_operation BEFORE INSERT ON block_operations BEGIN SELECT RAISE(ABORT,'Test failure'); END;").unwrap();
        assert!(
            edit(
                &mut store.db,
                &doc,
                0,
                0,
                Edit::Split {
                    block_id: block,
                    start_byte: 4,
                    end_byte: 4
                }
            )
            .is_err()
        );
        let current = workspace(&mut store.db, &doc).unwrap();
        assert_eq!(current.generation, 0);
        assert_eq!(current.blocks.len(), 1);
        assert!(!current.can_undo);
        assert_eq!(joined(&current), "😀 Text");
    }
}
