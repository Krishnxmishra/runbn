mod assistant;
mod catalog;
mod compat;
mod documents;
mod engine;
mod files;
mod hardware;
mod images;
mod mcp;
mod models;
mod platform;
mod scan;
mod store;
mod tasks;
mod updates;

use assistant::Briefing;
use catalog::{Catalog, Model};
use engine::{Engine, Event};
use hardware::Hardware;
use images::{Painter, Request};
use models::{Installed, Library, Progress};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use store::{Attachment, Conversation, Message};
use tauri::ipc::Channel;
use tauri::{Emitter, Manager, RunEvent, State};

struct App {
    data: PathBuf,
    http: reqwest::Client,
    library: Arc<Library>,
    engine: Engine,
    /// Locked while a picture is being made, so there is only ever one.
    painter: tokio::sync::Mutex<Painter>,
    models: Mutex<Vec<Model>>,
    /// What the latest search on Hugging Face found.
    found: Mutex<Vec<Model>>,
    /// Work handed over by other apps.
    tasks: tasks::Tasks,
    /// The page in the preview panel, with a number so each one gets its own address.
    artifact: Mutex<(u64, String)>,
    /// The page being turned into a PDF.
    printing: tokio::sync::Mutex<()>,
    print: Mutex<String>,
}

impl App {
    fn hardware(&self) -> Hardware {
        hardware::detect(&self.data)
    }
    fn conversations(&self) -> PathBuf {
        self.data.join("conversations")
    }
    fn pictures(&self) -> PathBuf {
        self.data.join("pictures")
    }
}

type Result<T> = std::result::Result<T, String>;

#[tauri::command(async)]
fn detect_hardware(app: State<App>) -> Hardware {
    app.hardware()
}

#[tauri::command]
async fn list_models(app: State<'_, App>, refresh: bool) -> Result<Catalog> {
    let (mut models, offline) =
        catalog::load(&app.http, &app.data.join("catalog.json"), refresh).await?;
    models.extend(images::models());
    let listings = catalog::list_for(&app.hardware(), &models);
    *app.models.lock().unwrap() = models;
    Ok(Catalog {
        models: listings,
        offline,
    })
}

/// Searches runbn's own list first, then everything on Hugging Face that the engine can run.
#[tauri::command]
async fn search_models(app: State<'_, App>, query: String) -> Result<Catalog> {
    let hardware = app.hardware();
    let known = app.models.lock().unwrap().clone();
    let mut listings = catalog::matching(&hardware, &known, &query);
    let online = catalog::search(&app.http, &query, &known).await;
    let offline = online.is_err();
    let found = online.unwrap_or_default();
    listings.extend(
        found
            .iter()
            .filter_map(|m| catalog::listing(&hardware, m).map(|(_, l)| l)),
    );
    let mut latest = app.found.lock().unwrap();
    // Results of the search before this one may still be on screen.
    latest.retain(|old| found.iter().all(|m| m.id != old.id));
    latest.splice(0..0, found);
    latest.truncate(200);
    Ok(Catalog {
        models: listings,
        offline,
    })
}

#[tauri::command(async)]
fn install_model(app: State<App>, id: String) -> Result<()> {
    let models = app.models.lock().unwrap();
    let found = app.found.lock().unwrap();
    let model = models
        .iter()
        .chain(found.iter())
        .find(|m| m.id == id)
        .ok_or("Refresh the model list and try again.")?;
    let (variant, _) =
        compat::best_variant(&app.hardware(), model).ok_or("This model has no usable files.")?;
    app.library.install(model, variant)
}

#[tauri::command(async)]
fn pause_download(app: State<App>, id: String) {
    app.library.pause(&id)
}

#[tauri::command(async)]
fn resume_download(app: State<App>, id: String) -> Result<()> {
    app.library.resume(&id)
}

#[tauri::command(async)]
fn cancel_download(app: State<App>, id: String) -> Result<()> {
    app.library.cancel(&id)
}

#[tauri::command(async)]
fn list_installed(app: State<App>) -> Vec<Installed> {
    app.library.installed()
}

#[tauri::command(async)]
fn list_downloads(app: State<App>) -> Vec<Progress> {
    app.library.unfinished()
}

#[tauri::command]
async fn delete_model(app: State<'_, App>, id: String) -> Result<()> {
    // Windows won't delete files that are in use.
    app.tasks.stop_job();
    app.engine.stop_reply();
    app.engine.unload(Some(&id)).await;
    let _idle = app.painter.lock().await;
    app.library.delete(&id)
}

#[tauri::command(async)]
fn list_conversations(app: State<App>) -> Vec<Conversation> {
    store::list(&app.conversations())
}

#[tauri::command(async)]
fn load_conversation(app: State<App>, id: String) -> Result<Conversation> {
    store::load(&app.conversations(), &id)
}

#[tauri::command(async)]
fn save_conversation(app: State<App>, conversation: Conversation) -> Result<()> {
    store::save(&app.conversations(), &conversation)
}

#[tauri::command(async)]
fn delete_conversation(app: State<App>, id: String) -> Result<()> {
    // Its pictures go with it.
    if let Ok(chat) = store::load(&app.conversations(), &id) {
        for picture in chat.messages.iter().filter_map(|m| m.picture.as_ref()) {
            if let Some(path) = images::picture_path(&app.pictures(), &picture.file) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    store::delete(&app.conversations(), &id)
}

#[tauri::command]
async fn send_message(
    app: State<'_, App>,
    model_id: String,
    messages: Vec<Message>,
    think: bool,
    events: Channel<Event>,
) -> Result<()> {
    let model = app
        .library
        .get(&model_id)
        .filter(|m| m.complete)
        .ok_or("This model isn't installed any more. Choose another one.")?;
    let hardware = app.hardware();
    let installed = app.library.installed();
    let turn = app.engine.start_turn();
    let _chatting = app.engine.chatting();
    let send = move |event| {
        let _ = events.send(event);
    };

    // Any installed model that makes what is asked for.
    let maker = |request: &Request| match request {
        Request::Video(_) => installed.iter().find(|m| m.makes_videos()),
        _ => installed.iter().find(|m| m.makes_pictures()),
    };
    let request = images::request(&messages);
    if !model.chats() {
        let prompt = match request {
            Some(Request::Picture(p) | Request::Drawing(p) | Request::Video(p)) => p,
            None => messages
                .last()
                .map(|m| m.content.clone())
                .unwrap_or_default(),
        };
        return paint(&app, turn, &hardware, &model, &prompt, &send).await;
    }
    if let Some(request) = &request {
        if let Some(maker) = maker(request) {
            return paint(&app, turn, &hardware, maker, request.prompt(), &send).await;
        }
    }

    if let Some((format, text)) = documents::ready_made(&messages) {
        send(Event::Text { text });
        send(Event::Save { format });
        send(Event::Done { truncated: false });
        return Ok(());
    }

    let context = match files::length(&messages) {
        0 => compat::context_for(&hardware, &model),
        length => {
            let loaded = app.engine.is_loaded(&model.id).await;
            compat::context_with_files(&hardware, &model, length, loaded)
        }
    };
    let briefing = {
        let models = app.models.lock().unwrap();
        Briefing::new(&hardware, &model, &installed, &models)
    };
    let suggestion = match request {
        Some(Request::Picture(_)) => Some(briefing.suggest_painter()),
        Some(Request::Video(_)) => Some(briefing.suggest_filmer()),
        _ => None,
    };
    if let Some(text) = suggestion {
        send(Event::Text { text });
        send(Event::Done { truncated: false });
        return Ok(());
    }
    if let Some(format) = documents::wanted(&messages) {
        send(Event::Save { format });
    }
    let wanted = app
        .engine
        .reply(
            turn,
            &app.library,
            &model,
            context,
            messages,
            think,
            &briefing,
            &send,
        )
        .await?;
    match wanted.as_ref().and_then(|w| Some((w.prompt(), maker(w)?))) {
        Some((prompt, maker)) => paint(&app, turn, &hardware, maker, prompt, &send).await,
        None => Ok(()),
    }
}

async fn paint(
    app: &App,
    turn: u64,
    hardware: &Hardware,
    model: &Installed,
    prompt: &str,
    send: &(impl Fn(Event) + Sync),
) -> Result<()> {
    let progress = |step, total| {
        send(Event::Painting {
            model: model.name.clone(),
            step,
            total,
        });
    };
    progress(0, 1);
    let painter = app.painter.lock().await;
    // Both kinds of model at once would be too much for many PCs.
    app.engine.unload(None).await;
    let picture = painter
        .paint(
            hardware,
            &app.library,
            model,
            prompt,
            || app.engine.is_stopped(turn),
            progress,
        )
        .await?;
    if let Some(picture) = picture {
        send(Event::Picture { picture });
    }
    send(Event::Done { truncated: false });
    Ok(())
}

#[tauri::command]
fn stop_reply(app: State<App>) {
    app.engine.stop_reply()
}

#[tauri::command]
fn preview_artifact(app: State<App>, html: String) -> String {
    let mut slot = app.artifact.lock().unwrap();
    *slot = (slot.0 + 1, html);
    if cfg!(windows) {
        format!("http://artifact.localhost/{}", slot.0)
    } else {
        format!("artifact://localhost/{}", slot.0)
    }
}

/// Saves to the Downloads folder without overwriting anything. Returns the name used.
#[tauri::command(async)]
fn save_artifact(handle: tauri::AppHandle, name: String, content: String) -> Result<String> {
    store::save_new(&downloads(&handle)?, &name, content.as_bytes())
}

/// The text of a file, sent as raw bytes with its name in a header.
#[tauri::command(async)]
fn read_document(request: tauri::ipc::Request) -> Result<Attachment> {
    files::read(&sent_name(&request)?, sent_bytes(&request)?)
}

/// Reads pages of a PDF that have no text of their own. Announces each one with "scanned".
#[tauri::command(async)]
fn read_scans(handle: tauri::AppHandle, request: tauri::ipc::Request) -> Result<Vec<String>> {
    let name = sent_name(&request)?;
    let pages: Vec<u32> = request
        .headers()
        .get("pages")
        .and_then(|pages| serde_json::from_slice(pages.as_bytes()).ok())
        .unwrap_or_default();
    scan::pages(sent_bytes(&request)?, &pages, |done| {
        let _ = handle.emit("scanned", (done, pages.len()));
    })
    .map_err(|problem| format!("{name} {problem}"))
}

/// Saves a finished file to the Downloads folder.
#[tauri::command(async)]
fn save_document(handle: tauri::AppHandle, request: tauri::ipc::Request) -> Result<String> {
    store::save_new(
        &downloads(&handle)?,
        &sent_name(&request)?,
        sent_bytes(&request)?,
    )
}

fn sent_name(request: &tauri::ipc::Request) -> Result<String> {
    // Headers only carry plain letters, so the name arrives as a JSON string with escapes.
    request
        .headers()
        .get("name")
        .and_then(|name| serde_json::from_slice(name.as_bytes()).ok())
        .ok_or_else(|| "The file has no name.".into())
}

fn sent_bytes<'a>(request: &'a tauri::ipc::Request) -> Result<&'a [u8]> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => Ok(bytes),
        _ => Err("The file couldn't be passed on.".into()),
    }
}

#[tauri::command(async)]
fn save_workbook(
    handle: tauri::AppHandle,
    name: String,
    rows: Vec<Vec<documents::Cell>>,
) -> Result<String> {
    let bytes = documents::workbook(&rows)?;
    store::save_new(&downloads(&handle)?, &format!("{name}.xlsx"), &bytes)
}

#[tauri::command]
async fn save_pdf(
    handle: tauri::AppHandle,
    app: State<'_, App>,
    name: String,
    html: String,
    paper: documents::Paper,
) -> Result<String> {
    let _one_at_a_time = app.printing.lock().await;
    *app.print.lock().unwrap() = html;
    let address = if cfg!(windows) {
        "http://artifact.localhost/print"
    } else {
        "artifact://localhost/print"
    };
    let bytes = documents::pdf(&handle, address, paper).await?;
    store::save_new(&downloads(&handle)?, &format!("{name}.pdf"), &bytes)
}

#[tauri::command(async)]
fn save_picture(
    handle: tauri::AppHandle,
    app: State<App>,
    file: String,
    name: String,
) -> Result<String> {
    let picture = images::picture_path(&app.pictures(), &file)
        .and_then(|path| std::fs::read(path).ok())
        .ok_or("This picture is no longer on this PC.")?;
    let kind = if file.ends_with(".webm") {
        "webm"
    } else {
        "png"
    };
    store::save_new(&downloads(&handle)?, &format!("{name}.{kind}"), &picture)
}

/// Opens a file runbn saved, or shows it in its folder.
#[tauri::command(async)]
fn open_saved(handle: tauri::AppHandle, name: String, folder: bool) -> Result<()> {
    // Only documents directly in Downloads, whatever a chat file claims.
    let safe = std::path::Path::new(&name).file_name() == Some(name.as_ref())
        && !name.contains(':')
        && [".pdf", ".docx", ".xlsx", ".pptx"]
            .iter()
            .any(|end| name.ends_with(end));
    let path = downloads(&handle)?.join(&name);
    if !safe || !path.is_file() {
        return Err(format!("{name} is no longer in your Downloads folder."));
    }
    let opened = if folder {
        tauri_plugin_opener::reveal_item_in_dir(&path)
    } else {
        tauri_plugin_opener::open_path(&path, None::<&str>)
    };
    opened.map_err(|_| format!("Couldn't open {name}. It is in your Downloads folder."))
}

fn downloads(handle: &tauri::AppHandle) -> Result<PathBuf> {
    handle
        .path()
        .download_dir()
        .map_err(|_| "Couldn't find your Downloads folder.".into())
}

/// AI-made pages run here: scripts work, but there is no network, storage or access to the app.
const ARTIFACT_POLICY: &str =
    "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; \
    style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:";

#[tauri::command(async)]
fn connect_status(app: State<App>) -> tasks::Status {
    app.tasks.status()
}

#[tauri::command(async)]
fn set_connect(handle: tauri::AppHandle, enabled: bool) -> Result<()> {
    tasks::set_enabled(&handle, enabled)
}

#[tauri::command(async)]
fn stop_job(app: State<App>) {
    app.tasks.stop_job()
}

fn serve_artifact(app: &tauri::AppHandle, path: &str) -> tauri::http::Response<Vec<u8>> {
    let state = app.state::<App>();
    let page = if path == "/print" {
        state.print.lock().unwrap().clone()
    } else {
        state.artifact.lock().unwrap().1.clone()
    };
    tauri::http::Response::builder()
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Content-Security-Policy", ARTIFACT_POLICY)
        .header("Cache-Control", "no-store")
        .body(page.into_bytes())
        .expect("valid response")
}

/// Pictures and videos. `range` is the part a video player asks for, so that it can jump around.
fn serve_picture(
    app: &tauri::AppHandle,
    path: &str,
    range: Option<&str>,
) -> tauri::http::Response<Vec<u8>> {
    let file = images::picture_path(&app.state::<App>().pictures(), path.trim_start_matches('/'))
        .and_then(|path| std::fs::read(path).ok());
    let mut response = tauri::http::Response::builder()
        .header(
            "Content-Type",
            if path.ends_with(".webm") {
                "video/webm"
            } else {
                "image/png"
            },
        )
        .header("Accept-Ranges", "bytes")
        .header("X-Content-Type-Options", "nosniff");
    let (status, body) = match file {
        None => (404, vec![]),
        Some(file) => match range.and_then(|r| images::part(r, file.len())) {
            Some((from, to)) => {
                response =
                    response.header("Content-Range", format!("bytes {from}-{to}/{}", file.len()));
                (206, file[from..=to].to_vec())
            }
            None => (200, file),
        },
    };
    response.status(status).body(body).expect("valid response")
}

/// How often this launch has been tried again already.
const RETRY: &str = "RUNBN_RETRY";

/// Right after runbn closes, Windows may need a moment to let go of its browser files, and a new
/// window can't open until then ("the requested resource is in use"). Start over shortly after.
/// Returns false if this crash is something else, or has been retried enough.
fn start_again(crash: &str) -> bool {
    let tried: u32 = std::env::var(RETRY)
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    if !crash.contains("0x800700AA") || tried >= 15 {
        return false;
    }
    std::env::current_exe()
        .and_then(|exe| {
            std::process::Command::new(exe)
                .env(RETRY, (tried + 1).to_string())
                .spawn()
        })
        .is_ok()
}

/// A browser process left behind by the last runbn keeps a new window from opening. It gets a
/// moment to finish, then it is closed, which can take a few more seconds. Must run after the check for a second copy of runbn,
/// so that these can't belong to one that is open.
fn close_leftover_browser(identifier: &str) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let folder = format!("\\{identifier}\\EBWebView").to_lowercase();
    let mut system = System::new();
    for attempt in 0..300 {
        let details = ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet);
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, details);
        let left = system.processes().values().filter(|process| {
            process.name().eq_ignore_ascii_case("msedgewebview2.exe")
                && process
                    .cmd()
                    .iter()
                    .any(|part| part.to_string_lossy().to_lowercase().contains(&folder))
        });
        let left: Vec<_> = left.collect();
        if left.is_empty() {
            return;
        }
        if attempt == 20 {
            for process in left {
                process.kill();
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Keeps the reason for the last crash in the data folder, since there is no window to show it.
fn log_crashes(identifier: &str) {
    let Some(folder) = dirs::data_local_dir().map(|d| d.join(identifier)) else {
        return;
    };
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |crash| {
        let text = format!("runbn {}\n{crash}\n", env!("CARGO_PKG_VERSION"));
        if start_again(&text) {
            std::process::exit(0);
        }
        let _ = std::fs::create_dir_all(&folder);
        let _ = std::fs::write(folder.join("crash.log"), text);
        usual(crash);
    }));
}

/// Runs as the go-between for a coding app instead of opening a window.
pub fn connect() {
    let context: tauri::Context = tauri::generate_context!();
    if let Some(folder) = dirs::data_local_dir() {
        mcp::run(folder.join(&context.config().identifier));
    }
}

pub fn run() {
    let context = tauri::generate_context!();
    if std::env::var_os(RETRY).is_some() {
        // The copy that started this one has to be gone, or it counts as already running.
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    log_crashes(&context.config().identifier);
    tauri::Builder::default()
        // A second copy would load a second model. Bring the first one forward instead.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        // Plugins start in this order, and before the window is made.
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("leftovers")
                .setup(|app, _| {
                    close_leftover_browser(&app.config().identifier);
                    Ok(())
                })
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol("artifact", |context, request| {
            serve_artifact(context.app_handle(), request.uri().path())
        })
        .register_uri_scheme_protocol("picture", |context, request| {
            let range = request.headers().get("range").and_then(|r| r.to_str().ok());
            serve_picture(context.app_handle(), request.uri().path(), range)
        })
        .setup(|app| {
            let data = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&data)?;
            let runtime = app.path().resource_dir()?.join("runtime");
            let http = reqwest::Client::builder()
                .user_agent(concat!("runbn/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(std::time::Duration::from_secs(15))
                .build()?;
            let handle = app.handle().clone();
            let listener = Arc::new(move |progress: Progress| {
                let _ = handle.emit("download", progress);
            });
            let mut models = catalog::read_cache(&data.join("catalog.json")).unwrap_or_default();
            models.extend(images::models());
            images::clear_leftovers(&data.join("pictures"));
            app.manage(App {
                painter: tokio::sync::Mutex::new(Painter {
                    binary: runtime.join(platform::IMAGE_BINARY),
                    log: data.join("image-engine.log"),
                    folder: data.join("pictures"),
                }),
                library: Library::new(data.join("models"), http.clone(), listener),
                engine: Engine::new(runtime, data.join("engine.log")),
                artifact: Mutex::default(),
                printing: Default::default(),
                print: Default::default(),
                tasks: Default::default(),
                models: Mutex::new(models),
                found: Default::default(),
                data,
                http,
            });
            tasks::restore(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            detect_hardware,
            list_models,
            search_models,
            install_model,
            pause_download,
            resume_download,
            cancel_download,
            list_installed,
            list_downloads,
            delete_model,
            list_conversations,
            load_conversation,
            save_conversation,
            delete_conversation,
            send_message,
            stop_reply,
            preview_artifact,
            save_artifact,
            save_picture,
            read_document,
            read_scans,
            save_document,
            save_workbook,
            save_pdf,
            open_saved,
            connect_status,
            set_connect,
            stop_job,
            updates::check_update,
            updates::install_update
        ])
        .build(context)
        .expect("runbn failed to start")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                // Don't hold the window open if a model is still loading. Windows ends the
                // engine with us in any case (see `ChildGuard`).
                let app = app.state::<App>();
                tauri::async_runtime::block_on(async {
                    let limit = std::time::Duration::from_secs(1);
                    let _ = tokio::time::timeout(limit, app.engine.unload(None)).await;
                });
            }
        });
}
