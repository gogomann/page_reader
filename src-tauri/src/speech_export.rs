use crate::{
    audio,
    store::{Result, Store},
    timeline,
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

fn err(value: impl std::fmt::Display) -> String {
    value.to_string()
}

pub fn safe_name(name: &str) -> String {
    let value = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:<>\"|?*".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect::<String>();
    let value = value.trim_matches([' ', '.']);
    if value.is_empty() {
        "Hörbuch".into()
    } else {
        value.into()
    }
}

fn destination(store: &Store, folder: &Path) -> Result<PathBuf> {
    let target = fs::canonicalize(folder).map_err(err)?;
    if !target.is_dir() {
        return Err("Bitte einen Exportordner wählen".into());
    }
    if target.starts_with(&store.root)
        || target
            .ancestors()
            .any(|p| p.join("project.sqlite3").is_file())
    {
        return Err("Export bitte außerhalb der internen Projektordner speichern".into());
    }
    Ok(target)
}

fn encoder() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let mut paths =
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect::<Vec<_>>();
    if cfg!(target_os = "macos") {
        paths.extend([
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ]);
    }
    paths
        .into_iter()
        .map(|p| p.join(name))
        .find(|p| p.is_file())
}

pub fn export_active(
    store: &mut Store,
    doc: &str,
    folder: &Path,
    format: &str,
) -> Result<Vec<String>> {
    if !["wav", "mp3", "flac"].contains(&format) {
        return Err("Exportformat muss WAV, MP3 oder FLAC sein".into());
    }
    let folder = destination(store, folder)?;
    let prefix = safe_name(&crate::catalog::display_name(&store.project()?));
    let items = timeline::clips(store, doc)?
        .into_iter()
        .filter(|c| c.kind == "speech" && c.take_id.is_some())
        .collect::<Vec<_>>();
    if items.is_empty() {
        return Err("Keine aktiven Stimmen für diesen Text vorhanden".into());
    }
    let targets = items
        .iter()
        .map(|c| {
            folder.join(format!(
                "{prefix}_{}_Stimme.{format}",
                c.label.replace(' ', "")
            ))
        })
        .collect::<Vec<_>>();
    if targets.iter().any(|p| fs::symlink_metadata(p).is_ok()) {
        return Err("Mindestens eine Exportdatei existiert bereits. Wähle einen leeren Ordner, damit nichts überschrieben wird".into());
    }
    let ffmpeg = if format == "wav" {
        None
    } else {
        Some(encoder().ok_or(
            "MP3/FLAC-Export benötigt ffmpeg. Bitte ffmpeg installieren und erneut versuchen",
        )?)
    };
    let staging = tempfile::tempdir_in(&folder).map_err(err)?;
    let mut staged = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let bytes = audio::read(
            store,
            item.take_id.as_deref().ok_or("Aktive Aufnahme fehlt")?,
        )?;
        let wav = staging.path().join(format!("{index}.wav"));
        fs::write(&wav, bytes).map_err(err)?;
        if let Some(ref program) = ffmpeg {
            let encoded = staging.path().join(format!("{index}.{format}"));
            let mut cmd = Command::new(program);
            cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
                .arg(&wav);
            if format == "mp3" {
                cmd.args(["-codec:a", "libmp3lame", "-q:a", "2"]);
            } else {
                cmd.args(["-codec:a", "flac"]);
            }
            let result = cmd.arg(&encoded).output().map_err(err)?;
            if !result.status.success()
                || !encoded.is_file()
                || fs::metadata(&encoded).map_err(err)?.len() == 0
            {
                return Err(format!(
                    "{} konnte nicht als {} exportiert werden: {}",
                    item.label,
                    format.to_uppercase(),
                    String::from_utf8_lossy(&result.stderr)
                ));
            }
            staged.push(encoded);
        } else {
            staged.push(wav);
        }
    }
    let mut created = Vec::new();
    let publish = (|| -> Result<()> {
        for (source, target) in staged.iter().zip(&targets) {
            let mut input = fs::File::open(source).map_err(err)?;
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(target)
                .map_err(err)?;
            created.push(target.clone());
            std::io::copy(&mut input, &mut output).map_err(err)?;
            output
                .flush()
                .and_then(|_| output.sync_all())
                .map_err(err)?;
        }
        Ok(())
    })();
    if let Err(error) = publish {
        for path in &created {
            let _ = fs::remove_file(path);
        }
        return Err(error);
    }
    Ok(targets
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{audio::Input, blocks};

    #[test]
    fn exports_only_active_takes_with_safe_book_and_block_names_without_overwrite() {
        let root = tempfile::tempdir().unwrap();
        let mut store =
            crate::catalog::create_from_text(&root.path().join("projects"), "Mein: Buch", "Hallo")
                .unwrap();
        let doc = store.project().unwrap().documents[0].id.clone();
        let block = blocks::workspace(&mut store.db, &doc).unwrap().blocks[0]
            .block
            .id
            .clone();
        let input = Input {
            provider: "OpenAI".into(),
            base_url: "https://api.openai.com/v1".into(),
            model: "gpt-4o-mini-tts".into(),
            voice_id: "coral".into(),
            text: "Hallo".into(),
            direction: String::new(),
            pace: 1.,
            pause_ms: 0,
            profile_id: None,
            profile_name: None,
            format: None,
            selection: None,
            scope: None,
        };
        let mut wav = std::io::Cursor::new(Vec::new());
        {
            let mut writer = hound::WavWriter::new(
                &mut wav,
                hound::WavSpec {
                    channels: 1,
                    sample_rate: 48000,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                },
            )
            .unwrap();
            for _ in 0..4800 {
                writer.write_sample(500i16).unwrap();
            }
            writer.finalize().unwrap();
        }
        let wav = wav.into_inner();
        let active = crate::audio::save(&mut store, &doc, Some(&block), &input, &wav).unwrap();
        let mut inactive_wav = wav.clone();
        inactive_wav[44] = 0;
        inactive_wav[45] = 0;
        let inactive =
            crate::audio::save(&mut store, &doc, Some(&block), &input, &inactive_wav).unwrap();
        assert_ne!(active, inactive);
        let folder = root.path().join("export");
        fs::create_dir(&folder).unwrap();
        let files = export_active(&mut store, &doc, &folder, "wav").unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(
            Path::new(&files[0]).file_name().unwrap(),
            "Mein- Buch_Block0001_Stimme.wav"
        );
        assert_eq!(fs::read(&files[0]).unwrap(), wav);
        assert!(export_active(&mut store, &doc, &folder, "wav").is_err());
        assert_eq!(fs::read(&files[0]).unwrap(), wav);
        assert!(export_active(&mut store, &doc, &folder, "ogg").is_err());
        let internal = store.root.clone();
        assert!(export_active(&mut store, &doc, &internal, "wav").is_err());
        if encoder().is_some() {
            let mp3 = export_active(&mut store, &doc, &folder, "mp3").unwrap();
            let encoded = fs::read(&mp3[0]).unwrap();
            assert!(!encoded.is_empty());
            assert!(!encoded.starts_with(b"RIFF"));
            let flac = export_active(&mut store, &doc, &folder, "flac").unwrap();
            assert!(fs::read(&flac[0]).unwrap().starts_with(b"fLaC"));
        }
    }
}
