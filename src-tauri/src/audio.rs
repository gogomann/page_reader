use crate::{
    blocks, config,
    store::{Result, Store, relative_file},
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
const MAX_AUDIO: usize = 32 * 1024 * 1024;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Input {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub voice_id: String,
    pub text: String,
    pub direction: String,
    pub pace: f64,
    pub pause_ms: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<(usize, usize)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}
impl Input {
    pub fn voice(
        settings: &config::Settings,
        character: &blocks::Character,
        text: String,
    ) -> Result<Self> {
        let profile = if let Some(id) = character.provider.strip_prefix("profile:") {
            Some(config::profile(settings, id)?)
        } else {
            None
        };
        let base = if let Some(p) = &profile {
            p.base_url.clone()
        } else if settings.tts.provider_name == character.provider
            && !settings.tts.base_url.is_empty()
        {
            settings.tts.base_url.clone()
        } else {
            match character.provider.as_str() {
                "OpenAI" => "https://api.openai.com/v1".into(),
                "ElevenLabs" => "https://api.elevenlabs.io/v1".into(),
                _ => return Err("TTS-Profil zuerst in den Einstellungen anlegen".into()),
            }
        };
        let value = Self {
            provider: profile
                .as_ref()
                .map(|p| {
                    if p.adapter == "elevenlabs" {
                        "ElevenLabs"
                    } else if p.adapter == "omnivoice" {
                        "OmniVoice"
                    } else if p.adapter == "openrouter" {
                        "OpenRouter"
                    } else {
                        "OpenAI"
                    }
                    .into()
                })
                .unwrap_or_else(|| character.provider.clone()),
            base_url: base.trim_end_matches('/').into(),
            model: character.model.trim().into(),
            voice_id: character.voice_id.trim().into(),
            text,
            direction: String::new(),
            pace: 1.,
            pause_ms: 0,
            profile_id: profile.as_ref().map(|p| p.id.clone()),
            profile_name: profile.as_ref().map(|p| p.name.clone()),
            format: profile.as_ref().map(|p| p.format.clone()),
            selection: None,
            scope: None,
        };
        value.validate()?;
        Ok(value)
    }
    pub(crate) fn validate(&self) -> Result<()> {
        if self.format.as_ref().is_some_and(|f| {
            !["wav", "pcm", "mp3", "flac"].contains(&f.as_str())
                || (self.provider == "ElevenLabs" && f == "flac")
        }) {
            return Err("Audioformat für diesen Adapter nicht unterstützt".into());
        }
        let endpoint = config::endpoint(&self.base_url, "audio/speech")?;
        if ![
            "OpenAI",
            "OpenRouter",
            "ElevenLabs",
            "OmniVoice",
            "Eigener Anbieter",
        ]
        .contains(&self.provider.as_str())
            || self.model.trim().is_empty()
            || self.model.len() > 200
            || self.voice_id.trim().is_empty()
            || self.voice_id.len() > 200
        {
            return Err("Anbieter, Modell und Voice-ID müssen eingerichtet sein".into());
        }
        if self.text.trim().is_empty() || self.text.chars().count() > 4000 {
            return Err("TTS benötigt 1–4.000 Zeichen. Bitte lange Blöcke weiter teilen.".into());
        }
        if !self.pace.is_finite()
            || !(0.5..=2.).contains(&self.pace)
            || self.pause_ms > 10000
            || self.direction.chars().count() > 500
        {
            return Err("Ungültige Regie-, Tempo- oder Pauseneinstellung".into());
        }
        if self.provider == "ElevenLabs"
            && (!(0.7..=1.2).contains(&self.pace) || !self.direction.is_empty())
        {
            return Err("ElevenLabs unterstützt hier Tempo 0,7–1,2. Freie Regie wird von diesem Adapter nicht unterstützt; bitte Regiefeld leeren.".into());
        }
        if self.provider == "OmniVoice" && !self.direction.is_empty() {
            return Err("OmniVoice unterstützt bei gespeicherten Stimmen keine freie Regie; bitte Regiefeld leeren.".into());
        }
        if endpoint.host_str() == Some("api.openai.com")
            && self.model.starts_with("tts-1")
            && !self.direction.is_empty()
        {
            return Err(
                "Regie benötigt gpt-4o-mini-tts; tts-1 unterstützt keine Regieanweisungen.".into(),
            );
        }
        Ok(())
    }
    pub(crate) fn without_control_markers(&self) -> Self {
        let mut clean = self.clone();
        let mut text = String::with_capacity(clean.text.len());
        let mut remaining = clean.text.as_str();
        while let Some(start) = remaining.find('[') {
            text.push_str(&remaining[..start]);
            let after_open = &remaining[start + 1..];
            let Some(end) = after_open.find(']') else {
                text.push_str(&remaining[start..]);
                remaining = "";
                break;
            };
            remaining = &after_open[end + 1..];
        }
        text.push_str(remaining);
        clean.text = text;
        clean
    }
    fn fingerprint(&self) -> Result<String> {
        let mut effective = self.clone();
        effective.profile_name = None;
        Ok(hash(
            serde_json::to_string(&effective).map_err(err)?.as_bytes(),
        ))
    }
}
pub fn block_input(
    store: &mut Store,
    doc: &str,
    id: &str,
    settings: &config::Settings,
) -> Result<Input> {
    block_input_with_selection(store, doc, id, settings, None)
}
pub fn block_input_with_selection(
    store: &mut Store,
    doc: &str,
    id: &str,
    settings: &config::Settings,
    selection: Option<(usize, usize)>,
) -> Result<Input> {
    let workspace = blocks::workspace(&mut store.db, doc)?;
    if workspace.stale {
        return Err("Bitte zuerst Textänderungen in die Blöcke übernehmen".into());
    }
    let b = workspace
        .blocks
        .iter()
        .find(|b| b.block.id == id)
        .ok_or("Block fehlt")?;
    if b.block.review_required {
        return Err("Bitte geänderte Zuordnung prüfen und bestätigen".into());
    }
    let assigned = b.block.voice.as_ref().map(|v| v.character());
    let c = assigned
        .as_ref()
        .or_else(|| {
            workspace
                .characters
                .iter()
                .find(|c| Some(&c.id) == b.block.character_id.as_ref())
        })
        .ok_or("Bitte diesem Block eine Stimme zuordnen")?;
    let mut input = Input::voice(settings, c, b.text.clone())?;
    if let Some((start, end)) = selection {
        select(&mut input, start, end)?;
    }
    let selection_start = selection.map(|(start, _)| start).unwrap_or(0);
    let selection_end = selection.map(|(_, end)| end).unwrap_or(b.text.len());
    let mut cues = b
        .block
        .cues
        .iter()
        .filter(|cue| {
            let local = cue.at_byte.saturating_sub(b.block.start_byte);
            local >= selection_start
                && (local < selection_end || selection.is_none() && local == selection_end)
        })
        .collect::<Vec<_>>();
    cues.sort_by_key(|cue| cue.at_byte);
    let profile_tags = input
        .profile_id
        .as_ref()
        .and_then(|id| settings.tts_profiles.iter().find(|p| &p.id == id))
        .map(|p| &p.tags);
    for cue in cues.into_iter().rev() {
        if cue.provider != c.provider || cue.character_id != b.block.character_id {
            return Err(
                "Audio-Markierung passt nicht mehr zu Figur oder Anbieter. Bitte im Block prüfen."
                    .into(),
            );
        }
        let built_in = input.provider == "ElevenLabs"
            && ((cue.tag.starts_with('[')
                && (input.model.starts_with("eleven_v3") || input.model.starts_with("eleven_v4")))
                || (cue.tag.starts_with("<break ")
                    && (input.model.starts_with("eleven_multilingual_v2")
                        || input.model.starts_with("eleven_flash_v2"))));
        if !built_in && !profile_tags.is_some_and(|tags| tags.contains(&cue.tag)) {
            return Err(
                "Audio-Tag wird von diesem Modell nicht angeboten. Bitte TTS-Profil prüfen.".into(),
            );
        }
        let at = cue.at_byte - b.block.start_byte - selection_start;
        input.text.insert_str(at, &format!("{} ", cue.tag));
    }
    input.direction = if b.block.direction.trim().is_empty() {
        workspace
            .characters
            .iter()
            .find(|character| Some(&character.id) == b.block.character_id.as_ref())
            .map(|character| character.direction.trim())
            .unwrap_or_default()
            .into()
    } else {
        b.block.direction.trim().into()
    };
    input.pace = b.block.pace;
    input.pause_ms = b.block.pause_ms;
    input.validate()?;
    Ok(input)
}
pub fn select(input: &mut Input, start: usize, end: usize) -> Result<()> {
    if start >= end {
        return Err("Bitte zuerst Text markieren".into());
    }
    input.text = input
        .text
        .get(start..end)
        .ok_or("Auswahl ist nicht mehr gültig. Bitte erneut markieren.")?
        .into();
    input.selection = Some((start, end));
    input.scope = Some("selection".into());
    input.pause_ms = 0;
    input.validate()
}
fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .connect_timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "TTS-Verbindung konnte nicht vorbereitet werden".into())
}
async fn body(mut response: reqwest::Response) -> Result<Vec<u8>> {
    let status = response.status();
    if !status.is_success() {
        return Err(match status.as_u16() {401|403=>"TTS-Key ungültig oder Stimme/Modell nicht freigeschaltet. TTS-Einstellungen prüfen.".into(),429=>"TTS-Anbieter: Limit oder Guthaben erreicht. Später erneut versuchen.".into(),_=>format!("TTS-Anbieter antwortet mit HTTP {}. Stimme, Modell und Tarif prüfen.",status.as_u16())});
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "TTS-Antwort unterbrochen")?
    {
        if bytes.len() + chunk.len() > MAX_AUDIO {
            return Err("TTS-Audio überschreitet 32 MiB".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
pub async fn render(data: &Path, settings: &config::Settings, input: &Input) -> Result<Rendered> {
    let input = input.without_control_markers();
    input.validate()?;
    let key = if let Some(id) = &input.profile_id {
        config::profile_key(data, &config::profile(settings, id)?)
    } else {
        config::password_kind(data, &input.base_url, "tts")
    }?;
    request_audio(&input, key.as_deref()).await
}
#[cfg(test)]
async fn render_with_key(input: &Input, key: &str) -> Result<Vec<u8>> {
    Ok(request_audio(input, Some(key)).await?.wav)
}
pub struct Rendered {
    pub wav: Vec<u8>,
    pub original: Vec<u8>,
    pub format: String,
}
async fn request_audio(input: &Input, key: Option<&str>) -> Result<Rendered> {
    input.validate()?;
    let request = if input.provider == "ElevenLabs" {
        let mut url = config::endpoint(&input.base_url, "text-to-speech")?;
        url.path_segments_mut()
            .map_err(|_| "Ungültige TTS-URL")?
            .push(&input.voice_id);
        let output = match input.format.as_deref().unwrap_or("pcm") {
            "mp3" => "mp3_44100_128",
            "wav" => "wav_24000",
            _ => "pcm_24000",
        };
        url.query_pairs_mut().append_pair("output_format", output);
        let request = client()?.post(url);
        let request = if let Some(key) = key {
            request.header("xi-api-key", key)
        } else {
            request
        };
        request.json(&serde_json::json!({"text":input.text,"model_id":input.model,"voice_settings":{"speed":input.pace}}))
    } else {
        let mut payload = serde_json::json!({"model":input.model,"voice":input.voice_id,"input":input.text,"response_format":input.format.as_deref().unwrap_or("wav"),"speed":input.pace});
        if !input.direction.is_empty() {
            payload["instructions"] = input.direction.clone().into();
        }
        let request = client()?.post(config::endpoint(&input.base_url, "audio/speech")?);
        let request = if let Some(key) = key {
            request.bearer_auth(key)
        } else {
            request
        };
        request.json(&payload)
    };
    let response = request
        .send()
        .await
        .map_err(|_| "TTS-Anbieter nicht erreichbar oder Zeitlimit überschritten")?;
    if response.status().is_success()
        && response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|h| h.to_str().ok())
            .is_some_and(|t| t.starts_with("text/") || t.starts_with("application/json"))
    {
        return Err("TTS-Anbieter hat eine Fehlerseite statt Audio geliefert".into());
    }
    let bytes = body(response).await?;
    let format = input.format.clone().unwrap_or_else(|| {
        if input.provider == "ElevenLabs" {
            "pcm"
        } else {
            "wav"
        }
        .into()
    });
    let format = if bytes.starts_with(b"RIFF") {
        "wav".into()
    } else if bytes.starts_with(b"fLaC") {
        "flac".into()
    } else if bytes.starts_with(b"ID3")
        || (bytes.len() > 2 && bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0)
    {
        "mp3".into()
    } else {
        format
    };
    let normalized = decode(&bytes, &format, input.pause_ms)?;
    Ok(Rendered {
        wav: normalized,
        original: bytes,
        format,
    })
}
fn decode(bytes: &[u8], format: &str, pause: u32) -> Result<Vec<u8>> {
    if format == "pcm" {
        return wav(bytes, true, pause).map(|v| v.0);
    }
    if format == "wav" {
        return wav(bytes, false, pause).map(|v| v.0);
    }
    decode_symphonia(bytes, format, pause)
}
fn decode_symphonia(bytes: &[u8], format: &str, pause: u32) -> Result<Vec<u8>> {
    use symphonia::core::{
        audio::SampleBuffer,
        codecs::DecoderOptions,
        formats::FormatOptions,
        io::{MediaSourceStream, MediaSourceStreamOptions},
        meta::MetadataOptions,
        probe::Hint,
    };
    let stream = MediaSourceStream::new(
        Box::new(Cursor::new(bytes.to_vec())),
        MediaSourceStreamOptions::default(),
    );
    let mut hint = Hint::new();
    hint.with_extension(format);
    let mut reader = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| "Kein unterstütztes Audioformat")?
        .format;
    let track = reader.default_track().ok_or("Audiospur fehlt")?;
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| "Audiocodec nicht unterstützt")?;
    let mut output = Vec::<i16>::new();
    let mut spec = None;
    loop {
        let packet = match reader.next_packet() {
            Ok(p) => p,
            Err(symphonia::core::errors::Error::IoError(e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(_) => return Err("Audiodatei ist beschädigt".into()),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = decoder
            .decode(&packet)
            .map_err(|_| "Audiodatei kann nicht dekodiert werden")?;
        if spec.is_some_and(|s| s != *audio.spec()) {
            return Err("Audioformat wechselte innerhalb der Datei".into());
        }
        spec = Some(*audio.spec());
        let mut buffer = SampleBuffer::<i16>::new(audio.capacity() as u64, *audio.spec());
        buffer.copy_interleaved_ref(audio);
        if (output.len() + buffer.samples().len()) * 2 > MAX_AUDIO {
            return Err("Dekodiertes Audio überschreitet 32 MiB".into());
        }
        output.extend_from_slice(buffer.samples());
    }
    let spec = spec.ok_or("Audiodatei ist leer")?;
    if !(1..=2).contains(&spec.channels.count()) || !(8000..=96000).contains(&spec.rate) {
        return Err("Nicht unterstützte Kanalzahl oder Abtastrate".into());
    }
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(
            &mut cursor,
            hound::WavSpec {
                channels: spec.channels.count() as u16,
                sample_rate: spec.rate,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .map_err(err)?;
        for sample in output {
            writer.write_sample(sample).map_err(err)?;
        }
        writer.finalize().map_err(err)?;
    }
    wav(&cursor.into_inner(), false, pause).map(|v| v.0)
}
fn normalize_wav(bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("TTS-Anbieter hat keine gültige WAV-Datei geliefert".into());
    }
    let mut result = bytes.to_vec();
    let riff = u32::from_le_bytes(result[4..8].try_into().unwrap());
    if riff == u32::MAX || riff == 0 {
        result[4..8].copy_from_slice(&((bytes.len() - 8) as u32).to_le_bytes());
    }
    let mut offset = 12;
    while offset + 8 <= result.len() {
        let size = u32::from_le_bytes(result[offset + 4..offset + 8].try_into().unwrap()) as usize;
        if &result[offset..offset + 4] == b"data" && (size == u32::MAX as usize || size == 0) {
            let remaining = result.len() - offset - 8;
            result[offset + 4..offset + 8].copy_from_slice(&(remaining as u32).to_le_bytes());
            break;
        }
        if size > result.len() - offset - 8 {
            return Err("TTS-WAV ist abgeschnitten".into());
        }
        offset += 8 + size + (size % 2);
    }
    Ok(result)
}
pub(crate) fn wav(bytes: &[u8], pcm: bool, pause_ms: u32) -> Result<(Vec<u8>, u64)> {
    let (spec, mut samples) = if pcm {
        if bytes.is_empty() || !bytes.len().is_multiple_of(2) {
            return Err("Ungültige PCM-Antwort des TTS-Anbieters".into());
        }
        (
            hound::WavSpec {
                channels: 1,
                sample_rate: 24000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
            bytes
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]))
                .collect::<Vec<_>>(),
        )
    } else {
        let normalized = normalize_wav(bytes)?;
        let mut reader = hound::WavReader::new(Cursor::new(&normalized))
            .map_err(|_| "TTS-Anbieter hat keine gültige WAV-Datei geliefert")?;
        let spec = reader.spec();
        if spec.bits_per_sample != 16
            || spec.sample_format != hound::SampleFormat::Int
            || !(1..=2).contains(&spec.channels)
            || !(8000..=96000).contains(&spec.sample_rate)
        {
            return Err("TTS-WAV benötigt PCM mit 16 Bit und 1–2 Kanälen".into());
        }
        let samples = reader
            .samples::<i16>()
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| "TTS-WAV ist beschädigt")?;
        (spec, samples)
    };
    if samples.is_empty()
        || !samples.len().is_multiple_of(spec.channels as usize)
        || samples.len() * 2 > MAX_AUDIO
    {
        return Err("TTS-Audio ist leer, zu groß oder beschädigt".into());
    }
    let silence = spec.sample_rate as usize * spec.channels as usize * pause_ms as usize / 1000;
    if (samples.len() + silence) * 2 + 44 > MAX_AUDIO {
        return Err("TTS-Audio mit Pause überschreitet 32 MiB".into());
    }
    samples.resize(samples.len() + silence, 0);
    let duration = samples.len() as u64 * 1000 / spec.sample_rate as u64 / spec.channels as u64;
    if duration == 0 {
        return Err("TTS-Audio zu kurz".into());
    }
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec).map_err(err)?;
        for sample in samples {
            writer.write_sample(sample).map_err(err)?;
        }
        writer.finalize().map_err(err)?;
    }
    Ok((cursor.into_inner(), duration))
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Take {
    pub id: String,
    pub block_id: Option<String>,
    pub voice_id: String,
    pub provider: String,
    pub created_at: String,
    pub duration_ms: u64,
    pub current: bool,
    pub active: bool,
    pub input: Input,
    pub original_format: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub id: String,
    pub block_id: String,
    pub position: String,
    pub label: String,
    pub duration_ms: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundConversionPlan {
    pub source_path: String,
    pub output_path: String,
    pub source_format: String,
}
pub fn sound_conversion_plan(source: &Path) -> Result<SoundConversionPlan> {
    if !source.is_absolute()
        || !fs::symlink_metadata(source)
            .map_err(err)?
            .file_type()
            .is_file()
    {
        return Err("Bitte eine reguläre Sounddatei auswählen".into());
    }
    let source = fs::canonicalize(source).map_err(err)?;
    if fs::metadata(&source).map_err(err)?.len() > MAX_AUDIO as u64 {
        return Err("Sounddatei überschreitet 32 MiB".into());
    }
    let format = source
        .extension()
        .and_then(|value| value.to_str())
        .ok_or("Audioformat fehlt")?
        .to_ascii_lowercase();
    if !["wav", "mp3", "flac"].contains(&format.as_str()) {
        return Err("Sounddatei muss WAV, MP3 oder FLAC sein".into());
    }
    let stem = source
        .file_stem()
        .and_then(|value| value.to_str())
        .ok_or("Dateiname fehlt")?;
    let parent = source.parent().ok_or("Quellordner fehlt")?;
    let mut output = None;
    for index in 1..=999 {
        let postfix = if index == 1 {
            String::new()
        } else {
            format!("-{index}")
        };
        let name = format!("{stem}_studio{postfix}.wav");
        if name.chars().count() > 120 {
            return Err("Dateiname für die konvertierte Sounddatei zu lang".into());
        }
        let candidate = parent.join(name);
        match fs::symlink_metadata(&candidate) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                output = Some(candidate);
                break;
            }
            Ok(_) => {}
            Err(error) => return Err(err(error)),
        }
    }
    let output = output.ok_or("Kein freier Dateiname für die konvertierte Sounddatei")?;
    Ok(SoundConversionPlan {
        source_path: source.to_str().ok_or("Quellpfad ist nicht UTF-8")?.into(),
        output_path: output.to_str().ok_or("Zielpfad ist nicht UTF-8")?.into(),
        source_format: format,
    })
}
pub fn convert_sound_file(source: &Path, confirmed_output: &Path) -> Result<String> {
    let plan = sound_conversion_plan(source)?;
    if confirmed_output != Path::new(&plan.output_path) {
        return Err("Das Konvertierungsziel hat sich geändert. Bitte erneut bestätigen.".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(&plan.source_path)
        .map_err(err)?
        .take(MAX_AUDIO as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() > MAX_AUDIO {
        return Err("Sounddatei überschreitet 32 MiB".into());
    }
    let normalized = if plan.source_format == "wav" {
        wav(&bytes, false, 0)
            .map(|value| value.0)
            .or_else(|_| decode_symphonia(&bytes, "wav", 0))?
    } else {
        decode(&bytes, &plan.source_format, 0)?
    };
    let target = Path::new(&plan.output_path);
    let mut temp = tempfile::NamedTempFile::new_in(target.parent().ok_or("Quellordner fehlt")?)
        .map_err(err)?;
    temp.write_all(&normalized)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(err)?;
    temp.persist_noclobber(target).map_err(err)?;
    Ok(plan.output_path)
}
pub fn snippets(store: &Store, doc: &str) -> Result<Vec<Snippet>> {
    let mut stmt=store.db.prepare("SELECT id,block_id,position,label,duration_ms FROM audio_snippets WHERE document_id=?1 ORDER BY rowid").map_err(err)?;
    stmt.query_map([doc], |r| {
        Ok(Snippet {
            id: r.get(0)?,
            block_id: r.get(1)?,
            position: r.get(2)?,
            label: r.get(3)?,
            duration_ms: r.get::<_, i64>(4)? as u64,
        })
    })
    .map_err(err)?
    .map(|row| row.map_err(err))
    .collect()
}
pub fn add_snippet(
    store: &mut Store,
    doc: &str,
    block: &str,
    source: &Path,
    position: &str,
) -> Result<Snippet> {
    if !["before", "after"].contains(&position) {
        return Err("Position muss vor oder nach dem Block sein".into());
    }
    let workspace = blocks::workspace(&mut store.db, doc)?;
    if workspace.stale
        || (block != crate::timeline::LIBRARY_BLOCK
            && !workspace.blocks.iter().any(|b| b.block.id == block))
    {
        return Err("Block ist nicht in der aktuellen Fassung".into());
    }
    let format = source
        .extension()
        .and_then(|v| v.to_str())
        .ok_or("Audioformat fehlt")?
        .to_ascii_lowercase();
    if !["wav", "mp3", "flac"].contains(&format.as_str()) {
        return Err("Sounddatei muss WAV, MP3 oder FLAC sein".into());
    }
    let label = source
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("Dateiname fehlt")?
        .to_string();
    if label.chars().count() > 120 {
        return Err("Dateiname zu lang".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(source)
        .map_err(err)?
        .take(MAX_AUDIO as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() > MAX_AUDIO {
        return Err("Sounddatei überschreitet 32 MiB".into());
    }
    let normalized = decode(&bytes, &format, 0)?;
    let (_, duration) = wav(&normalized, false, 0)?;
    let id = uuid::Uuid::new_v4().to_string();
    fs::create_dir_all(store.root.join("audio")).map_err(err)?;
    let path = format!("audio/{id}.wav");
    let target = relative_file(&store.root, "audio")?.join(format!("{id}.wav"));
    let mut file = tempfile::NamedTempFile::new_in(target.parent().ok_or("Audioordner fehlt")?)
        .map_err(err)?;
    file.write_all(&normalized)
        .and_then(|_| file.as_file().sync_all())
        .map_err(err)?;
    file.persist_noclobber(&target).map_err(err)?;
    let result=store.db.execute("INSERT INTO audio_snippets(id,document_id,block_id,position,label,path,hash,duration_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![id,doc,block,position,label,path,hash(&normalized),duration as i64]);
    if let Err(e) = result {
        let _ = fs::remove_file(target);
        return Err(err(e));
    }
    Ok(Snippet {
        id,
        block_id: block.into(),
        position: position.into(),
        label,
        duration_ms: duration,
    })
}
pub fn read_snippet(store: &Store, id: &str) -> Result<Vec<u8>> {
    let (path, expected): (String, String) = store
        .db
        .query_row(
            "SELECT path,hash FROM audio_snippets WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| "Soundschnipsel fehlt")?;
    if !valid_path(&path) || !path.ends_with(".wav") {
        return Err("Ungültiger Audiopfad".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(relative_file(&store.root, &path)?)
        .map_err(err)?
        .take(MAX_AUDIO as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() > MAX_AUDIO || hash(&bytes) != expected {
        return Err("Soundschnipsel beschädigt".into());
    }
    wav(&bytes, false, 0)?;
    Ok(bytes)
}
pub fn delete_snippet(store: &mut Store, id: &str) -> Result<()> {
    let path: String = store
        .db
        .query_row("SELECT path FROM audio_snippets WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .map_err(|_| "Soundschnipsel fehlt")?;
    if !valid_path(&path) {
        return Err("Ungültiger Audiopfad".into());
    }
    let target = relative_file(&store.root, &path)?;
    let tx = store.db.transaction().map_err(err)?;
    tx.execute(
        "DELETE FROM timeline_clips WHERE kind='sound' AND source_id=?1",
        [id],
    )
    .map_err(err)?;
    tx.execute("DELETE FROM audio_snippets WHERE id=?1", [id])
        .map_err(err)?;
    tx.commit().map_err(err)?;
    fs::remove_file(target).map_err(err)
}
#[cfg(test)]
pub fn save(
    store: &mut Store,
    doc: &str,
    block: Option<&str>,
    input: &Input,
    bytes: &[u8],
) -> Result<String> {
    save_files(store, doc, block, input, bytes, None)
}
pub fn save_rendered(
    store: &mut Store,
    doc: &str,
    block: Option<&str>,
    input: &Input,
    audio: &Rendered,
) -> Result<String> {
    save_files(
        store,
        doc,
        block,
        input,
        &audio.wav,
        Some((&audio.original, &audio.format)),
    )
}
fn save_files(
    store: &mut Store,
    doc: &str,
    block: Option<&str>,
    input: &Input,
    bytes: &[u8],
    original: Option<(&[u8], &str)>,
) -> Result<String> {
    input.validate()?;
    let (_, duration) = wav(bytes, false, 0)?;
    let id = uuid::Uuid::new_v4().to_string();
    let path = format!("audio/{id}.wav");
    fs::create_dir_all(store.root.join("audio")).map_err(err)?;
    // Canonical relative-file validation rejects symlinked internal directories.
    let destination = relative_file(&store.root, "audio")?.join(format!("{id}.wav"));
    let mut file = tempfile::NamedTempFile::new_in(destination.parent().unwrap()).map_err(err)?;
    file.write_all(bytes)
        .and_then(|_| file.as_file().sync_all())
        .map_err(err)?;
    file.persist_noclobber(&destination).map_err(err)?;
    let origin = if let Some((raw, format)) = original {
        let path = format!("audio/{}.{}", uuid::Uuid::new_v4(), format);
        let result = (|| {
            if !valid_path(&path) {
                return Err("Ungültiges Audioformat".into());
            }
            let target =
                relative_file(&store.root, "audio")?.join(path.trim_start_matches("audio/"));
            let mut file =
                tempfile::NamedTempFile::new_in(target.parent().unwrap()).map_err(err)?;
            file.write_all(raw)
                .and_then(|_| file.as_file().sync_all())
                .map_err(err)?;
            file.persist_noclobber(target).map_err(err)?;
            Ok((path, hash(raw), format.to_string()))
        })();
        match result {
            Ok(value) => Some(value),
            Err(e) => {
                let _ = fs::remove_file(&destination);
                return Err(e);
            }
        }
    } else {
        None
    };
    let result = (|| {
        let tx = store.db.transaction().map_err(err)?;
        tx.execute("INSERT INTO audio_takes(id,document_id,block_id,input_json,fingerprint,path,hash,duration_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![id,doc,block,serde_json::to_string(input).map_err(err)?,input.fingerprint()?,path,hash(bytes),duration as i64]).map_err(err)?;
        if let Some((path, hash, format)) = &origin {
            tx.execute(
                "INSERT INTO audio_originals(take_id,path,hash,format) VALUES(?1,?2,?3,?4)",
                params![id, path, hash, format],
            )
            .map_err(err)?;
        }
        if block.is_some() && input.scope.as_deref() != Some("selection") {
            tx.execute(
                "INSERT OR IGNORE INTO active_audio(document_id,block_id,take_id) VALUES(?1,?2,?3)",
                params![doc, block, id],
            )
            .map_err(err)?;
        }
        tx.execute(
            "UPDATE projects SET updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
            [],
        )
        .map_err(err)?;
        tx.commit().map_err(err)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(destination);
        if let Some((path, _, _)) = &origin {
            let _ = fs::remove_file(store.root.join(path));
        }
        return Err(e);
    }
    Ok(id)
}
pub fn list(
    store: &mut Store,
    doc: &str,
    block: Option<&str>,
    settings: &config::Settings,
) -> Result<Vec<Take>> {
    list_scope(store, doc, block, settings, false)
}
pub fn list_document(
    store: &mut Store,
    doc: &str,
    settings: &config::Settings,
) -> Result<Vec<Take>> {
    list_scope(store, doc, None, settings, true)
}
pub fn activate(store: &mut Store, doc: &str, block: &str, take: &str) -> Result<()> {
    let input: String = store
        .db
        .query_row(
            "SELECT input_json FROM audio_takes WHERE id=?1 AND document_id=?2 AND block_id=?3",
            params![take, doc, block],
            |r| r.get(0),
        )
        .map_err(|_| "Aufnahme gehört nicht zu diesem Block")?;
    let input: Input = serde_json::from_str(&input).map_err(err)?;
    if input.scope.as_deref() == Some("selection") {
        return Err("Nur vollständige Blockaufnahmen können aktiv sein".into());
    }
    let workspace = blocks::workspace(&mut store.db, doc)?;
    if !workspace.blocks.iter().any(|b| b.block.id == block) {
        return Err("Block ist nicht mehr in der aktuellen Fassung".into());
    }
    let tx = store.db.transaction().map_err(err)?;
    tx.execute("INSERT INTO active_audio(document_id,block_id,take_id) VALUES(?1,?2,?3) ON CONFLICT(document_id,block_id) DO UPDATE SET take_id=excluded.take_id",params![doc,block,take]).map_err(err)?;
    tx.commit().map_err(err)
}
pub fn delete(store: &mut Store, take: &str) -> Result<()> {
    let (path,original):(String,Option<String>)=store.db.query_row("SELECT audio_takes.path,(SELECT path FROM audio_originals WHERE take_id=audio_takes.id) FROM audio_takes WHERE id=?1",[take],|r|Ok((r.get(0)?,r.get(1)?))).map_err(|_|"Audio-Take fehlt")?;
    if !valid_path(&path) || original.as_deref().is_some_and(|p| !valid_path(p)) {
        return Err("Ungültiger Audiopfad".into());
    }
    let file = relative_file(&store.root, &path)?;
    let source = original
        .as_deref()
        .map(|p| relative_file(&store.root, p))
        .transpose()?;
    let tx = store.db.transaction().map_err(err)?;
    tx.execute("DELETE FROM active_audio WHERE take_id=?1", [take])
        .map_err(err)?;
    tx.execute("DELETE FROM audio_originals WHERE take_id=?1", [take])
        .map_err(err)?;
    tx.execute("DELETE FROM audio_takes WHERE id=?1", [take])
        .map_err(err)?;
    tx.commit().map_err(err)?;
    fs::remove_file(file).map_err(err)?;
    if let Some(path) = source {
        fs::remove_file(path).map_err(err)?;
    }
    Ok(())
}
pub(crate) fn block_file_paths(
    store: &Store,
    doc: &str,
    first: &str,
    second: &str,
) -> Result<Vec<PathBuf>> {
    let mut stmt=store.db.prepare("SELECT path FROM audio_takes WHERE document_id=?1 AND block_id IN (?2,?3) UNION ALL SELECT original.path FROM audio_originals original JOIN audio_takes take ON take.id=original.take_id WHERE take.document_id=?1 AND take.block_id IN (?2,?3) UNION ALL SELECT path FROM audio_snippets WHERE document_id=?1 AND block_id IN (?2,?3)").map_err(err)?;
    stmt.query_map(params![doc, first, second], |row| row.get::<_, String>(0))
        .map_err(err)?
        .map(|row| {
            let path = row.map_err(err)?;
            if !valid_path(&path) {
                return Err("Ungültiger Audiopfad".into());
            }
            let audio_dir = fs::symlink_metadata(store.root.join("audio")).map_err(err)?;
            let file = fs::symlink_metadata(store.root.join(&path)).map_err(err)?;
            if !audio_dir.file_type().is_dir() || !file.file_type().is_file() {
                return Err("Audiodatei oder Audioordner ist kein regulärer Pfad".into());
            }
            relative_file(&store.root, &path)
        })
        .collect()
}
pub fn export_timeline(store: &mut Store, doc: &str, path: &Path) -> Result<String> {
    crate::timeline::export(store, doc, path)
}
fn list_scope(
    store: &mut Store,
    doc: &str,
    block: Option<&str>,
    settings: &config::Settings,
    all: bool,
) -> Result<Vec<Take>> {
    let mut stmt=store.db.prepare("SELECT id,block_id,input_json,fingerprint,created_at,duration_ms,(SELECT format FROM audio_originals WHERE take_id=audio_takes.id),EXISTS(SELECT 1 FROM active_audio WHERE take_id=audio_takes.id) FROM audio_takes WHERE document_id=?1 AND (?3 OR block_id IS ?2) ORDER BY rowid DESC").map_err(err)?;
    let rows = stmt
        .query_map(params![doc, block, all], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)? as u64,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, bool>(7)?,
            ))
        })
        .map_err(err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    drop(stmt);
    let mut current_inputs: HashMap<String, Option<Input>> = HashMap::new();
    rows.into_iter()
        .map(
            |(id, block_id, json, stored, created_at, duration_ms, original_format, active)| {
                let input: Input = serde_json::from_str(&json).map_err(err)?;
                let current = block_id
                    .as_ref()
                    .and_then(|id| {
                        current_inputs
                            .entry(id.clone())
                            .or_insert_with(|| block_input(store, doc, id, settings).ok())
                            .clone()
                    })
                    .and_then(|mut now| {
                        if let Some((start, end)) = input.selection {
                            select(&mut now, start, end).ok()?;
                        }
                        now.fingerprint().ok()
                    })
                    .as_ref()
                    == Some(&stored);
                Ok(Take {
                    id,
                    block_id,
                    voice_id: input.voice_id.clone(),
                    provider: input.provider.clone(),
                    created_at,
                    duration_ms,
                    current,
                    active,
                    input,
                    original_format,
                })
            },
        )
        .collect()
}
pub fn read(store: &Store, id: &str) -> Result<Vec<u8>> {
    let (path, expected): (String, String) = store
        .db
        .query_row("SELECT path,hash FROM audio_takes WHERE id=?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .map_err(|_| "Audio-Take fehlt")?;
    if !valid_path(&path) || !path.ends_with(".wav") {
        return Err("Ungültiger Audiopfad".into());
    }
    let file = relative_file(&store.root, &path)?;
    let mut bytes = Vec::new();
    fs::File::open(file)
        .map_err(err)?
        .take(MAX_AUDIO as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() > MAX_AUDIO || hash(&bytes) != expected {
        return Err("Audio-Take beschädigt".into());
    }
    wav(&bytes, false, 0)?;
    Ok(bytes)
}
pub fn valid_path(path: &str) -> bool {
    path.strip_prefix("audio/")
        .and_then(|s| {
            ["wav", "mp3", "flac", "pcm"]
                .iter()
                .find_map(|ext| s.strip_suffix(&format!(".{ext}")))
        })
        .is_some_and(|s| s.len() == 36 && uuid::Uuid::parse_str(s).is_ok())
}
pub fn validate(store: &Store) -> Result<()> {
    let mut stmt = store
        .db
        .prepare("SELECT id,input_json,fingerprint,duration_ms FROM audio_takes")
        .map_err(err)?;
    for row in stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)? as u64,
            ))
        })
        .map_err(err)?
    {
        let (id, json, fingerprint, duration) = row.map_err(err)?;
        let input: Input = serde_json::from_str(&json).map_err(err)?;
        input.validate()?;
        if input.fingerprint()? != fingerprint || wav(&read(store, &id)?, false, 0)?.1 != duration {
            return Err("Audio-Metadaten beschädigt".into());
        }
    }
    let mut stmt = store
        .db
        .prepare("SELECT take_id FROM audio_originals")
        .map_err(err)?;
    for row in stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
        let (_, bytes, format) = read_original(store, &row.map_err(err)?)?;
        decode(&bytes, &format, 0)?;
    }
    let mut snippets = store
        .db
        .prepare("SELECT id FROM audio_snippets")
        .map_err(err)?;
    for row in snippets
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(err)?
    {
        read_snippet(store, &row.map_err(err)?)?;
    }
    Ok(())
}
pub fn export(store: &Store, id: &str, path: &Path) -> Result<String> {
    let bytes = read(store, id)?;
    crate::archive::write_audio(store, path, &bytes)
}
pub fn read_original(store: &Store, id: &str) -> Result<(String, Vec<u8>, String)> {
    let (path, expected, format): (String, String, String) = store
        .db
        .query_row(
            "SELECT path,hash,format FROM audio_originals WHERE take_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| "Anbieterdatei fehlt")?;
    if !valid_path(&path)
        || !["wav", "pcm", "mp3", "flac"].contains(&format.as_str())
        || !path.ends_with(&format!(".{format}"))
    {
        return Err("Ungültige Anbieterdatei".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(relative_file(&store.root, &path)?)
        .map_err(err)?
        .take(MAX_AUDIO as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() > MAX_AUDIO || hash(&bytes) != expected {
        return Err("Anbieterdatei beschädigt".into());
    }
    Ok((path, bytes, format))
}
pub fn export_original(store: &Store, id: &str, path: &Path) -> Result<String> {
    let (_, bytes, format) = read_original(store, id)?;
    let target = crate::archive::target(path, &format, &store.root)?;
    let mut file = tempfile::NamedTempFile::new_in(target.parent().unwrap()).map_err(err)?;
    file.write_all(&bytes)
        .and_then(|_| file.as_file().sync_all())
        .map_err(err)?;
    file.persist(&target).map_err(err)?;
    Ok(target.to_string_lossy().into())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub supported_voices: Vec<String>,
}
fn is_openrouter(p: &config::TtsProfile) -> bool {
    p.adapter == "openrouter"
        || config::endpoint(&p.base_url, "models")
            .ok()
            .is_some_and(|url| url.host_str() == Some("openrouter.ai"))
}
pub async fn voices(settings: &config::Settings, profile_id: Option<&str>) -> Result<Vec<Voice>> {
    voices_with_key(settings, profile_id, None, true).await
}
pub async fn voices_with_key(
    settings: &config::Settings,
    profile_id: Option<&str>,
    key_override: Option<&str>,
    use_stored_key: bool,
) -> Result<Vec<Voice>> {
    let p = if let Some(id) = profile_id {
        config::profile(settings, id)?
    } else {
        config::TtsProfile {
            id: "legacy-tts".into(),
            name: settings.tts.provider_name.clone(),
            adapter: if settings.tts.provider_name == "ElevenLabs" {
                "elevenlabs"
            } else {
                "openai"
            }
            .into(),
            base_url: settings.tts.base_url.clone(),
            model: settings.tts.model.clone(),
            voice_id: settings.tts.voice_id.clone(),
            ..config::TtsProfile::default()
        }
    };
    if p.adapter == "openai"
        && config::endpoint(&p.base_url, "voices")?.host_str() == Some("api.openai.com")
    {
        let names = if p.model.starts_with("tts-1") {
            vec![
                "alloy", "ash", "coral", "echo", "fable", "onyx", "nova", "sage", "shimmer",
            ]
        } else {
            vec![
                "alloy", "ash", "ballad", "coral", "echo", "fable", "onyx", "nova", "sage",
                "shimmer", "verse", "marin", "cedar",
            ]
        };
        return Ok(names
            .into_iter()
            .map(|name| Voice {
                id: name.into(),
                name: name.into(),
                supported_voices: vec![],
            })
            .collect());
    }
    if is_openrouter(&p) {
        if p.model.trim().is_empty() {
            return Ok(vec![]);
        }
        let model = models_with_key(settings, &p.id, key_override, use_stored_key)
            .await?
            .into_iter()
            .find(|model| model.id == p.model)
            .ok_or("OpenRouter-Modell nicht im Sprachmodellkatalog; Modell erneut auswählen")?;
        return Ok(model
            .supported_voices
            .into_iter()
            .map(|id| Voice {
                name: id.clone(),
                id,
                supported_voices: vec![],
            })
            .collect());
    }
    let mut value = catalog(settings, &p, "voices", key_override, use_stored_key).await?;
    let mut rows = Vec::new();
    loop {
        let page = value
            .as_array()
            .or_else(|| value["voices"].as_array())
            .or_else(|| value["data"].as_array())
            .ok_or("Anbieter liefert keine Stimmenliste; Voice-ID manuell eintragen")?;
        rows.extend(page.iter().cloned());
        if p.adapter == "omnivoice" && rows.len() > 10_000 {
            return Err("OmniVoice-Stimmenliste überschreitet 10.000 Einträge".into());
        }
        if p.adapter != "omnivoice" || value["has_more"].as_bool() != Some(true) {
            break;
        }
        if rows.len() >= 10_000 {
            return Err("OmniVoice-Stimmenliste überschreitet 10.000 Einträge".into());
        }
        let after = value["last_id"]
            .as_str()
            .ok_or("OmniVoice-Stimmenliste ohne Cursor")?;
        let next = catalog_after(
            settings,
            &p,
            "voices",
            Some(after),
            key_override,
            use_stored_key,
        )
        .await?;
        if next["last_id"] == value["last_id"] {
            return Err("OmniVoice-Stimmenliste wiederholt Cursor".into());
        }
        value = next;
    }
    let limit = if p.adapter == "omnivoice" {
        10_000
    } else {
        1000
    };
    Ok(rows
        .iter()
        .take(limit)
        .filter_map(|v| {
            let id = v["voice_id"]
                .as_str()
                .or_else(|| v["id"].as_str())
                .or_else(|| v.as_str())?;
            Some(Voice {
                id: id.into(),
                name: v["name"].as_str().unwrap_or(id).into(),
                supported_voices: vec![],
            })
        })
        .collect())
}
async fn catalog(
    settings: &config::Settings,
    p: &config::TtsProfile,
    path: &str,
    key_override: Option<&str>,
    use_stored_key: bool,
) -> Result<serde_json::Value> {
    catalog_after(settings, p, path, None, key_override, use_stored_key).await
}
async fn catalog_after(
    settings: &config::Settings,
    p: &config::TtsProfile,
    path: &str,
    after: Option<&str>,
    key_override: Option<&str>,
    use_stored_key: bool,
) -> Result<serde_json::Value> {
    let key = if let Some(value) = key_override {
        Some(value.to_string())
    } else if use_stored_key {
        config::profile_key(&settings.credentials_dir, p)?
    } else {
        None
    };
    let mut url = config::endpoint(&p.base_url, path)?;
    if path == "models" && is_openrouter(p) {
        url.query_pairs_mut()
            .append_pair("output_modalities", "speech");
    }
    if let Some(after) = after {
        url.query_pairs_mut().append_pair("after", after);
    }
    let client = client()?;
    let authorize = |request: reqwest::RequestBuilder| match key.as_deref() {
        Some(key) if p.adapter == "elevenlabs" => request.header("xi-api-key", key),
        Some(key) => request.bearer_auth(key),
        None => request,
    };
    let mut response = authorize(client.get(url))
        .send()
        .await
        .map_err(|_| "Anbieterliste nicht erreichbar")?;
    if p.adapter == "openai"
        && path == "voices"
        && response.status() == reqwest::StatusCode::NOT_FOUND
    {
        response = authorize(client.get(config::endpoint(&p.base_url, "audio/voices")?))
            .send()
            .await
            .map_err(|_| "Anbieterliste nicht erreichbar")?;
    }
    serde_json::from_slice(&body(response).await?)
        .map_err(|_| "Anbieter liefert keine gültige JSON-Liste".into())
}
pub async fn models(settings: &config::Settings, profile_id: &str) -> Result<Vec<Voice>> {
    models_with_key(settings, profile_id, None, true).await
}
pub async fn models_with_key(
    settings: &config::Settings,
    profile_id: &str,
    key_override: Option<&str>,
    use_stored_key: bool,
) -> Result<Vec<Voice>> {
    let p = config::profile(settings, profile_id)?;
    let value = catalog(settings, &p, "models", key_override, use_stored_key).await?;
    let rows = value
        .as_array()
        .or_else(|| value["data"].as_array())
        .ok_or("Modellliste nicht verfügbar; Modell-ID manuell eintragen")?;
    let official = config::endpoint(&p.base_url, "models")?.host_str() == Some("api.openai.com");
    let router = is_openrouter(&p);
    let mut result: Vec<Voice> = rows
        .iter()
        .take(1000)
        .filter_map(|v| {
            if p.adapter == "elevenlabs" && v["can_do_text_to_speech"].as_bool() != Some(true) {
                return None;
            }
            let id = v["model_id"].as_str().or_else(|| v["id"].as_str())?;
            if official && !id.contains("tts") {
                return None;
            }
            if router
                && !v["architecture"]["output_modalities"]
                    .as_array()
                    .is_some_and(|modalities| {
                        modalities
                            .iter()
                            .any(|mode| mode.as_str() == Some("speech"))
                    })
            {
                return None;
            }
            let mut supported_voices: Vec<String> = if router {
                v["supported_voices"]
                    .as_array()
                    .map(|voices| {
                        voices
                            .iter()
                            .filter_map(|voice| voice.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                vec![]
            };
            supported_voices.sort_by_key(|voice| voice.to_lowercase());
            Some(Voice {
                id: id.into(),
                name: v["name"].as_str().unwrap_or(id).into(),
                supported_voices,
            })
        })
        .collect();
    result.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    #[test]
    fn confirmed_sound_conversion_keeps_original_and_never_overwrites_a_sidecar() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("Regen.wav");
        let mut writer = hound::WavWriter::create(
            &source,
            hound::WavSpec {
                channels: 2,
                sample_rate: 44100,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for _ in 0..4410 {
            writer.write_sample(1_000_000i32).unwrap();
            writer.write_sample(-1_000_000i32).unwrap();
        }
        writer.finalize().unwrap();
        let original = fs::read(&source).unwrap();
        let plan = sound_conversion_plan(&source).unwrap();
        assert!(plan.output_path.ends_with("Regen_studio.wav"));
        assert!(!Path::new(&plan.output_path).exists());
        assert!(convert_sound_file(&source, &dir.path().join("anderes.wav")).is_err());
        assert!(!Path::new(&plan.output_path).exists());
        convert_sound_file(&source, Path::new(&plan.output_path)).unwrap();
        assert_eq!(fs::read(&source).unwrap(), original);
        let converted = hound::WavReader::open(&plan.output_path).unwrap();
        assert_eq!(converted.spec().bits_per_sample, 16);
        assert_eq!(converted.spec().channels, 2);
        assert_eq!(converted.spec().sample_rate, 44100);
        let first_sidecar = fs::read(&plan.output_path).unwrap();
        let next = sound_conversion_plan(&source).unwrap();
        assert!(next.output_path.ends_with("Regen_studio-2.wav"));
        convert_sound_file(&source, Path::new(&next.output_path)).unwrap();
        assert_eq!(fs::read(&plan.output_path).unwrap(), first_sidecar);
        let invalid = dir.path().join("Defekt.mp3");
        fs::write(&invalid, b"kein Audio").unwrap();
        let invalid_plan = sound_conversion_plan(&invalid).unwrap();
        assert!(convert_sound_file(&invalid, Path::new(&invalid_plan.output_path)).is_err());
        assert!(!Path::new(&invalid_plan.output_path).exists());
    }
    #[test]
    fn active_take_selection_deletion_and_timeline_export_keep_files_consistent() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let input = block_input(&mut store, &doc, &block, &settings).unwrap();
        let bytes = sample();
        let first = save_rendered(
            &mut store,
            &doc,
            Some(&block),
            &input,
            &Rendered {
                wav: bytes.clone(),
                original: bytes.clone(),
                format: "wav".into(),
            },
        )
        .unwrap();
        let second = save(&mut store, &doc, Some(&block), &input, &bytes).unwrap();
        let rows = list(&mut store, &doc, Some(&block), &settings).unwrap();
        assert!(rows.iter().find(|t| t.id == first).unwrap().active);
        assert!(!rows.iter().find(|t| t.id == second).unwrap().active);
        let document_rows = list_document(&mut store, &doc, &settings).unwrap();
        assert!(document_rows.iter().all(|take| take.current));
        assert!(activate(&mut store, &doc, &block, "other").is_err());
        activate(&mut store, &doc, &block, &second).unwrap();
        let output = dir.path().join("timeline.wav");
        export_timeline(&mut store, &doc, &output).unwrap();
        assert!(output.exists());
        assert_eq!(
            hound::WavReader::open(output).unwrap().spec().sample_rate,
            48000
        );
        delete(&mut store, &first).unwrap();
        assert!(read(&store, &first).is_err());
        assert_eq!(fs::read_dir(store.root.join("audio")).unwrap().count(), 1);
        assert!(list(&mut store, &doc, Some(&block), &settings).unwrap()[0].active);
        delete(&mut store, &second).unwrap();
        assert!(export_timeline(&mut store, &doc, &dir.path().join("missing.wav")).is_err());
        assert_eq!(fs::read_dir(store.root.join("audio")).unwrap().count(), 0);
    }
    #[test]
    fn timeline_exports_available_sound_with_missing_and_stale_speech() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, _) = example(dir.path());
        let source = dir.path().join("atmo.wav");
        fs::write(&source, sample()).unwrap();
        add_snippet(&mut store, &doc, &block, &source, "before").unwrap();
        let output = dir.path().join("unvollstaendig.wav");
        export_timeline(&mut store, &doc, &output).unwrap();
        assert!(hound::WavReader::open(&output).unwrap().duration() > 0);
        store.save(&doc, 0, "Geänderter Text").unwrap();
        let stale_output = dir.path().join("geaendert.wav");
        export_timeline(&mut store, &doc, &stale_output).unwrap();
        assert!(hound::WavReader::open(stale_output).unwrap().duration() > 0);
    }
    #[test]
    fn sound_snippet_is_attached_exported_archived_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let input = block_input(&mut store, &doc, &block, &settings).unwrap();
        save(&mut store, &doc, Some(&block), &input, &sample()).unwrap();
        let source = dir.path().join("Regen.wav");
        fs::write(&source, sample()).unwrap();
        let clip = add_snippet(&mut store, &doc, &block, &source, "before").unwrap();
        assert_eq!(snippets(&store, &doc).unwrap().len(), 1);
        assert_eq!(read_snippet(&store, &clip.id).unwrap(), sample());
        let output = dir.path().join("mit-regen.wav");
        export_timeline(&mut store, &doc, &output).unwrap();
        let duration = hound::WavReader::open(&output).unwrap().duration();
        assert!(duration > 4800);
        let zip = dir.path().join("projekt.zip");
        crate::archive::project(&store, &zip).unwrap();
        let imported = crate::archive::import(&zip, &dir.path().join("imports")).unwrap();
        assert_eq!(read_snippet(&imported, &clip.id).unwrap(), sample());
        delete_snippet(&mut store, &clip.id).unwrap();
        assert!(read_snippet(&store, &clip.id).is_err());
    }
    #[test]
    fn timeline_exports_snippet_on_a_block_without_spoken_text() {
        let dir = tempfile::tempdir().unwrap();
        let mut store =
            crate::catalog::create_from_text(&dir.path().join("projects"), "Pause", "Hallo Welt")
                .unwrap();
        let doc = store.project().unwrap().documents[0].id.clone();
        let initial = blocks::workspace(&mut store.db, &doc).unwrap();
        let block = initial.blocks[0].block.id.clone();
        blocks::edit(
            &mut store.db,
            &doc,
            initial.generation,
            initial.current_revision,
            blocks::Edit::Split {
                block_id: block.clone(),
                start_byte: 6,
                end_byte: 6,
            },
        )
        .unwrap();
        store.save(&doc, 0, "").unwrap();
        let stale = blocks::workspace(&mut store.db, &doc).unwrap();
        blocks::edit(
            &mut store.db,
            &doc,
            stale.generation,
            stale.current_revision,
            blocks::Edit::Sync,
        )
        .unwrap();
        let synced = blocks::workspace(&mut store.db, &doc).unwrap();
        assert!(
            synced
                .blocks
                .iter()
                .any(|item| item.block.id == block && item.text.is_empty())
        );
        let source = dir.path().join("atmo.wav");
        fs::write(&source, sample()).unwrap();
        add_snippet(&mut store, &doc, &block, &source, "before").unwrap();
        let output = dir.path().join("atmo-export.wav");
        export_timeline(&mut store, &doc, &output).unwrap();
        assert!(hound::WavReader::open(output).unwrap().duration() > 0);
    }
    #[test]
    fn editable_timeline_preserves_silent_gaps_copies_and_sound_file_lifecycle() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let input = block_input(&mut store, &doc, &block, &settings).unwrap();
        save(&mut store, &doc, Some(&block), &input, &sample()).unwrap();
        let tone: Vec<u8> = (0..2400).flat_map(|_| 10_000i16.to_le_bytes()).collect();
        let sound_path = dir.path().join("Klang.wav");
        fs::write(&sound_path, wav(&tone, true, 0).unwrap().0).unwrap();
        let first = crate::timeline::upload_sound(&mut store, &doc, &sound_path, 500)
            .unwrap()
            .into_iter()
            .find(|item| item.kind == "sound")
            .unwrap();
        let speech_id = crate::timeline::clips(&mut store, &doc)
            .unwrap()
            .into_iter()
            .find(|item| item.kind == "speech")
            .unwrap()
            .id;
        assert!(crate::timeline::set_sound_gain(&mut store, &doc, &speech_id, 50).is_err());
        assert!(crate::timeline::set_sound_gain(&mut store, &doc, &first.id, 101).is_err());
        crate::timeline::set_sound_gain(&mut store, &doc, &first.id, 50).unwrap();
        let items = crate::timeline::copy_clip(&mut store, &doc, &first.id).unwrap();
        let copy = items
            .iter()
            .find(|item| item.kind == "sound" && item.id != first.id)
            .unwrap();
        assert_eq!(copy.gain_percent, 50);
        let copy_id = copy.id.clone();
        let source_id = copy.source_id.clone();
        crate::timeline::set_sound_gain(&mut store, &doc, &copy_id, 25).unwrap();
        crate::timeline::move_clip(&mut store, &doc, &copy_id, 900).unwrap();
        let output = dir.path().join("schnitt.wav");
        export_timeline(&mut store, &doc, &output).unwrap();
        let samples: Vec<i16> = hound::WavReader::open(&output)
            .unwrap()
            .samples::<i16>()
            .map(std::result::Result::unwrap)
            .collect();
        assert_eq!(samples[550 * 48], 5_000);
        assert_eq!(samples[800 * 48], 0);
        assert_eq!(samples[950 * 48], 2_500);
        let zip = dir.path().join("schnitt.zip");
        crate::archive::project(&store, &zip).unwrap();
        let mut imported = crate::archive::import(&zip, &dir.path().join("imported")).unwrap();
        let imported_items = crate::timeline::clips(&mut imported, &doc).unwrap();
        assert_eq!(
            imported_items
                .iter()
                .find(|item| item.id == copy_id)
                .unwrap()
                .start_ms,
            900
        );
        assert_eq!(
            imported_items
                .iter()
                .find(|item| item.id == first.id)
                .unwrap()
                .gain_percent,
            50
        );
        assert_eq!(
            imported_items
                .iter()
                .find(|item| item.id == copy_id)
                .unwrap()
                .gain_percent,
            25
        );
        crate::timeline::remove_clip(&mut store, &doc, &first.id).unwrap();
        assert!(read_snippet(&store, &source_id).is_ok());
        crate::timeline::remove_clip(&mut store, &doc, &copy_id).unwrap();
        assert!(read_snippet(&store, &source_id).is_err());
        assert!(
            crate::timeline::clips(&mut store, &doc)
                .unwrap()
                .iter()
                .all(|item| item.kind != "sound")
        );
    }
    #[test]
    fn v12_project_migrates_active_audio_into_editable_timeline() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let input = block_input(&mut store, &doc, &block, &settings).unwrap();
        let take = save(&mut store, &doc, Some(&block), &input, &sample()).unwrap();
        store.db.execute_batch("DROP TABLE timeline_clips; DROP TABLE timeline_documents; UPDATE projects SET schema_version=12; PRAGMA user_version=12;").unwrap();
        let root = store.root.clone();
        drop(store);
        let mut reopened = Store::open(&root).unwrap();
        let items = crate::timeline::clips(&mut reopened, &doc).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].take_id.as_deref(), Some(take.as_str()));
        assert_eq!(items[0].start_ms, 0);
    }
    #[test]
    fn v13_timeline_migrates_sound_gain_without_changing_positions() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let input = block_input(&mut store, &doc, &block, &settings).unwrap();
        save(&mut store, &doc, Some(&block), &input, &sample()).unwrap();
        let source = dir.path().join("Ton.wav");
        fs::write(&source, sample()).unwrap();
        let sound = crate::timeline::upload_sound(&mut store, &doc, &source, 750)
            .unwrap()
            .into_iter()
            .find(|item| item.kind == "sound")
            .unwrap();
        store.db.execute_batch("ALTER TABLE timeline_clips DROP COLUMN gain_percent; UPDATE projects SET schema_version=13; PRAGMA user_version=13;").unwrap();
        let root = store.root.clone();
        drop(store);
        let mut reopened = Store::open(&root).unwrap();
        let clips = crate::timeline::clips(&mut reopened, &doc).unwrap();
        let migrated = clips.iter().find(|item| item.id == sound.id).unwrap();
        assert_eq!(migrated.start_ms, 750);
        assert_eq!(migrated.gain_percent, 100);
        assert_eq!(
            reopened
                .db
                .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            crate::store::SCHEMA
        );
    }
    #[test]
    fn newly_recorded_earlier_block_is_inserted_before_existing_speech() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let before = blocks::workspace(&mut store.db, &doc).unwrap();
        let at = "Grüße 👋\n\n".len();
        blocks::edit(
            &mut store.db,
            &doc,
            before.generation,
            before.current_revision,
            blocks::Edit::Split {
                block_id: block,
                start_byte: at,
                end_byte: at,
            },
        )
        .unwrap();
        let split = blocks::workspace(&mut store.db, &doc).unwrap();
        assert_eq!(split.blocks.len(), 2);
        let first = split.blocks[0].block.id.clone();
        let second = split.blocks[1].block.id.clone();
        let second_input = block_input(&mut store, &doc, &second, &settings).unwrap();
        save(&mut store, &doc, Some(&second), &second_input, &sample()).unwrap();
        let initial = crate::timeline::clips(&mut store, &doc).unwrap();
        assert_eq!(initial[0].source_id, second);
        let first_input = block_input(&mut store, &doc, &first, &settings).unwrap();
        save(&mut store, &doc, Some(&first), &first_input, &sample()).unwrap();
        let updated = crate::timeline::clips(&mut store, &doc).unwrap();
        assert_eq!(updated[0].source_id, first);
        assert_eq!(updated[0].start_ms, 0);
        assert_eq!(updated[1].source_id, second);
        assert_eq!(updated[1].start_ms, updated[0].duration_ms);
    }
    #[test]
    fn speech_clips_can_change_timeline_order_without_changing_block_order() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let before = blocks::workspace(&mut store.db, &doc).unwrap();
        let at = "Grüße 👋\n\n".len();
        blocks::edit(
            &mut store.db,
            &doc,
            before.generation,
            before.current_revision,
            blocks::Edit::Split {
                block_id: block,
                start_byte: at,
                end_byte: at,
            },
        )
        .unwrap();
        let source_order: Vec<String> = blocks::workspace(&mut store.db, &doc)
            .unwrap()
            .blocks
            .iter()
            .map(|item| item.block.id.clone())
            .collect();
        for id in &source_order {
            let input = block_input(&mut store, &doc, id, &settings).unwrap();
            save(&mut store, &doc, Some(id), &input, &sample()).unwrap();
        }
        let initial = crate::timeline::clips(&mut store, &doc).unwrap();
        let first = initial
            .iter()
            .find(|clip| clip.source_id == source_order[0])
            .unwrap();
        let second = initial
            .iter()
            .find(|clip| clip.source_id == source_order[1])
            .unwrap();
        let first_id = first.id.clone();
        let second_start = second.start_ms;
        let moved = crate::timeline::move_clip(&mut store, &doc, &first_id, 1000).unwrap();
        assert_eq!(moved[0].source_id, source_order[1]);
        assert_eq!(moved[0].start_ms, second_start);
        assert_eq!(moved[1].source_id, source_order[0]);
        assert_eq!(moved[1].start_ms, 1000);
        assert_eq!(
            blocks::workspace(&mut store.db, &doc)
                .unwrap()
                .blocks
                .iter()
                .map(|item| item.block.id.clone())
                .collect::<Vec<_>>(),
            source_order
        );
        assert_eq!(
            crate::timeline::clips(&mut store, &doc).unwrap()[1].start_ms,
            1000
        );
    }
    fn sample() -> Vec<u8> {
        wav(&vec![0u8; 4800], true, 0).unwrap().0
    }
    #[test]
    fn control_markers_are_removed_before_tts() {
        let mut value = input("https://api.openai.com/v1", "OpenAI");
        value.text = "[Daniel] Vorher [***] nachher [laughs] und <break time=\"1s\" />".into();
        let clean = value.without_control_markers();
        assert_eq!(clean.text, " Vorher  nachher  und <break time=\"1s\" />");
        assert_eq!(
            value.text,
            "[Daniel] Vorher [***] nachher [laughs] und <break time=\"1s\" />"
        );
    }
    fn input(base: &str, provider: &str) -> Input {
        Input {
            provider: provider.into(),
            base_url: base.into(),
            model: if provider == "ElevenLabs" {
                "eleven_multilingual_v2"
            } else {
                "gpt-4o-mini-tts"
            }
            .into(),
            voice_id: "coral".into(),
            text: "Grüße aus dem Studio. 👋".into(),
            direction: String::new(),
            pace: 1.,
            pause_ms: 250,
            profile_id: None,
            profile_name: None,
            format: None,
            selection: None,
            scope: None,
        }
    }
    fn example(root: &Path) -> (Store, String, String, config::Settings) {
        let mut store = crate::catalog::create_from_text(
            &root.join("projects"),
            "Geschichte",
            "Grüße 👋\n\nGuten Abend.",
        )
        .unwrap();
        let doc = store.project().unwrap().documents[0].id.clone();
        let c = blocks::Character {
            id: String::new(),
            name: "Erzähler".into(),
            provider: "OpenAI".into(),
            model: "gpt-4o-mini-tts".into(),
            voice_id: "coral".into(),
            direction: String::new(),
            voice_preset_id: None,
            pace: 1.0,
            pause_ms: 0,
        };
        blocks::save_character(&mut store.db, c).unwrap();
        let w = blocks::workspace(&mut store.db, &doc).unwrap();
        let id = w.blocks[0].block.id.clone();
        blocks::edit(
            &mut store.db,
            &doc,
            0,
            0,
            blocks::Edit::Configure {
                block_id: id.clone(),
                character_id: Some(w.characters[0].id.clone()),
                direction: String::new(),
                note: String::new(),
                pace: 1.,
                pause_ms: 250,
                voice: None,
                override_voice: false,
                cues: vec![],
                override_cues: false,
            },
        )
        .unwrap();
        (store, doc, id, config::Settings::default())
    }
    #[test]
    #[ignore = "requires a running local Libra-TTS server at 127.0.0.1:8880"]
    fn libra_full_workflow_without_api_key() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, mut settings) = example(dir.path());
        settings.credentials_dir = dir.path().into();
        let profile = config::TtsProfile {
            id: "libra-test".into(),
            name: "Libra".into(),
            adapter: "openai".into(),
            base_url: "http://127.0.0.1:8880/v1".into(),
            model: "tts-1".into(),
            voice_id: "nina".into(),
            format: "wav".into(),
            tags: vec!["<laugh>".into()],
            ..Default::default()
        };
        config::validate_profile(&profile).unwrap();
        settings.tts_profiles.push(profile);
        let models = tauri::async_runtime::block_on(models(&settings, "libra-test")).unwrap();
        let voices = tauri::async_runtime::block_on(voices(&settings, Some("libra-test"))).unwrap();
        assert!(models.iter().any(|m| m.id == "tts-1"));
        assert!(voices.iter().any(|v| v.id == "nina"));
        let library = crate::voice_library::save_preset(
            dir.path(),
            &settings,
            crate::voice_library::Preset {
                profile_id: "libra-test".into(),
                voice_id: "nina".into(),
                name: "Teststimme".into(),
                instruction: "warm".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let preset = &library.presets[0];
        let sample_input =
            crate::voice_library::preset_input(&settings, preset, "Guten Abend.".into()).unwrap();
        let sample =
            tauri::async_runtime::block_on(render(dir.path(), &settings, &sample_input)).unwrap();
        crate::voice_library::save_sample_for_preset(
            dir.path(),
            &sample_input,
            &sample,
            Some(preset.id.clone()),
        )
        .unwrap();
        let character = blocks::Character {
            id: String::new(),
            name: "Testfigur".into(),
            provider: "profile:libra-test".into(),
            model: "tts-1".into(),
            voice_id: preset.voice_id.clone(),
            direction: preset.instruction.clone(),
            voice_preset_id: Some(preset.id.clone()),
            pace: 1.0,
            pause_ms: 0,
        };
        blocks::save_character(&mut store.db, character).unwrap();
        let workspace = blocks::workspace(&mut store.db, &doc).unwrap();
        let id = workspace
            .characters
            .iter()
            .find(|c| c.name == "Testfigur")
            .unwrap()
            .id
            .clone();
        blocks::edit(
            &mut store.db,
            &doc,
            workspace.generation,
            workspace.current_revision,
            blocks::Edit::Configure {
                block_id: block.clone(),
                character_id: Some(id.clone()),
                direction: String::new(),
                note: String::new(),
                pace: 1.0,
                pause_ms: 0,
                voice: None,
                override_voice: false,
                cues: vec![blocks::AudioCue {
                    at_byte: 0,
                    tag: "<laugh>".into(),
                    provider: "profile:libra-test".into(),
                    character_id: Some(id),
                }],
                override_cues: true,
            },
        )
        .unwrap();
        let input = block_input(&mut store, &doc, &block, &settings).unwrap();
        assert!(input.text.contains("<laugh>"));
        let rendered =
            tauri::async_runtime::block_on(render(dir.path(), &settings, &input)).unwrap();
        save_rendered(&mut store, &doc, Some(&block), &input, &rendered).unwrap();
        let path = dir.path().join("export.wav");
        crate::timeline::export(&mut store, &doc, &path).unwrap();
        assert!(path.metadata().unwrap().len() > 44);
    }
    #[test]
    fn audio_cues_are_inserted_only_for_matching_provider_and_selection() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, mut settings) = example(dir.path());
        let profile = config::TtsProfile {
            id: "eleven".into(),
            name: "Eleven".into(),
            adapter: "elevenlabs".into(),
            base_url: "https://api.elevenlabs.io/v1".into(),
            model: "eleven_v3".into(),
            voice_id: "voice-1".into(),
            tags: vec!["<laugh>".into()],
            ..Default::default()
        };
        settings.tts_profiles.push(profile);
        let character = blocks::Character {
            id: String::new(),
            name: "Anna".into(),
            provider: "profile:eleven".into(),
            model: "eleven_v3".into(),
            voice_id: "voice-1".into(),
            direction: String::new(),
            voice_preset_id: None,
            pace: 1.0,
            pause_ms: 0,
        };
        blocks::save_character(&mut store.db, character).unwrap();
        let w = blocks::workspace(&mut store.db, &doc).unwrap();
        let anna = w
            .characters
            .iter()
            .find(|c| c.name == "Anna")
            .unwrap()
            .id
            .clone();
        blocks::edit(
            &mut store.db,
            &doc,
            w.generation,
            w.current_revision,
            blocks::Edit::Configure {
                block_id: block.clone(),
                character_id: Some(anna.clone()),
                direction: String::new(),
                note: String::new(),
                pace: 1.,
                pause_ms: 0,
                voice: None,
                override_voice: false,
                cues: vec![
                    blocks::AudioCue {
                        at_byte: 0,
                        tag: "[laughs]".into(),
                        provider: "profile:eleven".into(),
                        character_id: Some(anna.clone()),
                    },
                    blocks::AudioCue {
                        at_byte: 0,
                        tag: "<laugh>".into(),
                        provider: "profile:eleven".into(),
                        character_id: Some(anna.clone()),
                    },
                ],
                override_cues: true,
            },
        )
        .unwrap();
        let input = block_input(&mut store, &doc, &block, &settings).unwrap();
        assert!(input.text.starts_with("[laughs] <laugh> Grüße"));
        assert!(
            input
                .without_control_markers()
                .text
                .contains("<laugh> Grüße")
        );
        let selected = block_input_with_selection(
            &mut store,
            &doc,
            &block,
            &settings,
            Some((0, "Grüße".len())),
        )
        .unwrap();
        assert_eq!(selected.text, "[laughs] <laugh> Grüße");
        let later = block_input_with_selection(
            &mut store,
            &doc,
            &block,
            &settings,
            Some(("Grüße ".len(), "Grüße 👋".len())),
        )
        .unwrap();
        assert_eq!(later.text, "👋");
        settings.tts_profiles[0].model = "eleven_multilingual_v2".into();
        let mut changed = w
            .characters
            .iter()
            .find(|c| c.name == "Anna")
            .unwrap()
            .clone();
        changed.model = "eleven_multilingual_v2".into();
        blocks::save_character(&mut store.db, changed).unwrap();
        assert!(block_input(&mut store, &doc, &block, &settings).is_err());
    }
    #[test]
    fn openai_compatible_voices_fall_back_to_audio_voices_on_404() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for (status, response) in [
                ("404 Not Found", "{}"),
                ("200 OK", r#"{"voices":[{"id":"nina","name":"Nina"}]}"#),
            ] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut bytes = [0; 4096];
                let n = socket.read(&mut bytes).unwrap();
                requests.push(String::from_utf8_lossy(&bytes[..n]).into_owned());
                write!(socket, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
            }
            requests
        });
        let settings = config::Settings {
            tts_profiles: vec![config::TtsProfile {
                id: "libra".into(),
                adapter: "openai".into(),
                base_url: base,
                ..config::TtsProfile::default()
            }],
            ..config::Settings::default()
        };
        let voices = tauri::async_runtime::block_on(voices_with_key(
            &settings,
            Some("libra"),
            Some("test-key"),
            false,
        ))
        .unwrap();
        assert_eq!(voices[0].id, "nina");
        let requests = server.join().unwrap();
        assert!(requests[0].starts_with("GET /v1/voices "));
        assert!(requests[1].starts_with("GET /v1/audio/voices "));
        assert!(
            requests[1]
                .to_lowercase()
                .contains("authorization: bearer test-key")
        );
    }
    #[test]
    fn catalog_uses_profile_key_and_filters_eleven_tts_models() {
        let dir = tempfile::tempdir().unwrap();
        let (base,server)=mock_server(br#"[{"model_id":"speech","name":"Stimme","can_do_text_to_speech":true},{"model_id":"music","can_do_text_to_speech":false}]"#.to_vec(),"200 OK");
        let p = config::TtsProfile {
            id: "one".into(),
            adapter: "elevenlabs".into(),
            base_url: base.clone(),
            ..config::TtsProfile::default()
        };
        config::save_key(
            dir.path(),
            &base,
            "profile:one",
            Some("profile-test".into()),
            false,
        )
        .unwrap();
        let mut settings = config::Settings {
            credentials_dir: dir.path().into(),
            tts_profiles: vec![p],
            ..config::Settings::default()
        };
        let list = tauri::async_runtime::block_on(models(&settings, "one")).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "speech");
        let request = server.join().unwrap();
        assert!(request.starts_with("GET /v1/models "));
        assert!(request.contains("xi-api-key: profile-test"));
        let (base, server) = mock_server(
            br#"{"voices":[{"voice_id":"anna","name":"Anna"}]}"#.to_vec(),
            "200 OK",
        );
        settings.tts_profiles[0].base_url = base;
        let list = tauri::async_runtime::block_on(voices(&settings, Some("one"))).unwrap();
        assert_eq!(list[0].name, "Anna");
        server.join().unwrap();
        settings.tts_profiles[0] = config::TtsProfile {
            id: "one".into(),
            model: "tts-1".into(),
            ..config::TtsProfile::default()
        };
        assert_eq!(
            tauri::async_runtime::block_on(voices(&settings, Some("one")))
                .unwrap()
                .len(),
            9
        );
    }
    #[test]
    fn openrouter_catalog_filters_speech_and_sorts_models_with_their_voices() {
        let (base, server) = mock_server(
            br#"{"data":[{"id":"zeta/speech","name":"Zeta","architecture":{"output_modalities":["speech"]},"supported_voices":["Zoe","Ada"]},{"id":"alpha/text","name":"Alpha Text","architecture":{"output_modalities":["text"]}},{"id":"alpha/speech","name":"Alpha Speech","architecture":{"output_modalities":["speech"]},"supported_voices":["Voice B","Voice A"]}]}"#.to_vec(),
            "200 OK",
        );
        let settings = config::Settings {
            tts_profiles: vec![config::TtsProfile {
                id: "router".into(),
                adapter: "openrouter".into(),
                base_url: base,
                model: "alpha/speech".into(),
                ..config::TtsProfile::default()
            }],
            ..config::Settings::default()
        };
        let list = tauri::async_runtime::block_on(models(&settings, "router")).unwrap();
        assert_eq!(
            list.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["alpha/speech", "zeta/speech"]
        );
        assert_eq!(list[0].supported_voices, ["Voice A", "Voice B"]);
        assert!(
            server
                .join()
                .unwrap()
                .starts_with("GET /v1/models?output_modalities=speech ")
        );
    }
    #[test]
    fn draft_catalog_uses_supplied_key_without_saving_it() {
        let dir = tempfile::tempdir().unwrap();
        let (base, server) = mock_server(
            br#"[{"model_id":"speech","name":"Sprache","can_do_text_to_speech":true}]"#.to_vec(),
            "200 OK",
        );
        let settings = config::Settings {
            credentials_dir: dir.path().into(),
            tts_profiles: vec![config::TtsProfile {
                id: "draft".into(),
                adapter: "elevenlabs".into(),
                base_url: base.clone(),
                ..config::TtsProfile::default()
            }],
            ..config::Settings::default()
        };
        let result = tauri::async_runtime::block_on(models_with_key(
            &settings,
            "draft",
            Some("temporary-secret"),
            false,
        ))
        .unwrap();
        assert_eq!(result[0].id, "speech");
        assert!(
            server
                .join()
                .unwrap()
                .contains("xi-api-key: temporary-secret")
        );
        assert!(
            config::profile_key(dir.path(), &settings.tts_profiles[0])
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn schema_six_takes_migrate_without_changes_and_failed_original_write_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let input = block_input(&mut store, &doc, &block, &settings).unwrap();
        let bytes = sample();
        let id = save(&mut store, &doc, Some(&block), &input, &bytes).unwrap();
        store.db.execute_batch("DROP TABLE audio_originals; UPDATE projects SET schema_version=6; PRAGMA user_version=6;").unwrap();
        let root = store.root.clone();
        drop(store);
        let mut store = Store::open(&root).unwrap();
        assert_eq!(read(&store, &id).unwrap(), bytes);
        assert_eq!(fs::read_dir(root.join("backups")).unwrap().count(), 1);
        store.db.execute_batch("CREATE TRIGGER fail_original BEFORE INSERT ON audio_originals BEGIN SELECT RAISE(ABORT,'Testfehler'); END;").unwrap();
        let count = fs::read_dir(root.join("audio")).unwrap().count();
        let audio = Rendered {
            wav: bytes.clone(),
            original: bytes,
            format: "wav".into(),
        };
        assert!(save_rendered(&mut store, &doc, Some(&block), &input, &audio).is_err());
        assert_eq!(fs::read_dir(root.join("audio")).unwrap().count(), count);
        assert_eq!(list_document(&mut store, &doc, &settings).unwrap().len(), 1);
    }
    #[test]
    fn provider_formats_and_selection_versions_survive_portable_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let mut input = block_input(&mut store, &doc, &block, &settings).unwrap();
        assert!(select(&mut input, 3, 4).is_err());
        input = block_input(&mut store, &doc, &block, &settings).unwrap();
        select(&mut input, 0, "Grüße 👋".len()).unwrap();
        assert_eq!(input.text, "Grüße 👋");
        assert_eq!(input.pause_ms, 0);
        let selected = input.clone();
        let mut ids = Vec::new();
        for (format, bytes) in [
            (
                "mp3",
                include_bytes!("../tests/fixtures/tone.mp3").as_slice(),
            ),
            (
                "flac",
                include_bytes!("../tests/fixtures/tone.flac").as_slice(),
            ),
        ] {
            input.format = Some(format.into());
            let audio = Rendered {
                wav: decode(bytes, format, 250).unwrap(),
                original: bytes.to_vec(),
                format: format.into(),
            };
            let id = save_rendered(&mut store, &doc, Some(&block), &input, &audio).unwrap();
            assert_eq!(read_original(&store, &id).unwrap().1, bytes);
            assert!(wav(&read(&store, &id).unwrap(), false, 0).unwrap().1 >= 350);
            ids.push(id);
        }
        let plain = save(&mut store, &doc, Some(&block), &selected, &sample()).unwrap();
        assert!(
            list(&mut store, &doc, Some(&block), &settings)
                .unwrap()
                .iter()
                .find(|t| t.id == plain)
                .unwrap()
                .current
        );
        let zip = dir.path().join("audio.zip");
        crate::archive::project(&store, &zip).unwrap();
        let imported = crate::archive::import(&zip, &dir.path().join("imports")).unwrap();
        assert_eq!(
            read_original(&imported, &ids[0]).unwrap().1,
            include_bytes!("../tests/fixtures/tone.mp3")
        );
        assert_eq!(read_original(&imported, &ids[1]).unwrap().2, "flac");
        assert!(decode(b"fake mp3", "mp3", 0).is_err());
    }
    #[test]
    fn profiles_resolve_distinct_endpoints_and_preserve_legacy_fingerprints() {
        let settings = config::Settings {
            tts_profiles: vec![config::TtsProfile {
                id: "one".into(),
                name: "Mein Studio".into(),
                format: "mp3".into(),
                ..config::TtsProfile::default()
            }],
            ..config::Settings::default()
        };
        let c = blocks::Character {
            id: "c".into(),
            name: "Rolle".into(),
            provider: "profile:one".into(),
            model: "gpt-4o-mini-tts".into(),
            voice_id: "nova".into(),
            direction: String::new(),
            voice_preset_id: None,
            pace: 1.0,
            pause_ms: 0,
        };
        let input = Input::voice(&settings, &c, "Hallo".into()).unwrap();
        assert_eq!(input.format.as_deref(), Some("mp3"));
        assert_eq!(input.profile_name.as_deref(), Some("Mein Studio"));
        let mut renamed = input.clone();
        renamed.profile_name = Some("Anderer Name".into());
        assert_eq!(input.fingerprint().unwrap(), renamed.fingerprint().unwrap());
        let legacy = r#"{"provider":"OpenAI","baseUrl":"https://api.openai.com/v1","model":"tts-1","voiceId":"nova","text":"Hallo","direction":"","pace":1.0,"pauseMs":0}"#;
        let value: Input = serde_json::from_str(legacy).unwrap();
        assert_eq!(value.fingerprint().unwrap(), hash(legacy.as_bytes()));
    }
    #[test]
    fn streamed_wav_with_unknown_lengths_is_normalized() {
        let mut bytes = sample();
        bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        let offset = bytes.windows(4).position(|b| b == b"data").unwrap();
        bytes[offset + 4..offset + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        let (_, duration) = wav(&bytes, false, 0).unwrap();
        assert_eq!(duration, 100);
    }
    #[test]
    fn pcm_wav_pause_and_invalid_audio_are_verified() {
        let (bytes, duration) = wav(&vec![0u8; 4800], true, 250).unwrap();
        assert_eq!(duration, 350);
        let reader = hound::WavReader::new(Cursor::new(bytes)).unwrap();
        assert_eq!(reader.duration(), 8400);
        for bytes in [
            vec![],
            b"<html>error</html>".to_vec(),
            b"not audio".to_vec(),
        ] {
            assert!(wav(&bytes, false, 0).is_err())
        }
        assert!(wav(&[0], true, 0).is_err());
    }
    #[test]
    fn compatible_tts_one_models_can_receive_instructions() {
        let mut local = input("http://127.0.0.1:8880/v1", "OpenAI");
        local.model = "tts-1".into();
        local.direction = "warm".into();
        assert!(local.validate().is_ok());

        local.base_url = "https://api.openai.com/v1".into();
        assert!(local.validate().is_err());
    }
    #[test]
    fn fingerprints_ignore_character_names_but_track_effective_parameters() {
        let i = input("https://api.openai.com/v1", "OpenAI");
        let original = i.fingerprint().unwrap();
        for n in 0..6 {
            let mut changed = i.clone();
            match n {
                0 => changed.voice_id = "nova".into(),
                1 => changed.text.push('!'),
                2 => changed.pace = 1.1,
                3 => changed.pause_ms = 500,
                4 => changed.direction = "Ruhig".into(),
                _ => changed.model = "tts-1".into(),
            };
            assert_ne!(changed.fingerprint().unwrap(), original)
        }
        let mut eleven = input("https://api.elevenlabs.io/v1", "ElevenLabs");
        eleven.direction = "flüstern".into();
        assert!(eleven.validate().is_err());
        eleven.direction.clear();
        eleven.pace = 1.5;
        assert!(eleven.validate().is_err());
        let mut old = i;
        old.model = "tts-1".into();
        old.direction = "ruhig".into();
        assert!(old.validate().is_err());
        old.direction.clear();
        old.text = "x".repeat(4001);
        assert!(old.validate().is_err());
    }
    #[test]
    fn figure_direction_is_inherited_by_blocks_and_local_direction_replaces_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let character = blocks::workspace(&mut store.db, &doc).unwrap().characters[0].clone();
        blocks::save_character(
            &mut store.db,
            blocks::Character {
                direction: "Warm und ruhig sprechen".into(),
                ..character.clone()
            },
        )
        .unwrap();
        assert_eq!(
            block_input(&mut store, &doc, &block, &settings)
                .unwrap()
                .direction,
            "Warm und ruhig sprechen"
        );
        let root = store.root.clone();
        drop(store);
        let mut store = Store::open(&root).unwrap();
        assert_eq!(
            blocks::workspace(&mut store.db, &doc).unwrap().characters[0].direction,
            "Warm und ruhig sprechen"
        );
        assert_eq!(
            block_input(&mut store, &doc, &block, &settings)
                .unwrap()
                .direction,
            "Warm und ruhig sprechen"
        );
        let workspace = blocks::workspace(&mut store.db, &doc).unwrap();
        blocks::edit(
            &mut store.db,
            &doc,
            workspace.generation,
            workspace.current_revision,
            blocks::Edit::Configure {
                block_id: block.clone(),
                character_id: Some(character.id),
                direction: "Schneller sprechen".into(),
                note: String::new(),
                pace: 1.0,
                pause_ms: 250,
                voice: None,
                override_voice: false,
                cues: vec![],
                override_cues: false,
            },
        )
        .unwrap();
        assert_eq!(
            block_input(&mut store, &doc, &block, &settings)
                .unwrap()
                .direction,
            "Schneller sprechen"
        );
    }
    #[test]
    fn takes_survive_changes_restart_zip_and_export_and_detect_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let input = block_input(&mut store, &doc, &block, &settings).unwrap();
        let bytes = wav(&sample(), false, 250).unwrap().0;
        let id = save(&mut store, &doc, Some(&block), &input, &bytes).unwrap();
        assert!(list(&mut store, &doc, Some(&block), &settings).unwrap()[0].current);
        let root = store.root.clone();
        drop(store);
        let mut store = Store::open(&root).unwrap();
        assert_eq!(read(&store, &id).unwrap(), bytes);
        let c = blocks::workspace(&mut store.db, &doc).unwrap().characters[0].clone();
        blocks::save_character(
            &mut store.db,
            blocks::Character {
                name: "Neuer Rollenname".into(),
                ..c.clone()
            },
        )
        .unwrap();
        assert!(list(&mut store, &doc, Some(&block), &settings).unwrap()[0].current);
        blocks::save_character(
            &mut store.db,
            blocks::Character {
                voice_id: "nova".into(),
                ..c
            },
        )
        .unwrap();
        assert!(!list(&mut store, &doc, Some(&block), &settings).unwrap()[0].current);
        assert!(store.db.execute("DELETE FROM audio_takes", []).is_err());
        export(&store, &id, &dir.path().join("audio.wav")).unwrap();
        assert_eq!(fs::read(dir.path().join("audio.wav")).unwrap(), bytes);
        assert!(export(&store, &id, &store.root.join("audio.wav")).is_err());
        let zip = dir.path().join("project.zip");
        crate::archive::project(&store, &zip).unwrap();
        let mut imported = crate::archive::import(&zip, &dir.path().join("imports")).unwrap();
        assert_eq!(read(&imported, &id).unwrap(), bytes);
        assert!(!list(&mut imported, &doc, Some(&block), &settings).unwrap()[0].current);
        let path: String = imported
            .db
            .query_row("SELECT path FROM audio_takes WHERE id=?1", [&id], |r| {
                r.get(0)
            })
            .unwrap();
        fs::write(imported.root.join(path), b"damaged").unwrap();
        assert!(read(&imported, &id).is_err());
        assert!(crate::archive::project(&imported, &dir.path().join("bad.zip")).is_err());
    }
    #[test]
    fn failed_take_transaction_removes_new_file_and_v5_migration_keeps_text() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, doc, block, settings) = example(dir.path());
        let input = block_input(&mut store, &doc, &block, &settings).unwrap();
        assert!(save(&mut store, "missing", Some(&block), &input, &sample()).is_err());
        assert_eq!(fs::read_dir(store.root.join("audio")).unwrap().count(), 0);
        store.db.execute_batch("DROP TABLE audio_originals; DROP TABLE audio_takes; UPDATE projects SET schema_version=5; PRAGMA user_version=5;").unwrap();
        let root = store.root.clone();
        drop(store);
        let mut reopened = Store::open(&root).unwrap();
        assert_eq!(
            reopened.project().unwrap().documents[0].working_text,
            "Grüße 👋\n\nGuten Abend."
        );
        assert!(
            list(&mut reopened, &doc, Some(&block), &settings)
                .unwrap()
                .is_empty()
        );
        assert_eq!(fs::read_dir(root.join("backups")).unwrap().count(), 1);
    }
    fn mock_server(response: Vec<u8>, status: &str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let status = status.to_string();
        let handle = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 8192];
            loop {
                let n = socket.read(&mut buffer).unwrap();
                assert!(n > 0);
                request.extend_from_slice(&buffer[..n]);
                if let Some(end) = request.windows(4).position(|b| b == b"\r\n\r\n") {
                    let header = String::from_utf8_lossy(&request[..end]);
                    let length = header
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length: ")
                                .and_then(|s| s.parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            socket.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",response.len()).as_bytes()).unwrap();
            socket.write_all(&response).unwrap();
            String::from_utf8(request).unwrap()
        });
        (base, handle)
    }
    #[test]
    fn openai_and_eleven_http_adapters_send_effective_settings_and_real_wav() {
        for provider in ["OpenAI", "OpenRouter", "ElevenLabs"] {
            let (base, server) = mock_server(
                if provider != "ElevenLabs" {
                    sample()
                } else {
                    vec![0; 4800]
                },
                "200 OK",
            );
            let mut input = input(&base, provider);
            input.pace = 1.1;
            if provider == "OpenRouter" {
                input.model = "mistralai/voxtral-mini-tts-2603".into();
                input.voice_id = "en_paul_neutral".into();
                input.format = Some("mp3".into());
            }
            if provider == "OpenAI" {
                input.direction = "Ruhig sprechen".into()
            }
            let bytes =
                tauri::async_runtime::block_on(render_with_key(&input, "test-key")).unwrap();
            assert_eq!(wav(&bytes, false, 0).unwrap().1, 350);
            let request = server.join().unwrap();
            if provider != "ElevenLabs" {
                assert!(request.starts_with("POST /v1/audio/speech "));
                assert!(request.contains("Bearer test-key"));
                assert!(request.contains("\"speed\":1.1"));
                if provider == "OpenAI" {
                    assert!(request.contains("Ruhig sprechen"));
                }
                if provider == "OpenRouter" {
                    assert!(request.contains("mistralai/voxtral-mini-tts-2603"));
                    assert!(request.contains("en_paul_neutral"));
                    assert!(request.contains("\"response_format\":\"mp3\""));
                }
            } else {
                assert!(
                    request.starts_with("POST /v1/text-to-speech/coral?output_format=pcm_24000 ")
                );
                assert!(request.contains("xi-api-key: test-key"));
                assert!(request.contains("voice_settings"));
            }
        }
        let (base, server) = mock_server(b"secret provider body".to_vec(), "401 Unauthorized");
        let error =
            tauri::async_runtime::block_on(render_with_key(&input(&base, "OpenAI"), "test-key"))
                .unwrap_err();
        assert!(error.contains("TTS-Key"));
        assert!(!error.contains("secret provider body"));
        server.join().unwrap();
        let (base, server) = mock_server(b"<html>bad</html>".to_vec(), "200 OK");
        assert!(
            tauri::async_runtime::block_on(render_with_key(&input(&base, "OpenAI"), "test-key"))
                .is_err()
        );
        server.join().unwrap();
    }
    #[test]
    fn omnivoice_uses_openai_speech_payload_without_unsupported_instructions() {
        let (base, server) = mock_server(sample(), "200 OK");
        let mut input = input(&base, "OmniVoice");
        input.model = "omnivoice".into();
        input.voice_id = "voice_test".into();
        tauri::async_runtime::block_on(render_with_key(&input, "test-key")).unwrap();
        let request = server.join().unwrap();
        assert!(request.starts_with("POST /v1/audio/speech "));
        assert!(request.contains("Bearer test-key"));
        assert!(request.contains("\"model\":\"omnivoice\""));
        assert!(request.contains("\"voice\":\"voice_test\""));
        assert!(!request.contains("instructions"));
        input.direction = "Ruhig".into();
        assert!(input.validate().unwrap_err().contains("keine freie Regie"));
    }
}
