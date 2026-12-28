use crate::{
    audio, blocks, config,
    store::{Result, relative_file},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    sync::Mutex,
};
use uuid::Uuid;
static WRITES: Mutex<()> = Mutex::new(());
const MAX_INDEX: u64 = 16 * 1024 * 1024;
pub const DEFAULT_TEXT: &str = "Guten Abend. Der Regen hatte aufgehört, und hinter dem Fenster ging das Licht an. „Bist du bereit?“, fragte Anna leise. Jetzt begann unsere Geschichte.";
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Voice {
    pub profile_id: String,
    pub voice_id: String,
    pub provider_name: String,
    pub name: String,
    pub age: String,
    pub gender: String,
    pub description: String,
    pub available: Option<bool>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preset {
    pub id: String,
    pub profile_id: String,
    pub voice_id: String,
    pub name: String,
    pub age: String,
    pub gender: String,
    pub instruction: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub id: String,
    pub profile_id: String,
    pub voice_id: String,
    pub created_at: String,
    pub duration_ms: u64,
    pub input: audio::Input,
    pub sha256: String,
    pub original_sha256: String,
    pub original_format: String,
    #[serde(default)]
    pub preset_id: Option<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Library {
    pub sample_text: String,
    pub voices: Vec<Voice>,
    pub samples: Vec<Sample>,
    pub presets: Vec<Preset>,
    pub legacy_presets_imported: bool,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            sample_text: DEFAULT_TEXT.into(),
            voices: vec![],
            samples: vec![],
            presets: vec![],
            legacy_presets_imported: false,
        }
    }
}
pub fn validate_info(name: &str, age: &str, gender: &str, description: &str) -> Result<()> {
    if name.chars().count() > 100
        || description.chars().count() > 3000
        || name.contains('\0')
        || description.contains('\0')
        || !(["", "child", "teen", "adult", "senior"].contains(&age)
            || age.strip_suffix(" Jahre").is_some_and(|n| {
                !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit())
            }))
        || !["", "female", "male", "androgynous"].contains(&gender)
    {
        return Err("Stimmenname, Alter, Geschlecht oder Beschreibung prüfen".into());
    }
    Ok(())
}
fn validate_voice(v: &Voice) -> Result<()> {
    validate_info(&v.name, &v.age, &v.gender, &v.description)?;
    if v.profile_id.is_empty()
        || v.profile_id.len() > 100
        || v.voice_id.trim().is_empty()
        || v.voice_id.len() > 200
        || v.voice_id.contains('\0')
        || v.provider_name.chars().count() > 200
    {
        return Err("Anbieterprofil oder Voice-ID ungültig".into());
    }
    Ok(())
}
fn validate_text(text: &str) -> Result<()> {
    if text.trim().is_empty() || text.chars().count() > 1000 || text.contains('\0') {
        return Err("Probetext benötigt 1–1.000 Zeichen".into());
    }
    Ok(())
}
pub fn load(data: &Path) -> Result<Library> {
    let path = data.join("voice-library.json");
    if !path.exists() {
        return Ok(Library::default());
    }
    let path = relative_file(data, "voice-library.json")?;
    let f = fs::File::open(path).map_err(err)?;
    if f.metadata().map_err(err)?.len() > MAX_INDEX {
        return Err("Stimmenbibliothek zu groß".into());
    }
    let mut bytes = Vec::new();
    f.take(MAX_INDEX + 1).read_to_end(&mut bytes).map_err(err)?;
    let lib: Library =
        serde_json::from_slice(&bytes).map_err(|_| "Stimmenbibliothek ist beschädigt")?;
    validate_text(&lib.sample_text)?;
    let mut keys = std::collections::BTreeSet::new();
    for v in &lib.voices {
        validate_voice(v)?;
        if !keys.insert((&v.profile_id, &v.voice_id)) {
            return Err("Doppelte Stimme in Bibliothek".into());
        }
    }
    let mut preset_ids = std::collections::BTreeSet::new();
    for p in &lib.presets {
        validate_preset(p)?;
        if !preset_ids.insert(&p.id) {
            return Err("Doppeltes Voice-Profil".into());
        }
    }
    for sample in &lib.samples {
        sample.input.validate()?;
        validate_text(&sample.input.text)?;
        if sample.input.profile_id.as_deref() != Some(sample.profile_id.as_str())
            || sample.input.voice_id != sample.voice_id
        {
            return Err("Hörprobenherkunft ist inkonsistent".into());
        }
        Uuid::parse_str(&sample.id).map_err(|_| "Ungültige Hörproben-ID")?;
        if !["wav", "pcm", "mp3", "flac"].contains(&sample.original_format.as_str()) {
            return Err("Ungültiges Hörprobenformat".into());
        }
    }
    Ok(lib)
}
fn validate_preset(p: &Preset) -> Result<()> {
    Uuid::parse_str(&p.id).map_err(|_| "Ungültige Voice-Profil-ID")?;
    validate_info(&p.name, &p.age, &p.gender, &p.instruction)?;
    if p.name.chars().count() > 100
        || p.instruction.chars().count() > 500
        || p.age.chars().count() > 80
        || !["", "female", "male", "androgynous"].contains(&p.gender.as_str())
        || [p.name.as_str(), p.age.as_str(), p.instruction.as_str()]
            .iter()
            .any(|v| v.contains('\0'))
    {
        return Err("Voice-Profil enthält ungültige Angaben".into());
    }
    if p.name.trim().is_empty()
        || p.profile_id.trim().is_empty()
        || p.voice_id.trim().is_empty()
        || p.voice_id.len() > 200
        || p.voice_id.contains('\0')
    {
        return Err("Voice-Profil benötigt Name, Anbieter und Stimme".into());
    }
    Ok(())
}
pub fn save_preset(
    data: &Path,
    settings: &config::Settings,
    mut preset: Preset,
) -> Result<Library> {
    config::profile(settings, &preset.profile_id)?;
    if preset.id.is_empty() {
        preset.id = Uuid::new_v4().to_string();
    }
    preset.name = preset.name.trim().into();
    preset.voice_id = preset.voice_id.trim().into();
    validate_preset(&preset)?;
    let _guard = WRITES.lock().map_err(err)?;
    let mut lib = load(data)?;
    if let Some(old) = lib.presets.iter_mut().find(|p| p.id == preset.id) {
        *old = preset;
    } else {
        lib.presets.push(preset);
    }
    write(data, &lib)?;
    Ok(lib)
}
pub fn delete_preset(data: &Path, id: &str) -> Result<Library> {
    Uuid::parse_str(id).map_err(|_| "Ungültige Voice-Profil-ID")?;
    let _guard = WRITES.lock().map_err(err)?;
    let mut lib = load(data)?;
    lib.presets.retain(|p| p.id != id);
    write(data, &lib)?;
    Ok(lib)
}
pub fn import_legacy_presets(data: &Path) -> Result<Library> {
    let _guard = WRITES.lock().map_err(err)?;
    let mut lib = load(data)?;
    if lib.legacy_presets_imported {
        return Ok(lib);
    }
    for voice in lib.voices.clone() {
        if voice.name.trim().is_empty() && voice.description.trim().is_empty() {
            continue;
        }
        if lib.presets.iter().any(|p| {
            p.profile_id == voice.profile_id && p.voice_id == voice.voice_id && p.name == voice.name
        }) {
            continue;
        }
        let id = Uuid::new_v4().to_string();
        let preset = Preset {
            id: id.clone(),
            profile_id: voice.profile_id.clone(),
            voice_id: voice.voice_id.clone(),
            name: if voice.name.trim().is_empty() {
                voice.provider_name.clone()
            } else {
                voice.name.clone()
            },
            age: voice.age.clone(),
            gender: voice.gender.clone(),
            instruction: voice.description.chars().take(500).collect(),
        };
        validate_preset(&preset)?;
        for sample in &mut lib.samples {
            if sample.profile_id == voice.profile_id
                && sample.voice_id == voice.voice_id
                && sample.preset_id.is_none()
            {
                sample.preset_id = Some(id.clone());
            }
        }
        lib.presets.push(preset);
    }
    lib.legacy_presets_imported = true;
    write(data, &lib)?;
    Ok(lib)
}
pub fn preset_input(
    settings: &config::Settings,
    preset: &Preset,
    text: String,
) -> Result<audio::Input> {
    validate_text(&text)?;
    let p = config::profile(settings, &preset.profile_id)?;
    let mut input = audio::Input::voice(
        settings,
        &blocks::Character {
            id: String::new(),
            name: preset.name.clone(),
            provider: format!("profile:{}", preset.profile_id),
            model: p.model,
            voice_id: preset.voice_id.clone(),
            direction: preset.instruction.clone(),
            voice_preset_id: Some(preset.id.clone()),
            pace: 1.0,
            pause_ms: 0,
        },
        text,
    )?;
    input.direction = preset.instruction.clone();
    input.validate()?;
    Ok(input)
}
fn write(data: &Path, lib: &Library) -> Result<()> {
    fs::create_dir_all(data).map_err(err)?;
    let bytes = serde_json::to_vec_pretty(lib).map_err(err)?;
    if bytes.len() as u64 > MAX_INDEX {
        return Err("Stimmenbibliothek zu groß".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(data).map_err(err)?;
    temp.write_all(&bytes)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(err)?;
    temp.persist(data.join("voice-library.json")).map_err(err)?;
    Ok(())
}
pub fn save_voice(data: &Path, settings: &config::Settings, mut voice: Voice) -> Result<Library> {
    config::profile(settings, &voice.profile_id)?;
    if voice.provider_name.is_empty() {
        voice.provider_name = voice.voice_id.clone();
    }
    voice.voice_id = voice.voice_id.trim().into();
    voice.name = voice.name.trim().into();
    validate_voice(&voice)?;
    let _guard = WRITES.lock().map_err(err)?;
    let mut lib = load(data)?;
    if let Some(old) = lib
        .voices
        .iter_mut()
        .find(|v| v.profile_id == voice.profile_id && v.voice_id == voice.voice_id)
    {
        *old = voice;
    } else {
        lib.voices.push(voice);
    }
    write(data, &lib)?;
    Ok(lib)
}
pub fn sync_catalog(
    data: &Path,
    profile: &config::TtsProfile,
    voices: &[audio::Voice],
) -> Result<()> {
    let _guard = WRITES.lock().map_err(err)?;
    let mut lib = load(data)?;
    if profile.adapter == "omnivoice" {
        for old in &mut lib.voices {
            if old.profile_id == profile.id && old.voice_id.starts_with("voice_") {
                old.available = Some(voices.iter().any(|v| v.id == old.voice_id));
            }
        }
    }
    for v in voices {
        if let Some(old) = lib
            .voices
            .iter_mut()
            .find(|old| old.profile_id == profile.id && old.voice_id == v.id)
        {
            old.provider_name = v.name.clone();
            if profile.adapter == "omnivoice" {
                old.available = Some(true);
            }
        } else {
            let voice = Voice {
                profile_id: profile.id.clone(),
                voice_id: v.id.clone(),
                provider_name: v.name.clone(),
                available: if profile.adapter == "omnivoice" {
                    Some(true)
                } else {
                    None
                },
                ..Default::default()
            };
            validate_voice(&voice)?;
            lib.voices.push(voice);
        }
    }
    write(data, &lib)
}
pub fn save_text(data: &Path, text: String) -> Result<Library> {
    validate_text(&text)?;
    let _guard = WRITES.lock().map_err(err)?;
    let mut lib = load(data)?;
    lib.sample_text = text;
    write(data, &lib)?;
    Ok(lib)
}
pub fn input(
    settings: &config::Settings,
    profile_id: &str,
    voice_id: &str,
    text: String,
) -> Result<audio::Input> {
    validate_text(&text)?;
    let p = config::profile(settings, profile_id)?;
    audio::Input::voice(
        settings,
        &blocks::Character {
            id: String::new(),
            name: String::new(),
            provider: format!("profile:{profile_id}"),
            model: p.model,
            voice_id: voice_id.into(),
            direction: String::new(),
            voice_preset_id: None,
            pace: 1.0,
            pause_ms: 0,
        },
        text,
    )
}
pub fn save_sample(
    data: &Path,
    input: &audio::Input,
    rendered: &audio::Rendered,
) -> Result<Library> {
    save_sample_for_preset(data, input, rendered, None)
}
pub fn save_sample_for_preset(
    data: &Path,
    input: &audio::Input,
    rendered: &audio::Rendered,
    preset_id: Option<String>,
) -> Result<Library> {
    input.validate()?;
    validate_text(&input.text)?;
    let profile_id = input.profile_id.clone().ok_or("Anbieterprofil fehlt")?;
    let (_, duration) = audio::wav(&rendered.wav, false, 0)?;
    if !["wav", "pcm", "mp3", "flac"].contains(&rendered.format.as_str()) {
        return Err("Ungültiges Hörprobenformat".into());
    }
    let _guard = WRITES.lock().map_err(err)?;
    let mut lib = load(data)?;
    let id = Uuid::new_v4().to_string();
    fs::create_dir_all(data.join("voice-samples")).map_err(err)?;
    let directory = relative_file(data, "voice-samples")?;
    let wav = directory.join(format!("{id}.wav"));
    let original = directory.join(format!("{id}.source.{}", rendered.format));
    let result = (|| {
        for (path, bytes) in [(&wav, &rendered.wav), (&original, &rendered.original)] {
            let mut f = tempfile::NamedTempFile::new_in(&directory).map_err(err)?;
            f.write_all(bytes)
                .and_then(|_| f.as_file().sync_all())
                .map_err(err)?;
            f.persist_noclobber(path).map_err(err)?;
        }
        if !lib
            .voices
            .iter()
            .any(|v| v.profile_id == profile_id && v.voice_id == input.voice_id)
        {
            lib.voices.push(Voice {
                profile_id: profile_id.clone(),
                voice_id: input.voice_id.clone(),
                provider_name: input.voice_id.clone(),
                ..Default::default()
            });
        }
        lib.samples.push(Sample {
            id,
            profile_id,
            voice_id: input.voice_id.clone(),
            created_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(err)?
                .as_secs()
                .to_string(),
            duration_ms: duration,
            input: input.clone(),
            sha256: format!("{:x}", Sha256::digest(&rendered.wav)),
            original_sha256: format!("{:x}", Sha256::digest(&rendered.original)),
            original_format: rendered.format.clone(),
            preset_id,
        });
        lib.sample_text = input.text.clone();
        write(data, &lib)?;
        Ok(lib)
    })();
    if result.is_err() {
        let _ = fs::remove_file(wav);
        let _ = fs::remove_file(original);
    }
    result
}
pub fn read_sample(data: &Path, id: &str) -> Result<Vec<u8>> {
    Uuid::parse_str(id).map_err(|_| "Ungültige Hörproben-ID")?;
    let lib = load(data)?;
    let sample = lib
        .samples
        .iter()
        .find(|s| s.id == id)
        .ok_or("Hörprobe fehlt")?;
    let path = relative_file(data, &format!("voice-samples/{id}.wav"))?;
    let f = fs::File::open(path).map_err(err)?;
    if f.metadata().map_err(err)?.len() > 100 * 1024 * 1024 {
        return Err("Hörprobe zu groß".into());
    }
    let mut bytes = Vec::new();
    f.take(100 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if format!("{:x}", Sha256::digest(&bytes)) != sample.sha256 {
        return Err("Hörprobe ist beschädigt".into());
    }
    audio::wav(&bytes, false, 0)?;
    Ok(bytes)
}
pub fn delete_sample(data: &Path, id: &str) -> Result<Library> {
    Uuid::parse_str(id).map_err(|_| "Ungültige Hörproben-ID")?;
    let _guard = WRITES.lock().map_err(err)?;
    let mut lib = load(data)?;
    let sample = lib
        .samples
        .iter()
        .find(|s| s.id == id)
        .ok_or("Hörprobe fehlt")?;
    let format = sample.original_format.clone();
    let paths = ["wav".to_string(), format!("source.{format}")]
        .into_iter()
        .map(|suffix| relative_file(data, &format!("voice-samples/{id}.{suffix}")))
        .collect::<Result<Vec<_>>>()?;
    lib.samples.retain(|s| s.id != id);
    write(data, &lib)?;
    for path in paths {
        fs::remove_file(path).map_err(err)?;
    }
    Ok(lib)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings() -> config::Settings {
        config::Settings {
            tts_profiles: ["one", "two"]
                .iter()
                .map(|id| config::TtsProfile {
                    id: (*id).into(),
                    name: format!("Studio {id}"),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }
    fn voice(profile: &str) -> Voice {
        Voice {
            profile_id: profile.into(),
            voice_id: "coral".into(),
            provider_name: "Coral".into(),
            name: "Erika".into(),
            gender: "female".into(),
            age: "senior".into(),
            description: "Warm und ruhig".into(),
            available: None,
        }
    }
    #[test]
    fn removed_omnivoice_voice_stays_in_history_but_is_marked_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let profile = config::TtsProfile {
            id: "remote".into(),
            adapter: "omnivoice".into(),
            ..Default::default()
        };
        let list = vec![audio::Voice {
            id: "voice_old".into(),
            name: "Erika".into(),
            supported_voices: vec![],
        }];
        sync_catalog(dir.path(), &profile, &list).unwrap();
        let mut old = load(dir.path()).unwrap().voices.remove(0);
        old.description = "Warme Stimme".into();
        save_voice(
            dir.path(),
            &config::Settings {
                tts_profiles: vec![profile.clone()],
                ..Default::default()
            },
            old,
        )
        .unwrap();
        sync_catalog(dir.path(), &profile, &[]).unwrap();
        let old = load(dir.path()).unwrap().voices.remove(0);
        assert_eq!(old.available, Some(false));
        assert_eq!(old.description, "Warme Stimme");
        sync_catalog(dir.path(), &profile, &list).unwrap();
        assert_eq!(load(dir.path()).unwrap().voices[0].available, Some(true));
    }
    fn rendered() -> audio::Rendered {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut writer = hound::WavWriter::new(
                &mut cursor,
                hound::WavSpec {
                    channels: 1,
                    sample_rate: 24000,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                },
            )
            .unwrap();
            for _ in 0..240 {
                writer.write_sample(42i16).unwrap();
            }
            writer.finalize().unwrap();
        }
        let bytes = cursor.into_inner();
        audio::Rendered {
            wav: bytes.clone(),
            original: bytes,
            format: "wav".into(),
        }
    }
    #[test]
    fn deleting_one_sample_removes_both_files_without_deleting_the_voice() {
        let dir = tempfile::tempdir().unwrap();
        let settings = settings();
        let preset = save_preset(
            dir.path(),
            &settings,
            Preset {
                profile_id: "one".into(),
                voice_id: "coral".into(),
                name: "Diana".into(),
                ..Default::default()
            },
        )
        .unwrap()
        .presets[0]
            .clone();
        let input = preset_input(&settings, &preset, "Diana sagt hallo.".into()).unwrap();
        let sample =
            save_sample_for_preset(dir.path(), &input, &rendered(), Some(preset.id.clone()))
                .unwrap()
                .samples[0]
                .id
                .clone();
        assert!(
            dir.path()
                .join(format!("voice-samples/{sample}.wav"))
                .exists()
        );
        let next = delete_sample(dir.path(), &sample).unwrap();
        assert!(next.samples.is_empty());
        assert_eq!(next.presets.len(), 1);
        assert!(
            !dir.path()
                .join(format!("voice-samples/{sample}.wav"))
                .exists()
        );
        assert!(
            !dir.path()
                .join(format!("voice-samples/{sample}.source.wav"))
                .exists()
        );
        assert!(delete_sample(dir.path(), &sample).is_err());
    }
    #[test]
    fn prepared_variants_share_a_provider_voice_and_keep_independent_samples() {
        let dir = tempfile::tempdir().unwrap();
        let settings = settings();
        let young = Preset {
            profile_id: "one".into(),
            voice_id: "coral".into(),
            name: "Diana jung".into(),
            age: "22 Jahre".into(),
            gender: "female".into(),
            instruction: "Jung sprechen".into(),
            ..Default::default()
        };
        let first = save_preset(dir.path(), &settings, young).unwrap().presets[0].clone();
        let old = Preset {
            profile_id: "one".into(),
            voice_id: "coral".into(),
            name: "Diana Oma".into(),
            age: "90 Jahre".into(),
            gender: "female".into(),
            instruction: "Alt sprechen".into(),
            ..Default::default()
        };
        let second = save_preset(dir.path(), &settings, old).unwrap().presets[1].clone();
        assert_ne!(first.id, second.id);
        let input = preset_input(&settings, &first, "Diana jung sagt guten Abend.".into()).unwrap();
        assert_eq!(input.direction, "Jung sprechen");
        let lib = save_sample_for_preset(dir.path(), &input, &rendered(), Some(first.id.clone()))
            .unwrap();
        assert_eq!(lib.samples[0].preset_id.as_deref(), Some(first.id.as_str()));
        assert_eq!(load(dir.path()).unwrap().presets.len(), 2);
        delete_preset(dir.path(), &first.id).unwrap();
        let after = load(dir.path()).unwrap();
        assert_eq!(after.presets.len(), 1);
        assert_eq!(after.samples.len(), 1);
    }
    #[test]
    fn legacy_voice_import_runs_once_so_deletion_stays_deleted() {
        let dir = tempfile::tempdir().unwrap();
        save_voice(dir.path(), &settings(), voice("one")).unwrap();
        let imported = import_legacy_presets(dir.path()).unwrap();
        assert_eq!(imported.presets.len(), 1);
        delete_preset(dir.path(), &imported.presets[0].id).unwrap();
        assert!(
            import_legacy_presets(dir.path())
                .unwrap()
                .presets
                .is_empty()
        );
        assert_eq!(load(dir.path()).unwrap().voices.len(), 1);
    }
    #[test]
    fn sample_pipeline_uses_profile_key_and_only_the_short_text() {
        use std::net::TcpListener;
        let dir = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let bytes = rendered().wav;
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut bytes_in = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let n = stream.read(&mut buffer).unwrap();
                if n == 0 {
                    break;
                }
                bytes_in.extend_from_slice(&buffer[..n]);
                if let Some(start) = bytes_in.windows(4).position(|w| w == b"\r\n\r\n") {
                    let header = String::from_utf8_lossy(&bytes_in[..start]).to_lowercase();
                    let length = header
                        .lines()
                        .find_map(|line| {
                            line.strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if bytes_in.len() >= start + 4 + length {
                        break;
                    }
                }
            }
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",bytes.len()).unwrap();
            stream.write_all(&bytes).unwrap();
            String::from_utf8(bytes_in).unwrap()
        });
        let mut settings = settings();
        settings.tts_profiles[0].base_url = base;
        config::save_key(
            dir.path(),
            &settings.tts_profiles[0].base_url,
            "profile:one",
            Some("local-sample-key".into()),
            false,
        )
        .unwrap();
        let input = input(&settings, "one", "nova", "Nur die kurze Hörprobe".into()).unwrap();
        let rendered =
            tauri::async_runtime::block_on(audio::render(dir.path(), &settings, &input)).unwrap();
        let lib = save_sample(dir.path(), &input, &rendered).unwrap();
        let request = server.join().unwrap();
        assert!(request.contains("POST /v1/audio/speech"));
        assert!(
            request
                .to_lowercase()
                .contains("authorization: bearer local-sample-key")
        );
        assert!(request.contains("Nur die kurze Hörprobe"));
        assert!(request.contains("nova"));
        assert_eq!(lib.samples.len(), 1);
        assert!(
            !fs::read_to_string(dir.path().join("voice-library.json"))
                .unwrap()
                .contains("local-sample-key")
        );
    }
    #[test]
    fn descriptions_are_scoped_preserved_after_catalog_reload_and_invalid_edits_are_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let settings = settings();
        save_voice(dir.path(), &settings, voice("one")).unwrap();
        let mut other = voice("two");
        other.name = "Andere Stimme".into();
        save_voice(dir.path(), &settings, other).unwrap();
        sync_catalog(
            dir.path(),
            &settings.tts_profiles[0],
            &[
                audio::Voice {
                    id: "coral".into(),
                    name: "Neue Providerbezeichnung".into(),
                    supported_voices: vec![],
                },
                audio::Voice {
                    id: "nova".into(),
                    name: "Nova".into(),
                    supported_voices: vec![],
                },
            ],
        )
        .unwrap();
        let lib = load(dir.path()).unwrap();
        assert_eq!(lib.voices.len(), 3);
        assert_eq!(lib.voices[0].name, "Erika");
        assert_eq!(lib.voices[0].age, "senior");
        assert_eq!(lib.voices[0].provider_name, "Neue Providerbezeichnung");
        assert_eq!(lib.voices[1].name, "Andere Stimme");
        assert!(lib.voices[2].gender.is_empty());
        let before = fs::read(dir.path().join("voice-library.json")).unwrap();
        let mut invalid = voice("one");
        invalid.gender = "invented".into();
        assert!(save_voice(dir.path(), &settings, invalid).is_err());
        assert_eq!(
            before,
            fs::read(dir.path().join("voice-library.json")).unwrap()
        );
        assert!(save_text(dir.path(), " ".into()).is_err());
    }
    #[test]
    fn provider_samples_survive_restart_metadata_and_model_changes_without_a_project() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = settings();
        let first = input(&settings, "one", "coral", "Erste Hörprobe".into()).unwrap();
        let lib = save_sample(dir.path(), &first, &rendered()).unwrap();
        let id = lib.samples[0].id.clone();
        save_voice(dir.path(), &settings, voice("one")).unwrap();
        settings.tts_profiles[0].model = "tts-1".into();
        let next = input(&settings, "one", "coral", "Zweite Hörprobe".into()).unwrap();
        save_sample(dir.path(), &next, &rendered()).unwrap();
        let lib = load(dir.path()).unwrap();
        assert_eq!(lib.samples.len(), 2);
        assert_eq!(lib.sample_text, "Zweite Hörprobe");
        assert_eq!(lib.samples[0].input.model, "gpt-4o-mini-tts");
        assert_eq!(lib.samples[0].input.text, "Erste Hörprobe");
        assert_eq!(read_sample(dir.path(), &id).unwrap(), rendered().wav);
        assert!(!dir.path().join("project.sqlite3").exists());
        fs::write(
            dir.path().join(format!("voice-samples/{id}.wav")),
            b"damaged",
        )
        .unwrap();
        assert!(read_sample(dir.path(), &id).is_err());
        assert!(read_sample(dir.path(), "../keys").is_err());
    }
    #[test]
    fn concurrent_description_and_text_writes_preserve_all_entries() {
        let dir = tempfile::tempdir().unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| save_voice(dir.path(), &settings(), voice("one")).unwrap());
            scope.spawn(|| save_voice(dir.path(), &settings(), voice("two")).unwrap());
            scope.spawn(|| save_text(dir.path(), "Mein Probetext".into()).unwrap());
        });
        let lib = load(dir.path()).unwrap();
        assert_eq!(lib.voices.len(), 2);
        assert_eq!(lib.sample_text, "Mein Probetext");
    }
    #[test]
    fn failed_or_invalid_audio_creates_no_index_or_sample_and_text_is_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let settings = settings();
        assert!(input(&settings, "one", "coral", "A".repeat(1001)).is_err());
        assert!(input(&settings, "missing", "coral", "Hallo".into()).is_err());
        let input = input(&settings, "one", "coral", "Hallo".into()).unwrap();
        let mut broken = rendered();
        broken.wav = b"broken".to_vec();
        assert!(save_sample(dir.path(), &input, &broken).is_err());
        assert!(!dir.path().join("voice-library.json").exists());
        assert!(!dir.path().join("voice-samples").exists());
    }
    #[cfg(unix)]
    #[test]
    fn sample_directory_symlink_cannot_write_outside_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("voice-samples")).unwrap();
        let input = input(&settings(), "one", "coral", "Hallo".into()).unwrap();
        assert!(save_sample(dir.path(), &input, &rendered()).is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }
}
