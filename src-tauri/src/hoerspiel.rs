use crate::{figure_script::ScriptBlock, store::Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Stdio},
};

const ADAPTER: &str = include_str!("../python/hoerspiel.py");
const ENGINE: &str = include_str!("../python/sprecher.py");
const NAMES: &str = include_str!("../python/namen.csv");

#[derive(Deserialize, Serialize)]
pub struct HoerspielScript {
    pub blocks: Vec<ScriptBlock>,
    pub figures: Vec<String>,
    pub genders: BTreeMap<String, String>,
}

// Aus dem Finder gestartete Apps haben nur einen kurzen PATH.
fn python() -> Command {
    let found = [
        "/opt/homebrew/bin/python3",
        "/usr/local/bin/python3",
        "/usr/bin/python3",
    ]
    .into_iter()
    .find(|path| std::path::Path::new(path).exists());
    Command::new(found.unwrap_or(if cfg!(windows) { "python" } else { "python3" }))
}

pub fn convert(text: &str, figures: &[String]) -> Result<HoerspielScript> {
    let request = serde_json::json!({
        "engine": ENGINE, "names": NAMES, "text": text, "figures": figures
    })
    .to_string();
    let mut child = python()
        .args(["-I", "-X", "utf8", "-c", ADAPTER])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Python 3 wurde nicht gefunden: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("Python-Eingabe fehlt")?;
    stdin
        .write_all(request.as_bytes())
        .map_err(|e| e.to_string())?;
    drop(stdin);
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "Sprecher-Erkennung fehlgeschlagen: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_speech_tags_as_muted_blocks_in_source_order() {
        let text = "Anna trat ein.\n\n„Ich warte“, sagte der Wirt leise.";
        let script = convert(text, &[]).unwrap();
        let mut cursor = 0;
        for block in &script.blocks {
            cursor += text[cursor..].find(&block.text).unwrap() + block.text.len();
        }
        assert!(script.blocks.iter().any(|b| b.speaker == "Wirt" && !b.skip));
        assert!(script.blocks.iter().any(|b| b.text.contains("sagte") && b.skip));
    }
}
