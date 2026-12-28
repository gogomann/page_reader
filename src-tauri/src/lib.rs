mod analysis;
mod archive;
mod audio;
mod blocks;
mod catalog;
mod config;
mod epub;
mod figure_script;
mod history;
mod hoerspiel;
mod navigation;
mod omnivoice;
mod pdf_cleanup;
mod speech_export;
mod store;
mod timeline;
mod undo;
mod voice_library;
use std::{fs, path::PathBuf, sync::Mutex};
use store::{Project, Result, Store};
use tauri::{Manager, State};
use uuid::Uuid;

#[derive(Default)]
struct AppState(Mutex<Option<Store>>);
fn remember(app: &tauri::AppHandle, root: &std::path::Path) -> Result<()> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let path = data.join("last-project.json");
    let temp = data.join("last-project.tmp");
    fs::write(&temp, serde_json::to_vec(root).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    fs::rename(temp, path).map_err(|e| e.to_string())
}
fn activate(app: &tauri::AppHandle, state: &AppState, store: Store) -> Result<Project> {
    let project = store.project()?;
    catalog::remember(
        &app.path().app_data_dir().map_err(|e| e.to_string())?,
        &project,
    )?;
    remember(app, &store.root)?;
    *state.0.lock().map_err(|e| e.to_string())? = Some(store);
    Ok(project)
}
#[tauri::command]
fn create_project(
    app: tauri::AppHandle,
    state: State<AppState>,
    parent: String,
    name: String,
) -> Result<Project> {
    let parent = fs::canonicalize(parent).map_err(|e| e.to_string())?;
    let root = parent.join(format!("page-reader-{}", Uuid::new_v4()));
    activate(&app, &state, Store::create(&root, &name)?)
}
#[tauri::command]
fn quick_start(app: tauri::AppHandle, state: State<AppState>) -> Result<Project> {
    let parent = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("projects");
    fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    activate(
        &app,
        &state,
        Store::create(
            &parent.join(Uuid::new_v4().to_string()),
            "Unbenanntes Projekt",
        )?,
    )
}
#[tauri::command]
fn open_project(app: tauri::AppHandle, state: State<AppState>, path: String) -> Result<Project> {
    activate(&app, &state, Store::open(&PathBuf::from(path))?)
}
#[tauri::command]
fn restore_project(app: tauri::AppHandle, state: State<AppState>) -> Result<Option<Project>> {
    let last = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("last-project.json");
    if !last.exists() {
        return Ok(None);
    }
    let root: PathBuf = serde_json::from_slice(&fs::read(last).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    activate(&app, &state, Store::open(&root)?).map(Some)
}
#[tauri::command]
fn list_projects(app: tauri::AppHandle) -> Result<Vec<catalog::Summary>> {
    catalog::list(&app.path().app_data_dir().map_err(|e| e.to_string())?)
}
#[tauri::command]
fn create_text_project(
    app: tauri::AppHandle,
    state: State<AppState>,
    name: String,
    text: String,
    author: Option<String>,
    source_citation: Option<String>,
    publication_year: Option<i64>,
) -> Result<Project> {
    let parent = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("projects");
    let mut store = catalog::create_from_text(&parent, &name, &text)?;
    let document_id = store.project()?.documents[0].id.clone();
    store.save_metadata(
        &document_id,
        author.as_deref().unwrap_or_default(),
        source_citation.as_deref().unwrap_or_default(),
        publication_year,
    )?;
    activate(&app, &state, store)
}
#[tauri::command]
fn create_empty_project(
    app: tauri::AppHandle,
    state: State<AppState>,
    name: String,
    parent: Option<String>,
) -> Result<Project> {
    let parent = if let Some(path) = parent {
        fs::canonicalize(path).map_err(|e| e.to_string())?
    } else {
        let path = data_dir(&app)?.join("projects");
        fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        path
    };
    activate(
        &app,
        &state,
        Store::create(&parent.join(format!("page-reader-{}", Uuid::new_v4())), &name)?,
    )
}
#[tauri::command]
fn rename_project(
    app: tauri::AppHandle,
    state: State<AppState>,
    path: String,
    name: String,
) -> Result<Project> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let root = fs::canonicalize(path).map_err(|e| e.to_string())?;
    let mut other;
    let store = if guard.as_ref().is_some_and(|s| s.root == root) {
        guard.as_mut().unwrap()
    } else {
        other = Store::open(&root)?;
        &mut other
    };
    store.rename(&name)?;
    let project = store.project()?;
    catalog::remember(&data_dir(&app)?, &project)?;
    Ok(project)
}
#[tauri::command]
fn delete_project(app: tauri::AppHandle, state: State<AppState>, path: String) -> Result<()> {
    let data = data_dir(&app)?;
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    if guard
        .as_ref()
        .is_some_and(|s| s.root == std::path::Path::new(&path))
    {
        *guard = None;
        let _ = fs::remove_file(data.join("last-project.json"));
    }
    catalog::discard(&data, &path)
}
#[tauri::command]
fn show_project_folder(app: tauri::AppHandle, path: String) -> Result<()> {
    let root = fs::canonicalize(path).map_err(|e| e.to_string())?;
    if !catalog::list(&data_dir(&app)?)?
        .iter()
        .any(|p| p.available && std::path::Path::new(&p.path) == root)
    {
        return Err("Projektordner ist nicht registriert".into());
    }
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(root.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn export_text(
    state: State<AppState>,
    document_id: String,
    expected_revision: i64,
    path: String,
) -> Result<String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    archive::text(
        guard.as_ref().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        expected_revision,
        &PathBuf::from(path),
    )
}
#[tauri::command]
fn export_project(state: State<AppState>, path: String) -> Result<String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    archive::project(
        guard.as_ref().ok_or("Kein Projekt geöffnet")?,
        &PathBuf::from(path),
    )
}
#[tauri::command]
fn import_project_archive(
    app: tauri::AppHandle,
    state: State<AppState>,
    path: String,
) -> Result<Project> {
    let parent = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("projects");
    activate(
        &app,
        &state,
        archive::import(&PathBuf::from(path), &parent)?,
    )
}
#[tauri::command]
fn import_text(
    state: State<AppState>,
    title: String,
    text: String,
    author: Option<String>,
    source_citation: Option<String>,
    publication_year: Option<i64>,
) -> Result<Project> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_mut().ok_or("Kein Projekt geöffnet")?;
    let document_id = store.import_bytes(&title, text.as_bytes())?;
    store.save_metadata(
        &document_id,
        author.as_deref().unwrap_or_default(),
        source_citation.as_deref().unwrap_or_default(),
        publication_year,
    )?;
    store.project()
}
#[tauri::command]
fn save_document_metadata(
    state: State<AppState>,
    document_id: String,
    author: String,
    source_citation: String,
    publication_year: Option<i64>,
) -> Result<Project> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_mut().ok_or("Kein Projekt geöffnet")?;
    store.save_metadata(&document_id, &author, &source_citation, publication_year)?;
    store.project()
}
#[tauri::command]
fn import_txt(state: State<AppState>, path: String) -> Result<Project> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_mut().ok_or("Kein Projekt geöffnet")?;
    store.import_file(&PathBuf::from(path))?;
    store.project()
}
#[tauri::command]
async fn get_block_structure(
    state: State<'_, AppState>,
    document_id: String,
    revision: i64,
) -> Result<epub::Structure> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .ok_or("Kein Projekt geöffnet")?
        .block_structure(&document_id, revision)
}
#[tauri::command]
async fn get_source_structure(
    state: State<'_, AppState>,
    document_id: String,
) -> Result<epub::Structure> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .ok_or("Kein Projekt geöffnet")?
        .source_structure(&document_id)
}
#[tauri::command]
async fn inspect_pdf_repeats(
    state: State<'_, AppState>,
    document_id: String,
    expected_revision: i64,
    selected_line: Option<String>,
) -> Result<Vec<pdf_cleanup::Candidate>> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    pdf_cleanup::inspect(
        guard.as_ref().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        expected_revision,
        selected_line.as_deref(),
    )
}
#[tauri::command]
async fn exclude_pdf_repeats(
    state: State<'_, AppState>,
    document_id: String,
    expected_revision: i64,
    candidate_ids: Vec<String>,
    selected_line: Option<String>,
) -> Result<Project> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_mut().ok_or("Kein Projekt geöffnet")?;
    pdf_cleanup::apply(
        store,
        &document_id,
        expected_revision,
        &candidate_ids,
        selected_line.as_deref(),
    )?;
    store.project()
}
#[tauri::command]
fn save_document(
    state: State<AppState>,
    document_id: String,
    expected_revision: i64,
    text: String,
) -> Result<i64> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard
        .as_mut()
        .ok_or("Kein Projekt geöffnet")?
        .save(&document_id, expected_revision, &text)
}

#[tauri::command]
fn save_original_document(
    state: State<AppState>,
    document_id: String,
    expected_revision: i64,
    text: String,
) -> Result<Project> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_mut().ok_or("Kein Projekt geöffnet")?;
    store.save_original(&document_id, expected_revision, &text)?;
    store.project()
}

fn data_dir(app: &tauri::AppHandle) -> Result<PathBuf> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}
#[tauri::command]
fn get_settings(app: tauri::AppHandle) -> Result<config::SettingsView> {
    config::view(config::load(&data_dir(&app)?)?)
}
#[tauri::command]
fn save_settings(
    app: tauri::AppHandle,
    settings: config::Settings,
    api_key: Option<String>,
    remove_key: bool,
    tts_api_key: Option<String>,
    remove_tts_key: Option<bool>,
) -> Result<config::SettingsView> {
    config::save_tts_key(
        &data_dir(&app)?,
        &settings.tts.base_url,
        tts_api_key,
        remove_tts_key.unwrap_or(false),
    )?;
    config::save(&data_dir(&app)?, settings, api_key, remove_key)
}
#[tauri::command]
fn key_status(
    app: tauri::AppHandle,
    base_url: String,
    kind: String,
    profile_id: Option<String>,
) -> Result<bool> {
    if kind != "llm" && kind != "tts" {
        return Err("Unbekannter Anbietertyp".into());
    }
    if base_url.is_empty() {
        return Ok(false);
    }
    let scoped = if kind == "llm" {
        profile_id.map(|id| format!("llm-profile:{id}"))
    } else {
        None
    };
    Ok(config::password_kind(
        &data_dir(&app)?,
        &base_url,
        scoped.as_deref().unwrap_or(&kind),
    )?
    .is_some())
}
#[tauri::command]
fn import_legacy_keys(app: tauri::AppHandle) -> Result<config::SettingsView> {
    let data = data_dir(&app)?;
    config::import_legacy_keys(&data)?;
    config::view(config::load(&data)?)
}
#[tauri::command]
fn save_tts_profile(
    app: tauri::AppHandle,
    profile: config::TtsProfile,
    api_key: Option<String>,
    remove_key: bool,
) -> Result<config::SettingsView> {
    config::validate_profile(&profile)?;
    let data = data_dir(&app)?;
    let mut settings = config::load(&data)?;
    config::save_key(
        &data,
        &profile.base_url,
        &format!("profile:{}", profile.id),
        api_key,
        remove_key,
    )?;
    if let Some(p) = settings
        .tts_profiles
        .iter_mut()
        .find(|p| p.id == profile.id)
    {
        *p = profile;
    } else {
        settings.tts_profiles.push(profile);
    }
    config::save(&data, settings, None, false)
}
#[tauri::command]
fn reveal_tts_profile_key(app: tauri::AppHandle, profile_id: String) -> Result<Option<String>> {
    let data = data_dir(&app)?;
    let settings = config::load(&data)?;
    config::profile_key(&data, &config::profile(&settings, &profile_id)?)
}
#[tauri::command]
fn remove_tts_profile(app: tauri::AppHandle, profile_id: String) -> Result<config::SettingsView> {
    let data = data_dir(&app)?;
    let mut settings = config::load(&data)?;
    config::archive_tts_profile(&mut settings, &profile_id)?;
    config::save(&data, settings, None, false)
}
#[tauri::command]
fn delete_tts_profile(app: tauri::AppHandle, profile_id: String) -> Result<config::SettingsView> {
    let data = data_dir(&app)?;
    let mut settings = config::load(&data)?;
    let profile = config::delete_tts_profile(&mut settings, &profile_id)?;
    let saved = config::save(&data, settings, None, false)?;
    config::save_key(
        &data,
        &profile.base_url,
        &format!("profile:{}", profile.id),
        None,
        true,
    )?;
    if profile.id == "legacy-tts" {
        config::save_tts_key(&data, &profile.base_url, None, true)?;
    }
    Ok(saved)
}
#[tauri::command]
fn remove_llm_profile(app: tauri::AppHandle, profile_id: String) -> Result<config::SettingsView> {
    let data = data_dir(&app)?;
    let mut settings = config::load(&data)?;
    let index = settings
        .llm_profiles
        .iter()
        .position(|p| p.id == profile_id)
        .ok_or("LLM-Profil nicht gefunden")?;
    let removed = settings.llm_profiles.remove(index);
    if settings.active_llm_profile_id == profile_id {
        settings.active_llm_profile_id = settings
            .llm_profiles
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_default();
        if settings.active_llm_profile_id.is_empty() {
            settings.provider_name.clear();
            settings.base_url.clear();
            settings.model.clear();
        }
    }
    let result = config::save(&data, settings, None, false)?;
    let kind = if profile_id == "legacy-llm" {
        "llm".to_string()
    } else {
        format!("llm-profile:{profile_id}")
    };
    config::save_key(&data, &removed.base_url, &kind, None, true)?;
    Ok(result)
}
#[tauri::command]
async fn test_provider(app: tauri::AppHandle) -> Result<String> {
    analysis::test(&config::load(&data_dir(&app)?)?).await
}
#[tauri::command]
async fn list_models(app: tauri::AppHandle) -> Result<Vec<String>> {
    analysis::models(&config::load(&data_dir(&app)?)?).await
}
#[tauri::command]
fn list_suggestions(state: State<AppState>, document_id: String) -> Result<Vec<store::Suggestion>> {
    state
        .0
        .lock()
        .map_err(|e| e.to_string())?
        .as_ref()
        .ok_or("Kein Projekt geöffnet")?
        .suggestions(&document_id)
}
#[tauri::command]
async fn check_spelling(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    document_id: String,
    start_byte: Option<usize>,
    end_byte: Option<usize>,
    grammar: Option<bool>,
) -> Result<Vec<store::Suggestion>> {
    let (root, text, revision) = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        let store = guard.as_ref().ok_or("Kein Projekt geöffnet")?;
        let (text, revision) = store.analysis_input(&document_id)?;
        (store.root.clone(), text, revision)
    };
    let settings = config::load(&data_dir(&app)?)?;
    let scope = analysis::Scope {
        start: start_byte,
        end: end_byte,
        grammar: grammar.unwrap_or(false),
    };
    let (_, scoped_text) = scope.text(&text)?;
    let candidates = analysis::check(&settings, scoped_text, scope.grammar).await?;
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_mut().ok_or("Kein Projekt geöffnet")?;
    if store.root != root {
        return Err("Projekt wurde während der Prüfung gewechselt".into());
    }
    store.add_scoped_suggestions(
        &document_id,
        revision,
        &candidates,
        &settings.provider_name,
        &settings.model,
        &scope,
    )
}
#[tauri::command]
async fn translate_original(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    document_id: String,
    expected_revision: i64,
    source_language: String,
) -> Result<String> {
    let (root, text) = {
        let guard = state.0.lock().map_err(|e| e.to_string())?;
        let store = guard.as_ref().ok_or("Kein Projekt geöffnet")?;
        let document = store
            .project()?
            .documents
            .into_iter()
            .find(|document| document.id == document_id)
            .ok_or("Dokument nicht gefunden")?;
        if document.revision != expected_revision {
            return Err(
                "Text wurde zwischenzeitlich geändert. Bitte Übersetzung erneut starten.".into(),
            );
        }
        (store.root.clone(), document.original_text)
    };
    let settings = config::load(&data_dir(&app)?)?;
    let translated = analysis::translate_to_german(&settings, &text, &source_language).await?;
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_ref().ok_or("Kein Projekt geöffnet")?;
    if store.root != root {
        return Err("Projekt wurde während der Übersetzung gewechselt".into());
    }
    let current = store
        .project()?
        .documents
        .into_iter()
        .find(|document| document.id == document_id)
        .ok_or("Dokument nicht gefunden")?;
    if current.revision != expected_revision || current.original_text != text {
        return Err(
            "Original wurde während der Übersetzung geändert. Ergebnis wurde nicht eingesetzt."
                .into(),
        );
    }
    Ok(translated)
}
#[tauri::command]
async fn assign_script_speakers(
    app: tauri::AppHandle,
    blocks: Vec<analysis::ScriptBlockInput>,
    figures: Vec<String>,
) -> Result<Vec<analysis::SpeakerAssignment>> {
    let settings = config::load(&data_dir(&app)?)?;
    analysis::assign_script_speakers(&settings, &blocks, &figures).await
}
#[tauri::command]
async fn convert_hoerspiel_script(
    text: String,
    figures: Vec<String>,
) -> Result<hoerspiel::HoerspielScript> {
    tauri::async_runtime::spawn_blocking(move || hoerspiel::convert(&text, &figures))
        .await
        .map_err(|e| e.to_string())?
}
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DecisionResult {
    project: Project,
    suggestions: Vec<store::Suggestion>,
    document_id: String,
}
#[tauri::command]
fn decide_suggestion(
    state: State<AppState>,
    suggestion_id: String,
    accept: bool,
) -> Result<DecisionResult> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_mut().ok_or("Kein Projekt geöffnet")?;
    let document_id = store.decide_suggestion(&suggestion_id, accept)?;
    Ok(DecisionResult {
        project: store.project()?,
        suggestions: store.suggestions(&document_id)?,
        document_id,
    })
}
#[tauri::command]
fn get_block_workspace(state: State<AppState>, document_id: String) -> Result<blocks::Workspace> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    blocks::open_workspace(
        &mut guard.as_mut().ok_or("Kein Projekt geöffnet")?.db,
        &document_id,
    )
}
#[tauri::command]
fn edit_blocks(
    state: State<AppState>,
    document_id: String,
    expected_generation: i64,
    expected_revision: i64,
    operation: blocks::Edit,
) -> Result<blocks::Workspace> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    blocks::edit_store(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        expected_generation,
        expected_revision,
        operation,
    )
}
#[tauri::command]
fn save_character(
    state: State<AppState>,
    document_id: String,
    character: blocks::Character,
) -> Result<blocks::Workspace> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let db = &mut guard.as_mut().ok_or("Kein Projekt geöffnet")?.db;
    blocks::save_character(db, character)?;
    blocks::workspace(db, &document_id)
}
fn ensure_document(db: &rusqlite::Connection, document_id: &str) -> Result<()> {
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM documents WHERE id=?1)",
            [document_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if exists {
        Ok(())
    } else {
        Err("Dokument nicht gefunden".into())
    }
}
#[tauri::command]
fn get_project_characters(
    state: State<AppState>,
    document_id: String,
) -> Result<Vec<blocks::Character>> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    let db = &guard.as_ref().ok_or("Kein Projekt geöffnet")?.db;
    ensure_document(db, &document_id)?;
    blocks::characters(db)
}
#[tauri::command]
fn save_project_character(
    state: State<AppState>,
    document_id: String,
    character: blocks::Character,
) -> Result<Vec<blocks::Character>> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let db = &mut guard.as_mut().ok_or("Kein Projekt geöffnet")?.db;
    ensure_document(db, &document_id)?;
    blocks::save_character(db, character)?;
    blocks::characters(db)
}
#[tauri::command]
fn get_figure_script(
    state: State<AppState>,
    document_id: String,
) -> Result<figure_script::ScriptState> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    figure_script::load(
        &guard.as_ref().ok_or("Kein Projekt geöffnet")?.db,
        &document_id,
    )
}
#[tauri::command]
fn save_figure_script(
    state: State<AppState>,
    document_id: String,
    expected_revision: i64,
    blocks: Vec<figure_script::ScriptBlock>,
) -> Result<figure_script::ScriptState> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    figure_script::save(
        &guard.as_ref().ok_or("Kein Projekt geöffnet")?.db,
        &document_id,
        expected_revision,
        blocks,
    )
}
#[tauri::command]
fn set_figure_script_view(
    state: State<AppState>,
    document_id: String,
    view: String,
) -> Result<figure_script::ScriptState> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    figure_script::select_view(
        &guard.as_ref().ok_or("Kein Projekt geöffnet")?.db,
        &document_id,
        &view,
    )
}
#[tauri::command]
fn apply_figure_script_to_blocks(
    state: State<AppState>,
    document_id: String,
    expected_revision: i64,
) -> Result<blocks::Workspace> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let db = &mut guard.as_mut().ok_or("Kein Projekt geöffnet")?.db;
    ensure_document(db, &document_id)?;
    blocks::apply_figure_script(db, &document_id, expected_revision)
}
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn render_audio(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    document_id: String,
    block_id: Option<String>,
    character: Option<blocks::Character>,
    preview_text: Option<String>,
    selection: Option<(usize, usize)>,
    expected_generation: Option<i64>,
    expected_revision: Option<i64>,
) -> Result<String> {
    let settings = config::load(&data_dir(&app)?)?;
    let (root, input) = {
        let mut guard = state.0.lock().map_err(|e| e.to_string())?;
        let store = guard.as_mut().ok_or("Kein Projekt geöffnet")?;
        store.analysis_input(&document_id)?;
        let input = if let Some(id) = block_id.as_ref() {
            if selection.is_some() || expected_generation.is_some() || expected_revision.is_some() {
                let w = blocks::workspace(&mut store.db, &document_id)?;
                if expected_generation != Some(w.generation)
                    || expected_revision != Some(w.current_revision)
                {
                    return Err("Text oder Blöcke geändert. Bitte erneut markieren.".into());
                }
            }
            audio::block_input_with_selection(store, &document_id, id, &settings, selection)?
        } else {
            let text = preview_text.ok_or("Probetext fehlt")?;
            if text.chars().count() > 1000 {
                return Err("Hörprobe auf 1.000 Zeichen begrenzen".into());
            }
            audio::Input::voice(&settings, &character.ok_or("Stimme fehlt")?, text)?
        };
        (store.root.clone(), input.without_control_markers())
    };
    let bytes = audio::render(&data_dir(&app)?, &settings, &input).await?;
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_mut().ok_or("Kein Projekt geöffnet")?;
    if root != store.root {
        return Err("Projekt während der Vertonung gewechselt".into());
    }
    if block_id.is_some() && (expected_generation.is_some() || expected_revision.is_some()) {
        let workspace = blocks::workspace(&mut store.db, &document_id)?;
        if expected_generation != Some(workspace.generation)
            || expected_revision != Some(workspace.current_revision)
        {
            return Err(
                "Text oder Blöcke während der Vertonung geändert. Bitte erneut starten.".into(),
            );
        }
    }
    audio::save_rendered(store, &document_id, block_id.as_deref(), &input, &bytes)
}
#[tauri::command]
fn get_voice_library(app: tauri::AppHandle) -> Result<voice_library::Library> {
    voice_library::load(&data_dir(&app)?)
}
#[tauri::command]
fn save_voice_info(
    app: tauri::AppHandle,
    voice: voice_library::Voice,
) -> Result<voice_library::Library> {
    let data = data_dir(&app)?;
    voice_library::save_voice(&data, &config::load(&data)?, voice)
}
#[tauri::command]
fn save_voice_sample_text(app: tauri::AppHandle, text: String) -> Result<voice_library::Library> {
    voice_library::save_text(&data_dir(&app)?, text)
}
#[tauri::command]
async fn render_voice_sample(
    app: tauri::AppHandle,
    profile_id: String,
    voice_id: String,
    text: String,
) -> Result<voice_library::Library> {
    let data = data_dir(&app)?;
    let settings = config::load(&data)?;
    let input = voice_library::input(&settings, &profile_id, &voice_id, text)?;
    let rendered = audio::render(&data, &settings, &input).await?;
    voice_library::save_sample(&data, &input, &rendered)
}
#[tauri::command]
fn save_voice_preset(
    app: tauri::AppHandle,
    preset: voice_library::Preset,
) -> Result<voice_library::Library> {
    let data = data_dir(&app)?;
    voice_library::save_preset(&data, &config::load(&data)?, preset)
}
#[tauri::command]
fn delete_voice_preset(app: tauri::AppHandle, preset_id: String) -> Result<voice_library::Library> {
    voice_library::delete_preset(&data_dir(&app)?, &preset_id)
}
#[tauri::command]
fn import_legacy_voice_presets(app: tauri::AppHandle) -> Result<voice_library::Library> {
    voice_library::import_legacy_presets(&data_dir(&app)?)
}
#[tauri::command]
async fn render_voice_preset_sample(
    app: tauri::AppHandle,
    preset_id: String,
    text: String,
) -> Result<voice_library::Library> {
    let data = data_dir(&app)?;
    let settings = config::load(&data)?;
    let library = voice_library::load(&data)?;
    let preset = library
        .presets
        .iter()
        .find(|p| p.id == preset_id)
        .ok_or("Voice-Profil nicht gefunden")?;
    let input = voice_library::preset_input(&settings, preset, text)?;
    let rendered = audio::render(&data, &settings, &input).await?;
    voice_library::save_sample_for_preset(&data, &input, &rendered, Some(preset_id))
}
#[tauri::command]
fn read_voice_sample(app: tauri::AppHandle, sample_id: String) -> Result<tauri::ipc::Response> {
    Ok(tauri::ipc::Response::new(voice_library::read_sample(
        &data_dir(&app)?,
        &sample_id,
    )?))
}
#[tauri::command]
fn list_audio(
    app: tauri::AppHandle,
    state: State<AppState>,
    document_id: String,
    block_id: Option<String>,
) -> Result<Vec<audio::Take>> {
    let settings = config::load(&data_dir(&app)?)?;
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    audio::list(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        block_id.as_deref(),
        &settings,
    )
}
#[tauri::command]
fn list_document_audio(
    app: tauri::AppHandle,
    state: State<AppState>,
    document_id: String,
) -> Result<Vec<audio::Take>> {
    let settings = config::load(&data_dir(&app)?)?;
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    audio::list_document(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        &settings,
    )
}
#[tauri::command]
fn activate_audio(
    state: State<AppState>,
    document_id: String,
    block_id: String,
    take_id: String,
) -> Result<()> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    audio::activate(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        &block_id,
        &take_id,
    )
}
#[tauri::command]
fn delete_audio(state: State<AppState>, take_id: String) -> Result<()> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    audio::delete(guard.as_mut().ok_or("Kein Projekt geöffnet")?, &take_id)
}
#[tauri::command]
fn delete_voice_sample(app: tauri::AppHandle, sample_id: String) -> Result<voice_library::Library> {
    voice_library::delete_sample(&data_dir(&app)?, &sample_id)
}
#[tauri::command]
fn export_timeline(state: State<AppState>, document_id: String, path: String) -> Result<String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    audio::export_timeline(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        &PathBuf::from(path),
    )
}
#[tauri::command]
fn export_active_voices(
    state: State<AppState>,
    document_id: String,
    folder: String,
    format: String,
) -> Result<Vec<String>> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    speech_export::export_active(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        &PathBuf::from(folder),
        &format,
    )
}
#[tauri::command]
fn get_timeline_clips(state: State<AppState>, document_id: String) -> Result<Vec<timeline::Clip>> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    timeline::clips(guard.as_mut().ok_or("Kein Projekt geöffnet")?, &document_id)
}
#[tauri::command]
fn move_timeline_clip(
    state: State<AppState>,
    document_id: String,
    clip_id: String,
    start_ms: i64,
) -> Result<Vec<timeline::Clip>> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    timeline::move_clip(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        &clip_id,
        start_ms,
    )
}
#[tauri::command]
fn move_timeline_clips(
    state: State<AppState>,
    document_id: String,
    clip_ids: Vec<String>,
    delta_ms: i64,
) -> Result<Vec<timeline::Clip>> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    timeline::move_clips(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        &clip_ids,
        delta_ms,
    )
}
#[tauri::command]
fn pack_timeline_clips(
    state: State<AppState>,
    document_id: String,
    gap_ms: Option<u32>,
) -> Result<Vec<timeline::Clip>> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    timeline::pack_clips(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        gap_ms.unwrap_or(0),
    )
}
#[tauri::command]
fn set_timeline_sound_gain(
    state: State<AppState>,
    document_id: String,
    clip_id: String,
    gain_percent: i64,
) -> Result<Vec<timeline::Clip>> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    timeline::set_sound_gain(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        &clip_id,
        gain_percent,
    )
}
#[tauri::command]
fn copy_timeline_clip(
    state: State<AppState>,
    document_id: String,
    clip_id: String,
) -> Result<Vec<timeline::Clip>> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    timeline::copy_clip(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        &clip_id,
    )
}
#[tauri::command]
fn remove_timeline_clip(
    state: State<AppState>,
    document_id: String,
    clip_id: String,
) -> Result<Vec<timeline::Clip>> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    timeline::remove_clip(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        &clip_id,
    )
}
#[tauri::command]
fn upload_timeline_sound(
    state: State<AppState>,
    document_id: String,
    path: String,
    at_ms: i64,
) -> Result<Vec<timeline::Clip>> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    timeline::upload_sound(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        &PathBuf::from(path),
        at_ms,
    )
}
#[tauri::command]
fn plan_sound_conversion(path: String) -> Result<audio::SoundConversionPlan> {
    audio::sound_conversion_plan(&PathBuf::from(path))
}
#[tauri::command]
fn convert_sound_file(path: String, output_path: String) -> Result<String> {
    audio::convert_sound_file(&PathBuf::from(path), &PathBuf::from(output_path))
}
#[tauri::command]
fn list_sound_snippets(state: State<AppState>, document_id: String) -> Result<Vec<audio::Snippet>> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    audio::snippets(guard.as_ref().ok_or("Kein Projekt geöffnet")?, &document_id)
}
#[tauri::command]
fn add_sound_snippet(
    state: State<AppState>,
    document_id: String,
    block_id: String,
    path: String,
    position: String,
) -> Result<audio::Snippet> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    audio::add_snippet(
        guard.as_mut().ok_or("Kein Projekt geöffnet")?,
        &document_id,
        &block_id,
        &PathBuf::from(path),
        &position,
    )
}
#[tauri::command]
fn read_sound_snippet(state: State<AppState>, snippet_id: String) -> Result<tauri::ipc::Response> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(audio::read_snippet(
        guard.as_ref().ok_or("Kein Projekt geöffnet")?,
        &snippet_id,
    )?))
}
#[tauri::command]
fn delete_sound_snippet(state: State<AppState>, snippet_id: String) -> Result<()> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    audio::delete_snippet(guard.as_mut().ok_or("Kein Projekt geöffnet")?, &snippet_id)
}
#[tauri::command]
fn read_audio(state: State<AppState>, take_id: String) -> Result<tauri::ipc::Response> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(audio::read(
        guard.as_ref().ok_or("Kein Projekt geöffnet")?,
        &take_id,
    )?))
}
#[tauri::command]
fn export_audio(state: State<AppState>, take_id: String, path: String) -> Result<String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    audio::export(
        guard.as_ref().ok_or("Kein Projekt geöffnet")?,
        &take_id,
        &PathBuf::from(path),
    )
}
#[tauri::command]
fn export_audio_original(state: State<AppState>, take_id: String, path: String) -> Result<String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    audio::export_original(
        guard.as_ref().ok_or("Kein Projekt geöffnet")?,
        &take_id,
        &PathBuf::from(path),
    )
}
#[tauri::command]
async fn list_tts_voices(
    app: tauri::AppHandle,
    profile_id: Option<String>,
) -> Result<Vec<audio::Voice>> {
    let data = data_dir(&app)?;
    let settings = config::load(&data)?;
    let voices = audio::voices(&settings, profile_id.as_deref()).await?;
    if let Some(id) = profile_id {
        voice_library::sync_catalog(&data, &config::profile(&settings, &id)?, &voices)?;
    }
    Ok(voices)
}
#[tauri::command]
async fn list_tts_models(app: tauri::AppHandle, profile_id: String) -> Result<Vec<audio::Voice>> {
    audio::models(&config::load(&data_dir(&app)?)?, &profile_id).await
}
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TtsProbe {
    models: Vec<audio::Voice>,
    voices: Vec<audio::Voice>,
    model_error: Option<String>,
    voice_error: Option<String>,
}
#[tauri::command]
async fn test_tts_profile(
    app: tauri::AppHandle,
    profile: config::TtsProfile,
    api_key: Option<String>,
    remove_key: bool,
) -> Result<TtsProbe> {
    config::validate_profile(&profile)?;
    let data = data_dir(&app)?;
    let mut settings = config::load(&data)?;
    settings.tts_profiles.retain(|p| p.id != profile.id);
    settings.tts_profiles.push(profile.clone());
    let key = api_key.as_deref().filter(|v| !v.is_empty());
    let use_stored = !remove_key && key.is_none();
    let (models, model_error) =
        match audio::models_with_key(&settings, &profile.id, key, use_stored).await {
            Ok(v) => (v, None),
            Err(e) => (vec![], Some(e)),
        };
    let (voices, voice_error) =
        match audio::voices_with_key(&settings, Some(&profile.id), key, use_stored).await {
            Ok(v) => (v, None),
            Err(e) => (vec![], Some(e)),
        };
    Ok(TtsProbe {
        models,
        voices,
        model_error,
        voice_error,
    })
}
#[tauri::command]
async fn create_omnivoice_voice(
    app: tauri::AppHandle,
    profile_id: String,
    name: String,
    file_name: String,
    audio_bytes: Vec<u8>,
    ref_text: Option<String>,
    language: Option<String>,
) -> Result<audio::Voice> {
    let data = data_dir(&app)?;
    let settings = config::load(&data)?;
    omnivoice::create(
        &data,
        &settings,
        &profile_id,
        omnivoice::CloneInput {
            name,
            file_name,
            audio_bytes,
            ref_text,
            language,
        },
    )
    .await
}
#[tauri::command]
async fn design_omnivoice_voice(
    app: tauri::AppHandle,
    profile_id: String,
    name: String,
    instruct: String,
    preview_text: String,
    language: Option<String>,
) -> Result<audio::Voice> {
    let data = data_dir(&app)?;
    let settings = config::load(&data)?;
    omnivoice::design(
        &data,
        &settings,
        &profile_id,
        name,
        instruct,
        preview_text,
        language,
    )
    .await
}
#[tauri::command]
async fn delete_omnivoice_voice(
    app: tauri::AppHandle,
    profile_id: String,
    voice_id: String,
) -> Result<()> {
    let data = data_dir(&app)?;
    omnivoice::delete(&data, &config::load(&data)?, &profile_id, &voice_id).await
}
#[tauri::command]
async fn rename_omnivoice_voice(
    app: tauri::AppHandle,
    profile_id: String,
    voice_id: String,
    name: String,
) -> Result<audio::Voice> {
    let data = data_dir(&app)?;
    omnivoice::rename(&data, &config::load(&data)?, &profile_id, &voice_id, &name).await
}
#[tauri::command]
async fn preview_omnivoice_voice(
    app: tauri::AppHandle,
    profile_id: String,
    voice_id: String,
) -> Result<tauri::ipc::Response> {
    let data = data_dir(&app)?;
    Ok(tauri::ipc::Response::new(
        omnivoice::preview(&data, &config::load(&data)?, &profile_id, &voice_id).await?,
    ))
}
#[tauri::command]
fn list_changes(state: State<AppState>, document_id: String) -> Result<Vec<history::Change>> {
    state
        .0
        .lock()
        .map_err(|e| e.to_string())?
        .as_ref()
        .ok_or("Kein Projekt geöffnet")?
        .changes(&document_id)
}
#[tauri::command]
fn restore_version(
    state: State<AppState>,
    document_id: String,
    expected_revision: i64,
    change_id: String,
    version_index: usize,
) -> Result<DecisionResult> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_mut().ok_or("Kein Projekt geöffnet")?;
    store.restore_version(&document_id, expected_revision, &change_id, version_index)?;
    Ok(DecisionResult {
        project: store.project()?,
        suggestions: store.suggestions(&document_id)?,
        document_id,
    })
}
#[tauri::command]
fn save_cursor(
    state: State<AppState>,
    document_id: String,
    expected_revision: i64,
    start_byte: usize,
    end_byte: usize,
) -> Result<()> {
    state
        .0
        .lock()
        .map_err(|e| e.to_string())?
        .as_ref()
        .ok_or("Kein Projekt geöffnet")?
        .save_cursor(&document_id, expected_revision, start_byte, end_byte)
}
#[tauri::command]
fn get_cursor(state: State<AppState>, document_id: String) -> Result<Option<navigation::Cursor>> {
    state
        .0
        .lock()
        .map_err(|e| e.to_string())?
        .as_ref()
        .ok_or("Kein Projekt geöffnet")?
        .cursor(&document_id)
}
#[tauri::command]
fn validate_search_hit(
    state: State<AppState>,
    document_id: String,
    expected_revision: i64,
    start_byte: usize,
    end_byte: usize,
    change_id: Option<String>,
) -> Result<()> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_ref().ok_or("Kein Projekt geöffnet")?;
    let (text, revision) = store.analysis_input(&document_id)?;
    if revision != expected_revision
        || start_byte > end_byte
        || !text.is_char_boundary(start_byte)
        || !text.is_char_boundary(end_byte)
    {
        return Err("Text geändert. Bitte erneut suchen.".into());
    }
    if let Some(id) = change_id
        && !store
            .changes(&document_id)?
            .iter()
            .any(|c| c.id == id && c.start_byte == start_byte && c.end_byte == end_byte)
    {
        return Err("Änderung nicht mehr zuordenbar. Bitte erneut suchen.".into());
    }
    Ok(())
}
#[tauri::command]
fn search_project(
    state: State<AppState>,
    query: String,
    changes_only: bool,
    case_sensitive: bool,
) -> Result<navigation::Search> {
    navigation::search(
        state
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .as_ref()
            .ok_or("Kein Projekt geöffnet")?,
        &query,
        changes_only,
        case_sensitive,
    )
}
#[tauri::command]
fn get_history_status(state: State<AppState>, document_id: String) -> Result<undo::Status> {
    state
        .0
        .lock()
        .map_err(|e| e.to_string())?
        .as_ref()
        .ok_or("Kein Projekt geöffnet")?
        .history_status(&document_id)
}
#[tauri::command]
fn history_step(
    state: State<AppState>,
    document_id: String,
    expected_revision: i64,
    redo: bool,
) -> Result<DecisionResult> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let store = guard.as_mut().ok_or("Kein Projekt geöffnet")?;
    store.history_step(&document_id, expected_revision, redo)?;
    Ok(DecisionResult {
        project: store.project()?,
        suggestions: store.suggestions(&document_id)?,
        document_id,
    })
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .invoke_handler(tauri::generate_handler![
            create_project,
            create_text_project,
            create_empty_project,
            rename_project,
            delete_project,
            show_project_folder,
            list_projects,
            export_text,
            export_project,
            import_project_archive,
            quick_start,
            open_project,
            restore_project,
            import_text,
            import_txt,
            get_block_structure,
            get_source_structure,
            inspect_pdf_repeats,
            exclude_pdf_repeats,
            save_document,
            save_original_document,
            save_document_metadata,
            get_settings,
            key_status,
            import_legacy_keys,
            save_tts_profile,
            reveal_tts_profile_key,
            remove_tts_profile,
            delete_tts_profile,
            remove_llm_profile,
            save_settings,
            test_provider,
            list_models,
            list_suggestions,
            list_changes,
            render_audio,
            get_voice_library,
            save_voice_info,
            save_voice_sample_text,
            render_voice_sample,
            save_voice_preset,
            delete_voice_preset,
            import_legacy_voice_presets,
            render_voice_preset_sample,
            read_voice_sample,
            delete_voice_sample,
            list_audio,
            list_document_audio,
            activate_audio,
            delete_audio,
            export_timeline,
            export_active_voices,
            get_timeline_clips,
            move_timeline_clip,
            move_timeline_clips,
            pack_timeline_clips,
            set_timeline_sound_gain,
            copy_timeline_clip,
            remove_timeline_clip,
            upload_timeline_sound,
            plan_sound_conversion,
            convert_sound_file,
            list_sound_snippets,
            add_sound_snippet,
            read_sound_snippet,
            delete_sound_snippet,
            read_audio,
            export_audio,
            export_audio_original,
            list_tts_voices,
            list_tts_models,
            test_tts_profile,
            create_omnivoice_voice,
            design_omnivoice_voice,
            delete_omnivoice_voice,
            rename_omnivoice_voice,
            preview_omnivoice_voice,
            get_block_workspace,
            edit_blocks,
            save_character,
            get_project_characters,
            save_project_character,
            convert_hoerspiel_script,
            get_figure_script,
            save_figure_script,
            set_figure_script_view,
            apply_figure_script_to_blocks,
            save_cursor,
            get_cursor,
            search_project,
            validate_search_hit,
            get_history_status,
            history_step,
            restore_version,
            check_spelling,
            translate_original,
            assign_script_speakers,
            decide_suggestion
        ])
        .run(tauri::generate_context!())
        .expect("Page Reader konnte nicht gestartet werden");
}
