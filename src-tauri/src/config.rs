use crate::store::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    net::IpAddr,
    path::{Path, PathBuf},
};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TtsSettings {
    pub provider_name: String,
    pub base_url: String,
    pub model: String,
    pub voice_id: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TtsProfile {
    pub id: String,
    pub name: String,
    pub adapter: String,
    pub base_url: String,
    pub model: String,
    pub voice_id: String,
    pub format: String,
    pub tags: Vec<String>,
    #[serde(skip_deserializing)]
    pub has_key: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LlmProfile {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub model: String,
    #[serde(skip_deserializing)]
    pub has_key: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ThemeVersion {
    pub id: String,
    pub name: String,
    pub base_theme: String,
}
impl Default for TtsProfile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "OpenAI".into(),
            adapter: "openai".into(),
            base_url: "https://api.openai.com/v1".into(),
            model: "gpt-4o-mini-tts".into(),
            voice_id: "coral".into(),
            format: "wav".into(),
            tags: vec![],
            has_key: false,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub provider_name: String,
    pub base_url: String,
    pub model: String,
    pub llm_profiles: Vec<LlmProfile>,
    pub active_llm_profile_id: String,
    pub font_size: u16,
    pub line_height: f32,
    pub theme: String,
    pub theme_colors: BTreeMap<String, BTreeMap<String, String>>,
    pub theme_versions: Vec<ThemeVersion>,
    pub font_family: String,
    pub tts: TtsSettings,
    pub tts_profiles: Vec<TtsProfile>,
    pub archived_tts_profiles: Vec<TtsProfile>,
    #[serde(skip)]
    pub credentials_dir: PathBuf,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            provider_name: "Eigener Anbieter".into(),
            base_url: String::new(),
            model: String::new(),
            llm_profiles: Vec::new(),
            active_llm_profile_id: String::new(),
            font_size: 19,
            line_height: 1.9,
            theme: "paper".into(),
            theme_colors: BTreeMap::new(),
            theme_versions: Vec::new(),
            font_family: "serif".into(),
            tts: TtsSettings::default(),
            tts_profiles: Vec::new(),
            archived_tts_profiles: Vec::new(),
            credentials_dir: PathBuf::new(),
        }
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    #[serde(flatten)]
    pub settings: Settings,
    pub has_api_key: bool,
    pub has_tts_api_key: bool,
}
pub fn endpoint(base: &str, suffix: &str) -> Result<reqwest::Url> {
    let mut url =
        reqwest::Url::parse(base.trim()).map_err(|_| "Ungültige Basis-URL".to_string())?;
    let local = matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
    ) || url
        .host_str()
        .and_then(|host| host.trim_matches(['[', ']']).parse::<IpAddr>().ok())
        .is_some_and(|ip| match ip {
            IpAddr::V4(ip) => ip.is_private() || ip.is_link_local() || ip.is_loopback(),
            IpAddr::V6(ip) => {
                ip.is_unique_local() || ip.is_unicast_link_local() || ip.is_loopback()
            }
        });
    if (url.scheme() != "https" && !(url.scheme() == "http" && local))
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "Basis-URL braucht HTTPS (lokal auch HTTP), ohne Passwort, Query oder Fragment".into(),
        );
    }
    let path = format!("{}/{}", url.path().trim_end_matches('/'), suffix);
    url.set_path(&path);
    Ok(url)
}
pub fn load(data: &Path) -> Result<Settings> {
    let path = data.join("settings.json");
    let mut settings: Settings = if path.exists() {
        serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|_| "Einstellungsdatei ist ungültig")?
    } else {
        Settings::default()
    };
    settings.credentials_dir = data.into();
    if settings.llm_profiles.is_empty() && !settings.base_url.is_empty() {
        settings.llm_profiles.push(LlmProfile {
            id: "legacy-llm".into(),
            name: settings.provider_name.clone(),
            base_url: settings.base_url.clone(),
            model: settings.model.clone(),
            has_key: false,
        });
        settings.active_llm_profile_id = "legacy-llm".into();
    }
    if settings.tts_profiles.is_empty() && !settings.tts.base_url.is_empty() {
        settings.tts_profiles.push(TtsProfile {
            id: "legacy-tts".into(),
            name: settings.tts.provider_name.clone(),
            adapter: if settings.tts.provider_name == "ElevenLabs" {
                "elevenlabs"
            } else if settings.tts.provider_name == "OpenRouter"
                || reqwest::Url::parse(&settings.tts.base_url)
                    .ok()
                    .is_some_and(|url| url.host_str() == Some("openrouter.ai"))
            {
                "openrouter"
            } else {
                "openai"
            }
            .into(),
            base_url: settings.tts.base_url.clone(),
            model: settings.tts.model.clone(),
            voice_id: settings.tts.voice_id.clone(),
            format: "wav".into(),
            tags: vec![],
            has_key: false,
        });
    }
    Ok(settings)
}
fn account(base: &str, kind: &str) -> Result<String> {
    if kind.starts_with("profile:") || kind.starts_with("llm-profile:") {
        let url = endpoint(
            base,
            if kind.starts_with("llm-profile:") {
                "chat/completions"
            } else {
                "audio/speech"
            },
        )?;
        return Ok(format!(
            "{kind}-{:x}",
            Sha256::digest(url.as_str().as_bytes())
        ));
    }
    let url = endpoint(
        base,
        if kind == "llm" {
            "chat/completions"
        } else {
            "audio/speech"
        },
    )?;
    Ok(format!(
        "{kind}-{:x}",
        Sha256::digest(url.as_str().as_bytes())
    ))
}
fn keys(data: &Path) -> Result<BTreeMap<String, String>> {
    let path = data.join("keys.json");
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    if fs::symlink_metadata(&path)
        .map_err(|e| e.to_string())?
        .file_type()
        .is_symlink()
    {
        return Err("Keydatei darf kein symbolischer Link sein".into());
    }
    let bytes = fs::read(path).map_err(|_| "Lokale Keydatei nicht lesbar")?;
    if bytes.len() > 1024 * 1024 {
        return Err("Keydatei zu groß".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| "Lokale Keydatei ist beschädigt".into())
}
pub fn password(data: &Path, base: &str) -> Result<Option<String>> {
    password_kind(data, base, "llm")
}
pub fn active_llm_key(settings: &Settings) -> Result<Option<String>> {
    if let Some(p) = settings
        .llm_profiles
        .iter()
        .find(|p| p.id == settings.active_llm_profile_id)
    {
        let key = password_kind(
            &settings.credentials_dir,
            &p.base_url,
            &format!("llm-profile:{}", p.id),
        )?;
        if key.is_some() || p.id != "legacy-llm" {
            return Ok(key);
        }
    }
    password(&settings.credentials_dir, &settings.base_url)
}
pub fn password_kind(data: &Path, base: &str, kind: &str) -> Result<Option<String>> {
    Ok(keys(data)?.get(&account(base, kind)?).cloned())
}
pub fn save_key(
    data: &Path,
    base: &str,
    kind: &str,
    key: Option<String>,
    remove: bool,
) -> Result<()> {
    let key = key.filter(|k| !k.is_empty());
    if key
        .as_ref()
        .is_some_and(|k| remove || k.len() > 4096 || k.contains(['\n', '\r']))
    {
        return Err("Ungültiger API-Key".into());
    }
    if key.is_none() && !remove {
        return Ok(());
    }
    static KEY_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = KEY_WRITE.lock().map_err(|_| "Keydatei ist beschäftigt")?;
    let mut values = keys(data)?;
    let id = account(base, kind)?;
    if let Some(key) = key {
        values.insert(id, key);
    } else {
        values.remove(&id);
    }
    fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(data).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    file.write_all(&serde_json::to_vec(&values).map_err(|e| e.to_string())?)
        .and_then(|_| file.as_file().sync_all())
        .map_err(|_| "Keydatei konnte nicht gespeichert werden")?;
    file.persist(data.join("keys.json"))
        .map_err(|_| "Keydatei konnte nicht ersetzt werden")?;
    Ok(())
}
pub fn profile(settings: &Settings, id: &str) -> Result<TtsProfile> {
    settings
        .tts_profiles
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or("TTS-Profil fehlt. Einstellungen öffnen und Profil anlegen.".into())
}
pub fn archive_tts_profile(settings: &mut Settings, id: &str) -> Result<()> {
    let index = settings
        .tts_profiles
        .iter()
        .position(|p| p.id == id)
        .ok_or("TTS-Profil nicht gefunden")?;
    settings
        .archived_tts_profiles
        .push(settings.tts_profiles.remove(index));
    if id == "legacy-tts" {
        settings.tts = TtsSettings::default();
    }
    Ok(())
}
pub fn delete_tts_profile(settings: &mut Settings, id: &str) -> Result<TtsProfile> {
    let profile = settings
        .tts_profiles
        .iter()
        .position(|p| p.id == id)
        .map(|index| settings.tts_profiles.remove(index))
        .or_else(|| {
            settings
                .archived_tts_profiles
                .iter()
                .position(|p| p.id == id)
                .map(|index| settings.archived_tts_profiles.remove(index))
        })
        .ok_or("TTS-Profil nicht gefunden")?;
    if id == "legacy-tts" {
        settings.tts = TtsSettings::default();
    }
    Ok(profile)
}
pub fn profile_key(data: &Path, p: &TtsProfile) -> Result<Option<String>> {
    let own = password_kind(data, &p.base_url, &format!("profile:{}", p.id))?;
    if p.id == "legacy-tts" && own.is_none() {
        password_kind(data, &p.base_url, "tts")
    } else {
        Ok(own)
    }
}
pub fn validate_profile(p: &TtsProfile) -> Result<()> {
    if p.id.is_empty()
        || p.id.len() > 100
        || p.name.trim().is_empty()
        || p.name.len() > 100
        || !["openai", "openrouter", "elevenlabs", "omnivoice"].contains(&p.adapter.as_str())
    {
        return Err("Ungültiges TTS-Profil".into());
    }
    endpoint(&p.base_url, "models")?;
    if p.model.len() > 200
        || p.voice_id.len() > 200
        || !["wav", "pcm", "mp3", "flac"].contains(&p.format.as_str())
    {
        return Err("Ungültiges Modell, Stimme oder Audioformat".into());
    }
    if p.adapter == "elevenlabs" && p.format == "flac" {
        return Err("ElevenLabs: FLAC ist hier nicht verfügbar".into());
    }
    if p.tags.len() > 100
        || p.tags
            .iter()
            .any(|tag| tag.len() > 100 || !valid_audio_tag(tag))
    {
        return Err(
            "Audio-Tag muss z. B. <laugh>, [Befehl] oder <break time=\"1.0s\" /> sein".into(),
        );
    }
    Ok(())
}
pub fn valid_audio_tag(tag: &str) -> bool {
    if let Some(seconds) = tag
        .strip_prefix("<break time=\"")
        .and_then(|s| s.strip_suffix("s\" />"))
    {
        return seconds
            .parse::<f64>()
            .is_ok_and(|value| value.is_finite() && (0.1..=3.0).contains(&value));
    }
    if let Some(name) = tag.strip_prefix('<').and_then(|s| s.strip_suffix('>')) {
        return !name.is_empty()
            && name.chars().next().is_some_and(|c| c.is_alphabetic())
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
            && !name.ends_with(' ');
    }
    tag.starts_with('[')
        && tag.ends_with(']')
        && tag.len() >= 3
        && tag[1..tag.len() - 1]
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
}
fn entry_kind(base: &str, kind: &str) -> Result<keyring::Entry> {
    let url = endpoint(
        base,
        if kind == "llm" {
            "chat/completions"
        } else {
            "audio/speech"
        },
    )?;
    let account = format!("{kind}-{:x}", Sha256::digest(url.as_str().as_bytes()));
    keyring::Entry::new("de.audiobook.studio", &account)
        .map_err(|_| "System-Schlüsselbund ist nicht verfügbar".into())
}
pub fn import_legacy_keys(data: &Path) -> Result<usize> {
    let settings = load(data)?;
    let mut imported = 0;
    let mut endpoints = vec![(settings.base_url.clone(), "llm")];
    endpoints.push((settings.tts.base_url.clone(), "tts"));
    for p in &settings.tts_profiles {
        endpoints.push((p.base_url.clone(), "tts"));
    }
    for (base, kind) in endpoints {
        if base.is_empty() || password_kind(data, &base, kind)?.is_some() {
            continue;
        }
        match entry_kind(&base, kind)?.get_password() {
            Ok(key) => {
                save_key(data, &base, kind, Some(key), false)?;
                imported += 1;
            }
            Err(keyring::Error::NoEntry) => (),
            Err(_) => return Err(
                "Alten Key konnte der Schlüsselbund nicht freigeben. Alternativ Key neu eingeben."
                    .into(),
            ),
        }
    }
    Ok(imported)
}
pub fn view(mut settings: Settings) -> Result<SettingsView> {
    for p in &mut settings.llm_profiles {
        p.has_key = password_kind(
            &settings.credentials_dir,
            &p.base_url,
            &format!("llm-profile:{}", p.id),
        )?
        .is_some()
            || (p.id == "legacy-llm"
                && password(&settings.credentials_dir, &p.base_url)?.is_some());
    }
    let has_api_key = if settings.base_url.is_empty() {
        false
    } else {
        active_llm_key(&settings)?.is_some()
    };
    let has_tts_api_key = if settings.tts.base_url.is_empty() {
        false
    } else {
        password_kind(&settings.credentials_dir, &settings.tts.base_url, "tts")?.is_some()
    };
    for p in &mut settings.tts_profiles {
        p.has_key = profile_key(&settings.credentials_dir, p)?.is_some();
    }
    for p in &mut settings.archived_tts_profiles {
        p.has_key = false;
    }
    Ok(SettingsView {
        settings,
        has_api_key,
        has_tts_api_key,
    })
}
pub fn save(
    data: &Path,
    mut settings: Settings,
    api_key: Option<String>,
    remove_key: bool,
) -> Result<SettingsView> {
    if !(14..=30).contains(&settings.font_size)
        || !settings.line_height.is_finite()
        || !(1.3..=2.6).contains(&settings.line_height)
    {
        return Err("Ungültige Texteinstellungen".into());
    }
    if !["paper", "light", "dark"].contains(&settings.theme.as_str())
        && !settings
            .theme_versions
            .iter()
            .any(|v| v.id == settings.theme)
        || !["serif", "sans"].contains(&settings.font_family.as_str())
    {
        return Err("Unbekanntes Theme oder Schriftprofil".into());
    }
    if settings.theme_versions.len() > 100 {
        return Err("Höchstens 100 Theme-Versionen".into());
    }
    let mut theme_ids = std::collections::HashSet::new();
    for v in &settings.theme_versions {
        if v.id.is_empty()
            || v.id.len() > 100
            || !theme_ids.insert(&v.id)
            || ["paper", "light", "dark"].contains(&v.id.as_str())
            || v.name.trim().is_empty()
            || v.name.len() > 100
            || !["paper", "light", "dark"].contains(&v.base_theme.as_str())
        {
            return Err("Ungültige Theme-Version".into());
        }
    }
    for (theme, colors) in &settings.theme_colors {
        if !["paper", "light", "dark"].contains(&theme.as_str()) && !theme_ids.contains(theme) {
            return Err("Unbekanntes Farbprofil".into());
        }
        for (name, color) in colors {
            if ![
                "background",
                "paper",
                "sidebar",
                "ink",
                "muted",
                "line",
                "accent",
                "accentText",
                "accentHover",
                "button",
                "buttonText",
                "buttonHover",
                "selectedBg",
                "selectedText",
                "error",
                "success",
                "versions",
            ]
            .contains(&name.as_str())
                || color.len() != 7
                || !color.starts_with('#')
                || !color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
            {
                return Err("Farben müssen gültige Hex-Farben sein, z. B. #375e4b".into());
            }
        }
    }
    settings.tts.base_url = settings
        .tts
        .base_url
        .trim()
        .trim_end_matches('/')
        .to_string();
    if !settings.tts.base_url.is_empty() {
        endpoint(&settings.tts.base_url, "audio/speech")?;
    }
    if settings.tts.provider_name.len() > 100
        || settings.tts.model.len() > 200
        || settings.tts.voice_id.len() > 200
    {
        return Err("TTS-Konfiguration zu lang".into());
    }
    settings.base_url = settings.base_url.trim().trim_end_matches('/').to_string();
    settings.model = settings.model.trim().to_string();
    settings.provider_name = settings.provider_name.trim().to_string();
    if settings.provider_name.len() > 100 || settings.model.len() > 200 {
        return Err("Anbietername oder Modell-ID zu lang".into());
    }
    if !settings.base_url.is_empty() {
        endpoint(&settings.base_url, "chat/completions")?;
    }
    if settings.llm_profiles.len() > 100 {
        return Err("Höchstens 100 LLM-Profile".into());
    }
    let mut llm_ids = std::collections::HashSet::new();
    for p in &settings.llm_profiles {
        if p.id.is_empty()
            || p.id.len() > 100
            || !llm_ids.insert(&p.id)
            || p.name.trim().is_empty()
            || p.name.len() > 100
            || p.model.len() > 200
        {
            return Err("Ungültiges LLM-Profil".into());
        }
        endpoint(&p.base_url, "chat/completions")?;
    }
    if !settings.active_llm_profile_id.is_empty() {
        let active = settings
            .llm_profiles
            .iter()
            .find(|p| p.id == settings.active_llm_profile_id)
            .ok_or("Aktives LLM-Profil fehlt")?;
        settings.provider_name = active.name.clone();
        settings.base_url = active.base_url.clone();
        settings.model = active.model.clone();
    }
    let mut ids = std::collections::HashSet::new();
    if settings.tts_profiles.len() > 100 {
        return Err("Höchstens 100 TTS-Profile".into());
    }
    for p in &settings.tts_profiles {
        validate_profile(p)?;
        if !ids.insert(&p.id) {
            return Err("Doppelte TTS-Profil-ID".into());
        }
    }
    for p in &settings.archived_tts_profiles {
        validate_profile(p)?;
        if !ids.insert(&p.id) {
            return Err("Doppelte TTS-Profil-ID".into());
        }
    }
    let key_kind = if settings.active_llm_profile_id.is_empty()
        || settings.active_llm_profile_id == "legacy-llm"
    {
        "llm".to_string()
    } else {
        format!("llm-profile:{}", settings.active_llm_profile_id)
    };
    save_key(data, &settings.base_url, &key_kind, api_key, remove_key)?;
    settings.credentials_dir = data.into();
    fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let temp = data.join("settings.tmp");
    fs::write(
        &temp,
        serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    fs::rename(temp, data.join("settings.json")).map_err(|e| e.to_string())?;
    view(settings)
}
pub fn save_tts_key(data: &Path, base: &str, key: Option<String>, remove: bool) -> Result<()> {
    save_key(data, base, "tts", key, remove)
}
#[cfg(test)]
mod tests {
    #[test]
    fn libra_audio_tags_are_accepted_without_allowing_arbitrary_markup() {
        for tag in [
            "<laugh>",
            "<chuckle>",
            "<giggle>",
            "<snicker>",
            "<sigh>",
            "<gasp>",
            "<breath>",
            "<heavy breath>",
            "<exhales>",
            "<phew>",
            "<short pause>",
            "<long pause>",
            "<cough>",
            "<throat-clearing>",
            "<sneeze>",
            "<yawn>",
            "<sob>",
            "<cry>",
            "<whimper>",
            "<groan>",
            "<tsk>",
            "<shout>",
        ] {
            assert!(super::valid_audio_tag(tag), "{tag}");
        }
        for tag in [
            "<>",
            "<script src=x>",
            "<laugh><cry>",
            "<break time=\"9s\" />",
        ] {
            assert!(!super::valid_audio_tag(tag), "{tag}");
        }
    }
    use super::*;
    #[test]
    fn theme_colors_persist_independently_and_invalid_values_do_not_replace_settings() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = Settings::default();
        settings.theme_colors.insert(
            "paper".into(),
            BTreeMap::from([
                ("accent".into(), "#713bb8".into()),
                ("button".into(), "#d7cbea".into()),
            ]),
        );
        settings.theme_colors.insert(
            "dark".into(),
            BTreeMap::from([("accent".into(), "#F4B860".into())]),
        );
        save(dir.path(), settings.clone(), None, false).unwrap();
        assert_eq!(
            load(dir.path()).unwrap().theme_colors,
            settings.theme_colors
        );
        let before = fs::read(dir.path().join("settings.json")).unwrap();
        for invalid in ["red", "#123", "url(x)", "#GG0000"] {
            settings
                .theme_colors
                .get_mut("paper")
                .unwrap()
                .insert("accent".into(), invalid.into());
            assert!(save(dir.path(), settings.clone(), None, false).is_err());
            assert_eq!(fs::read(dir.path().join("settings.json")).unwrap(), before);
        }
        settings
            .theme_colors
            .get_mut("paper")
            .unwrap()
            .insert("accent".into(), "#123456".into());
        settings
            .theme_colors
            .get_mut("paper")
            .unwrap()
            .insert("unknown".into(), "#123456".into());
        assert!(save(dir.path(), settings, None, false).is_err());
    }
    #[test]
    fn local_keys_are_separate_private_and_not_in_settings() {
        let dir = tempfile::tempdir().unwrap();
        let base = "https://api.openai.com/v1";
        save_key(dir.path(), base, "llm", Some("test-llm".into()), false).unwrap();
        save_key(
            dir.path(),
            base,
            "profile:first",
            Some("test-one".into()),
            false,
        )
        .unwrap();
        save_key(
            dir.path(),
            base,
            "profile:second",
            Some("test-two".into()),
            false,
        )
        .unwrap();
        assert_eq!(
            password(dir.path(), base).unwrap().as_deref(),
            Some("test-llm")
        );
        assert_eq!(
            password_kind(dir.path(), base, "profile:first")
                .unwrap()
                .as_deref(),
            Some("test-one")
        );
        assert!(
            password_kind(dir.path(), "https://other.example/v1", "profile:first")
                .unwrap()
                .is_none()
        );
        save_key(dir.path(), base, "profile:first", None, false).unwrap();
        assert_eq!(
            password_kind(dir.path(), base, "profile:first")
                .unwrap()
                .as_deref(),
            Some("test-one")
        );
        save_key(dir.path(), base, "profile:first", None, true).unwrap();
        assert!(
            password_kind(dir.path(), base, "profile:first")
                .unwrap()
                .is_none()
        );
        save(dir.path(), Settings::default(), None, false).unwrap();
        assert!(
            !fs::read_to_string(dir.path().join("settings.json"))
                .unwrap()
                .contains("test-llm")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(dir.path().join("keys.json"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
    }
    #[test]
    fn thirty_profile_keys_survive_concurrent_saves_and_legacy_config_loads_without_keychain() {
        let dir = tempfile::tempdir().unwrap();
        let threads = (0..30)
            .map(|n| {
                let root = dir.path().to_path_buf();
                std::thread::spawn(move || {
                    save_key(
                        &root,
                        "https://api.openai.com/v1",
                        &format!("profile:{n}"),
                        Some(format!("local-test-{n}")),
                        false,
                    )
                    .unwrap()
                })
            })
            .collect::<Vec<_>>();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(keys(dir.path()).unwrap().len(), 30);
        fs::write(dir.path().join("settings.json"),r#"{"tts":{"providerName":"OpenAI","baseUrl":"https://api.openai.com/v1","model":"gpt-4o-mini-tts","voiceId":"nova"}}"#).unwrap();
        let settings = load(dir.path()).unwrap();
        assert_eq!(settings.tts_profiles[0].id, "legacy-tts");
        assert_eq!(settings.tts_profiles[0].voice_id, "nova");
        view(settings).unwrap();
    }
    #[test]
    fn legacy_settings_get_safe_defaults_without_changing_provider() {
        let raw = r#"{"providerName":"Mein Anbieter","baseUrl":"http://localhost:1234/v1","model":"mein-modell","fontSize":22,"lineHeight":1.7}"#;
        let settings: Settings = serde_json::from_str(raw).unwrap();
        assert_eq!(settings.provider_name, "Mein Anbieter");
        assert_eq!(settings.model, "mein-modell");
        assert_eq!(settings.theme, "paper");
        assert_eq!(settings.font_family, "serif");
        assert!(settings.tts.base_url.is_empty());
    }
    #[test]
    fn theme_and_tts_settings_serialize_without_credentials() {
        let settings = Settings {
            theme: "dark".into(),
            tts: TtsSettings {
                provider_name: "ElevenLabs".into(),
                base_url: "https://api.elevenlabs.io/v1".into(),
                model: "eleven_multilingual_v2".into(),
                voice_id: "voice-example".into(),
            },
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let restored: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.theme, "dark");
        assert_eq!(restored.tts.voice_id, "voice-example");
        assert!(!json.to_lowercase().contains("key"));
    }
    #[test]
    fn endpoints_do_not_leak_credentials_and_allow_local_servers() {
        assert!(endpoint("http://example.com/v1", "models").is_err());
        assert!(endpoint("http://8.8.8.8:8000/v1", "models").is_err());
        assert_eq!(
            endpoint("http://192.168.1.50:8000/v1", "audio/speech")
                .unwrap()
                .as_str(),
            "http://192.168.1.50:8000/v1/audio/speech"
        );
        assert!(endpoint("https://user:secret@example.com/v1", "models").is_err());
        assert!(endpoint("https://example.com/v1?api_key=secret", "models").is_err());
        assert_eq!(
            endpoint("http://localhost:1234/v1/", "chat/completions")
                .unwrap()
                .as_str(),
            "http://localhost:1234/v1/chat/completions"
        );
    }
    #[test]
    fn defaults_and_display_settings_roundtrip_without_keys() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = load(dir.path()).unwrap();
        s.font_size = 23;
        save(dir.path(), s, None, false).unwrap();
        assert_eq!(load(dir.path()).unwrap().font_size, 23);
        let raw = fs::read_to_string(dir.path().join("settings.json")).unwrap();
        assert!(!raw.contains("apiKey"));
    }
    #[test]
    fn multiple_llm_profiles_keep_separate_keys_and_active_selection() {
        let dir = tempfile::tempdir().unwrap();
        let base = "https://api.openai.com/v1";
        let settings = Settings {
            llm_profiles: vec![
                LlmProfile {
                    id: "first".into(),
                    name: "Erster".into(),
                    base_url: base.into(),
                    model: "one".into(),
                    has_key: false,
                },
                LlmProfile {
                    id: "second".into(),
                    name: "Zweiter".into(),
                    base_url: base.into(),
                    model: "two".into(),
                    has_key: false,
                },
            ],
            active_llm_profile_id: "first".into(),
            ..Settings::default()
        };
        save(dir.path(), settings, Some("first-key".into()), false).unwrap();
        let mut settings = load(dir.path()).unwrap();
        settings.active_llm_profile_id = "second".into();
        save(dir.path(), settings, Some("second-key".into()), false).unwrap();
        let mut settings = load(dir.path()).unwrap();
        assert_eq!(
            active_llm_key(&settings).unwrap().as_deref(),
            Some("second-key")
        );
        settings.active_llm_profile_id = "first".into();
        assert_eq!(
            active_llm_key(&settings).unwrap().as_deref(),
            Some("first-key")
        );
    }
    #[test]
    fn custom_theme_and_archived_tts_profile_survive_settings_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = Settings {
            theme: "custom-night".into(),
            ..Settings::default()
        };
        settings.theme_versions.push(ThemeVersion {
            id: "custom-night".into(),
            name: "Mein Nachtmodus".into(),
            base_theme: "dark".into(),
        });
        settings.theme_colors.insert(
            "custom-night".into(),
            BTreeMap::from([("accent".into(), "#123456".into())]),
        );
        let archived = TtsProfile {
            id: "retired".into(),
            voice_id: "voice-history".into(),
            ..TtsProfile::default()
        };
        settings.archived_tts_profiles.push(archived);
        save(dir.path(), settings, None, false).unwrap();
        let restored = load(dir.path()).unwrap();
        assert_eq!(restored.theme_versions[0].name, "Mein Nachtmodus");
        assert_eq!(restored.theme_colors["custom-night"]["accent"], "#123456");
        assert_eq!(restored.archived_tts_profiles[0].voice_id, "voice-history");
    }
    #[test]
    fn archiving_tts_profile_keeps_its_settings_without_an_active_entry() {
        let mut settings = Settings {
            tts_profiles: vec![TtsProfile {
                id: "retired".into(),
                name: "Früherer Sprecher".into(),
                voice_id: "old-voice".into(),
                tags: vec!["[laughs]".into()],
                ..TtsProfile::default()
            }],
            ..Settings::default()
        };
        archive_tts_profile(&mut settings, "retired").unwrap();
        assert!(settings.tts_profiles.is_empty());
        assert_eq!(settings.archived_tts_profiles[0].name, "Früherer Sprecher");
        assert_eq!(settings.archived_tts_profiles[0].voice_id, "old-voice");
        assert_eq!(settings.archived_tts_profiles[0].tags, ["[laughs]"]);
    }
    #[test]
    fn deleting_tts_profile_removes_active_or_archived_configuration() {
        let mut settings = Settings {
            tts_profiles: vec![TtsProfile {
                id: "active".into(),
                ..TtsProfile::default()
            }],
            archived_tts_profiles: vec![TtsProfile {
                id: "archived".into(),
                ..TtsProfile::default()
            }],
            ..Settings::default()
        };
        assert_eq!(
            delete_tts_profile(&mut settings, "active").unwrap().id,
            "active"
        );
        assert!(settings.tts_profiles.is_empty());
        assert_eq!(
            delete_tts_profile(&mut settings, "archived").unwrap().id,
            "archived"
        );
        assert!(settings.archived_tts_profiles.is_empty());
        assert!(delete_tts_profile(&mut settings, "missing").is_err());
    }
}
