use crate::{audio, config, store::Result};
use reqwest::{
    Client,
    multipart::{Form, Part},
};
use serde::Deserialize;
use std::{path::Path, time::Duration};

#[derive(Deserialize)]
struct CreatedVoice {
    id: String,
    name: String,
}
pub struct CloneInput {
    pub name: String,
    pub file_name: String,
    pub audio_bytes: Vec<u8>,
    pub ref_text: Option<String>,
    pub language: Option<String>,
}

fn connection(
    data: &Path,
    settings: &config::Settings,
    profile_id: &str,
) -> Result<(Client, config::TtsProfile, String)> {
    let profile = config::profile(settings, profile_id)?;
    if profile.adapter != "omnivoice" {
        return Err("Dieses Profil ist kein OmniVoice-Profil".into());
    }
    let key = config::profile_key(data, &profile)?
        .filter(|key| !key.is_empty())
        .ok_or("OmniVoice-API-Key fehlt im TTS-Profil")?;
    let client = Client::builder()
        .timeout(Duration::from_secs(300))
        .connect_timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "OmniVoice-Verbindung konnte nicht vorbereitet werden")?;
    Ok((client, profile, key))
}

async fn created(response: reqwest::Response) -> Result<audio::Voice> {
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "OmniVoice antwortet mit HTTP {}. API-Key, Audiodatei und Einstellungen prüfen.",
            status.as_u16()
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > 128 * 1024)
    {
        return Err("OmniVoice-Antwort zu groß".into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|_| "OmniVoice-Antwort unterbrochen")?;
    if bytes.len() > 128 * 1024 {
        return Err("OmniVoice-Antwort zu groß".into());
    }
    let voice: CreatedVoice =
        serde_json::from_slice(&bytes).map_err(|_| "OmniVoice liefert ungültige Stimmdaten")?;
    if voice.id.is_empty() {
        return Err("OmniVoice liefert keine Voice-ID".into());
    }
    Ok(audio::Voice {
        id: voice.id,
        name: voice.name,
        supported_voices: vec![],
    })
}

pub async fn create(
    data: &Path,
    settings: &config::Settings,
    profile_id: &str,
    input: CloneInput,
) -> Result<audio::Voice> {
    let CloneInput {
        name,
        file_name,
        audio_bytes,
        ref_text,
        language,
    } = input;
    if name.trim().is_empty() || name.chars().count() > 100 {
        return Err("Stimmname muss 1–100 Zeichen haben".into());
    }
    if audio_bytes.is_empty() || audio_bytes.len() > 20 * 1024 * 1024 {
        return Err("Referenz-Audio muss 1 Byte bis 20 MiB groß sein".into());
    }
    let ext = file_name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if !["wav", "mp3", "flac"].contains(&ext.as_str()) {
        return Err("Referenz-Audio muss WAV, MP3 oder FLAC sein".into());
    }
    let (client, profile, key) = connection(data, settings, profile_id)?;
    let mut form = Form::new().text("name", name.trim().to_owned()).part(
        "audio",
        Part::bytes(audio_bytes).file_name(format!("reference.{ext}")),
    );
    if let Some(ref_text) = ref_text.filter(|text| !text.trim().is_empty()) {
        if ref_text.chars().count() > 4096 {
            return Err("Referenztext ist zu lang".into());
        }
        form = form.text("ref_text", ref_text);
    } else {
        form = form.text("transcribe", "true");
    }
    if let Some(language) = language.filter(|value| !value.trim().is_empty()) {
        form = form.text("language", language);
    }
    created(
        client
            .post(config::endpoint(&profile.base_url, "voices")?)
            .bearer_auth(key)
            .multipart(form)
            .send()
            .await
            .map_err(|_| "OmniVoice für Stimmerstellung nicht erreichbar")?,
    )
    .await
}

pub async fn design(
    data: &Path,
    settings: &config::Settings,
    profile_id: &str,
    name: String,
    instruct: String,
    preview_text: String,
    language: Option<String>,
) -> Result<audio::Voice> {
    if name.trim().is_empty()
        || name.chars().count() > 100
        || instruct.trim().is_empty()
        || instruct.chars().count() > 500
        || preview_text.trim().is_empty()
        || preview_text.chars().count() > 300
    {
        return Err("Name, Stimmbeschreibung oder Vorschautext ungültig".into());
    }
    let (client, profile, key) = connection(data, settings, profile_id)?;
    created(client.post(config::endpoint(&profile.base_url, "voices/design")?).bearer_auth(key).json(&serde_json::json!({"name":name.trim(),"instruct":instruct.trim(),"preview_text":preview_text.trim(),"language":language.filter(|v| !v.trim().is_empty())})).send().await.map_err(|_| "OmniVoice für Voice Design nicht erreichbar")?).await
}

pub async fn delete(
    data: &Path,
    settings: &config::Settings,
    profile_id: &str,
    voice_id: &str,
) -> Result<()> {
    if !voice_id.starts_with("voice_") || voice_id.len() > 100 {
        return Err("Ungültige OmniVoice-ID".into());
    }
    let (client, profile, key) = connection(data, settings, profile_id)?;
    let mut url = config::endpoint(&profile.base_url, "voices")?;
    url.path_segments_mut()
        .map_err(|_| "Ungültige OmniVoice-URL")?
        .push(voice_id);
    let response = client
        .delete(url)
        .bearer_auth(key)
        .send()
        .await
        .map_err(|_| "OmniVoice für Löschen nicht erreichbar")?;
    if response.status() != reqwest::StatusCode::NO_CONTENT {
        return Err(format!(
            "OmniVoice antwortet mit HTTP {} beim Löschen",
            response.status().as_u16()
        ));
    }
    Ok(())
}

pub async fn rename(
    data: &Path,
    settings: &config::Settings,
    profile_id: &str,
    voice_id: &str,
    name: &str,
) -> Result<audio::Voice> {
    if !voice_id.starts_with("voice_")
        || voice_id.len() > 100
        || name.trim().is_empty()
        || name.chars().count() > 100
    {
        return Err("Ungültige Stimme oder neuer Name".into());
    }
    let (client, profile, key) = connection(data, settings, profile_id)?;
    let mut url = config::endpoint(&profile.base_url, "voices")?;
    url.path_segments_mut()
        .map_err(|_| "Ungültige OmniVoice-URL")?
        .push(voice_id);
    created(
        client
            .patch(url)
            .bearer_auth(key)
            .json(&serde_json::json!({"name":name.trim()}))
            .send()
            .await
            .map_err(|_| "OmniVoice für Umbenennen nicht erreichbar")?,
    )
    .await
}

pub async fn preview(
    data: &Path,
    settings: &config::Settings,
    profile_id: &str,
    voice_id: &str,
) -> Result<Vec<u8>> {
    if !voice_id.starts_with("voice_") || voice_id.len() > 100 {
        return Err("Ungültige OmniVoice-ID".into());
    }
    let (client, profile, key) = connection(data, settings, profile_id)?;
    let mut url = config::endpoint(&profile.base_url, "voices")?;
    url.path_segments_mut()
        .map_err(|_| "Ungültige OmniVoice-URL")?
        .push(voice_id)
        .push("preview");
    let response = client
        .get(url)
        .bearer_auth(key)
        .send()
        .await
        .map_err(|_| "OmniVoice-Vorschau nicht erreichbar")?;
    if !response.status().is_success() {
        return Err(format!(
            "OmniVoice antwortet mit HTTP {} bei der Vorschau",
            response.status().as_u16()
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > 20 * 1024 * 1024)
    {
        return Err("OmniVoice-Vorschau zu groß".into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|_| "OmniVoice-Vorschau unterbrochen")?;
    if bytes.len() > 20 * 1024 * 1024 || !bytes.starts_with(b"RIFF") {
        return Err("OmniVoice lieferte keine gültige WAV-Vorschau".into());
    }
    Ok(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    #[test]
    fn clone_and_design_use_authenticated_server_endpoints() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for id in ["voice_cloned", "voice_designed"] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = Vec::new();
                loop {
                    let mut chunk = [0u8; 8192];
                    let n = socket.read(&mut chunk).unwrap();
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&chunk[..n]);
                    if let Some(end) = request.windows(4).position(|window| window == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&request[..end]);
                        let length = headers
                            .lines()
                            .find_map(|line| {
                                line.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .and_then(|v| v.trim().parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        if request.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                let body = format!("{{\"id\":\"{id}\",\"name\":\"Anna\"}}");
                socket.write_all(format!("HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).unwrap();
                requests.push(String::from_utf8_lossy(&request).into_owned());
            }
            requests
        });
        let dir = tempfile::tempdir().unwrap();
        let profile = config::TtsProfile {
            id: "local".into(),
            adapter: "omnivoice".into(),
            base_url: base_url.clone(),
            model: "omnivoice".into(),
            ..Default::default()
        };
        config::save_key(
            dir.path(),
            &base_url,
            "profile:local",
            Some("test-key".into()),
            false,
        )
        .unwrap();
        let settings = config::Settings {
            tts_profiles: vec![profile],
            credentials_dir: dir.path().into(),
            ..Default::default()
        };
        let cloned = tauri::async_runtime::block_on(create(
            dir.path(),
            &settings,
            "local",
            CloneInput {
                name: "Anna".into(),
                file_name: "clip.wav".into(),
                audio_bytes: b"RIFFtest".to_vec(),
                ref_text: None,
                language: Some("de".into()),
            },
        ))
        .unwrap();
        assert_eq!(cloned.id, "voice_cloned");
        let designed = tauri::async_runtime::block_on(design(
            dir.path(),
            &settings,
            "local",
            "Anna".into(),
            "female, low pitch".into(),
            "Guten Abend.".into(),
            Some("de".into()),
        ))
        .unwrap();
        assert_eq!(designed.id, "voice_designed");
        let requests = server.join().unwrap();
        assert!(requests[0].starts_with("POST /v1/voices "));
        assert!(
            requests[0]
                .to_ascii_lowercase()
                .contains("authorization: bearer test-key")
        );
        assert!(requests[0].contains("name=\"transcribe\""));
        assert!(requests[0].contains("reference.wav"));
        assert!(requests[1].starts_with("POST /v1/voices/design "));
        assert!(requests[1].contains("female, low pitch"));
    }
}
