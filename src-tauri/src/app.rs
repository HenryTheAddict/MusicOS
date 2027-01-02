use crate::{
    integrations::{
        IntegrationService, Request as IntegrationRequest, Response as IntegrationResponse,
        Status as IntegrationStatus,
    },
    library,
    preferences::{self, Preferences},
    providers,
};
use anyhow::{Context, Result};
use musicos_desktop::{
    api_client::ApiClient,
    local::{
        LibraryQuery, LibraryRepository, LocalLibraryRepository, LocalPlaybackCommand,
        LocalPlaybackService,
    },
    local::{
        deck_playback::{AuditionStatus, TransitionOutcome, TransitionStatus},
        listening::Listening,
        playback::LocalPlaybackSnapshot,
    },
    models::{ControlCenterConfig, Track},
    runtime_manager::RuntimeManager,
    storage,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{Emitter, Manager, State};
#[derive(Debug, Serialize)]
pub struct AppError {
    code: String,
    message: String,
}
impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        Self {
            code: "operation_failed".into(),
            message: format!("{e:#}"),
        }
    }
}
#[tauri::command]
fn save_launch_palette(snapshot:crate::launch_palette::Snapshot)->std::result::Result<(),AppError>{crate::launch_palette::save(&snapshot).map_err(Into::into)}
#[tauri::command]
fn present_shell(window:tauri::WebviewWindow,color:String)->std::result::Result<(),AppError>{
    let color=color.trim();if !(color.len()==7&&color.starts_with('#')&&color[1..].bytes().all(|v|v.is_ascii_hexdigit())){return Err(anyhow::anyhow!("Invalid launch color").into());}
    #[cfg(not(target_os="macos"))]
    {
        let rgb=|a,b|u8::from_str_radix(&color[a..b],16).unwrap();
        window.set_background_color(Some(tauri::window::Color(rgb(1,3),rgb(3,5),rgb(5,7),255))).map_err(|e|anyhow::anyhow!(e))?;
    }
    window.show().map_err(|e|anyhow::anyhow!(e))?;
    Ok(())
}
type ApiResult<T> = std::result::Result<T, AppError>;
#[derive(Debug, Clone, Default, Serialize)]
pub struct Task {
    pub activity_id: Option<String>,
    pub running: bool,
    pub kind: String,
    pub processed: usize,
    pub total: usize,
    pub message: String,
    pub error: Option<String>,
    pub cancelled: bool,
}
pub struct AppState {
    #[cfg(target_os="macos")]
    visualizer:Mutex<Option<crate::visualizer::surface::Session>>,
    mini_player: Mutex<Option<PlayerWindowBounds>>,
    mini_menu_position: Mutex<Option<tauri::PhysicalPosition<i32>>>,
    mini_layout: Mutex<String>,
    mini_sizes: Mutex<std::collections::HashMap<String, tauri::PhysicalSize<u32>>>,
    mini_menu_size: Mutex<Option<tauri::PhysicalSize<u32>>>,
    player_window_operation: tokio::sync::Mutex<()>,
    wifi: crate::wifi::Service,
    analysis: crate::analysis::Analysis,
    dj_queue_mixes: Mutex<Vec<QueueMix>>,
    stem_render_status: Mutex<(Option<i64>, crate::stem_models::RenderStatus)>,
    song_mods: crate::song_mods::Store,
    integrations: IntegrationService,
    icloud: crate::icloud::Service,
    config: Mutex<ControlCenterConfig>,
    preferences: Mutex<Preferences>,
    preference_error: Option<String>,
    playback: Mutex<LocalPlaybackService>,
    runtime: Mutex<RuntimeManager>,
    cancel: AtomicBool,
    task: Mutex<Task>,
    library_task_queue: Mutex<LibraryTaskQueue>,
    artwork: Mutex<HashSet<PathBuf>>,
    album_artwork: Mutex<std::collections::HashMap<i64,Option<PathBuf>>>,
    search_generation: AtomicU64,
    stopped: AtomicBool,
    metadata_running: AtomicBool,
    startup_ready: AtomicBool,
    library_snapshot: Mutex<Option<Arc<library::Library>>>,
    artist_jobs: Mutex<std::collections::BTreeSet<String>>,
    artist_running: AtomicBool,
}
impl AppState {
    pub(crate) fn controller_feedback_allowed(&self,kind:crate::haptics::Kind,track:Option<i64>)->bool{let p=self.preferences.lock().unwrap_or_else(|e|e.into_inner()).controller.clone();if !p.enabled||!p.vibration{return false;}if kind==crate::haptics::Kind::Beat{let snapshot=self.playback.lock().unwrap_or_else(|e|e.into_inner()).snapshot();p.beat_focus&&snapshot.is_playing&&track.is_some()&&snapshot.track.as_ref().map(|t|t.id)==track}else{true}}
    pub(crate) fn haptic_allowed(&self,kind:crate::haptics::Kind,track:Option<i64>)->bool{let p=self.preferences.lock().unwrap_or_else(|e|e.into_inner()).trackpad_feedback.clone();if !p.enabled{return false;}if kind==crate::haptics::Kind::Beat{if !p.beat_hover{return false;}let playback=self.playback.lock().unwrap_or_else(|e|e.into_inner()).snapshot();playback.is_playing&&track.is_some()&&playback.track.as_ref().map(|t|t.id)==track}else{p.interactions}}

    pub(crate) fn song_mods(&self) -> &crate::song_mods::Store { &self.song_mods }
    pub(crate) fn playback_client(&self) -> musicos_desktop::local::LocalPlaybackClient { self.playback.lock().unwrap_or_else(|e| e.into_inner()).client() }
    pub(crate) fn stem_model(&self) -> musicos_desktop::local::ai_stems::Variant { self.preferences.lock().unwrap_or_else(|e| e.into_inner()).stem_model }
    pub(crate) fn stem_status(&self) -> (Option<i64>, crate::stem_models::RenderStatus) { *self.stem_render_status.lock().unwrap_or_else(|e| e.into_inner()) }

    fn new() -> Result<Self> {
        let config = storage::load_config()?;
        let repo = LocalLibraryRepository::new(&config.db_path, &config.media_dir);
        let recovery_error=crate::file_tags::recover(&config.db_path).and_then(|_|crate::file_organization::recover(&config.db_path)).err().map(|e|format!("An interrupted file operation needs review. Files were retained. {e:#}"));
        repo.ensure_ready()?;
        crate::source_forget::recover(&config.db_path)?;
        crate::desktop_metadata::repair_automatic_albums(&config.db_path)?;
        let playback = LocalPlaybackService::start_with_preferences(
            config.db_path.clone(),
            config.playback.clone(),
        )?;
        let runtime = RuntimeManager::new(&config);
        let prefs = preferences::load();
        playback.send(LocalPlaybackCommand::SetDjMode(prefs.dj_config.enabled))?;
        if prefs.skip_silence {
            playback.send(LocalPlaybackCommand::SetSkipSilence(true))?;
        }
        let preference_error = if !preferences::path().exists() {
            preferences::save(&prefs)
                .err()
                .map(|e| format!("Could not save settings. {e:#}"))
        } else {
            None
        };
        let preference_error=preference_error.or(recovery_error);
        let integrations = IntegrationService::start(playback.client())?;
        let wifi = crate::wifi::Service::default();
        wifi.set_integrations(integrations.clone());
        let icloud = crate::icloud::Service::open(musicos_desktop::storage::desktop_data_dir());
        let song_mods = crate::song_mods::Store::open(&musicos_desktop::storage::desktop_data_dir());
        song_mods.apply(crate::extensions::allows(crate::song_mods::PERMISSION), &playback.client())?;
        Ok(Self {
            #[cfg(target_os="macos")]
            visualizer:Mutex::new(None),
            mini_player: Mutex::new(None),
            mini_menu_position: Mutex::new(None),
            mini_layout: Mutex::new("normal".into()),
            mini_sizes: Mutex::new(Default::default()),
            mini_menu_size: Mutex::new(None),
            player_window_operation: tokio::sync::Mutex::new(()),
            wifi,
            analysis: Default::default(),
            dj_queue_mixes: Default::default(),
            stem_render_status: Default::default(),
            song_mods,
            integrations,
            icloud,
            config: Mutex::new(config),
            preferences: Mutex::new(prefs),
            preference_error,
            playback: Mutex::new(playback),
            runtime: Mutex::new(runtime),
            cancel: AtomicBool::new(false),
            task: Mutex::new(Task::default()),
            library_task_queue: Mutex::new(LibraryTaskQueue::default()),
            artwork: Mutex::new(HashSet::new()),
            album_artwork: Mutex::new(Default::default()),
            search_generation: AtomicU64::new(0),
            stopped: AtomicBool::new(false),
            metadata_running: AtomicBool::new(false),
            startup_ready: AtomicBool::new(false),
            library_snapshot: Mutex::new(None),
            artist_jobs: Mutex::new(Default::default()),
            artist_running: AtomicBool::new(false),
        })
    }
    pub(crate) fn config(&self) -> ControlCenterConfig {
        self.config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}
#[derive(Clone)]
struct PlayerWindowBounds {
    size: tauri::PhysicalSize<u32>,
    position: tauri::PhysicalPosition<i32>,
    maximized: bool,
    fullscreen: bool,
    always_on_top: bool,
}
#[tauri::command]
async fn reveal_track(app:tauri::AppHandle,track_id:i64)->ApiResult<()> {
 blocking(move||{
  let state=app.state::<AppState>();let config=state.config.lock().unwrap_or_else(|e|e.into_inner()).clone();
  let repo=LocalLibraryRepository::new(&config.db_path,&config.media_dir);
  let snapshot=repo.snapshot(&LibraryQuery::default())?;
  let track=snapshot.tracks.iter().find(|track|track.id==track_id).context("This song is no longer in the library")?;
  let path=std::fs::canonicalize(&track.path).context("The song file is unavailable")?;
  anyhow::ensure!(path.is_file(),"The song file is unavailable");
  reveal(&path)
 }).await
}
fn reveal(path:&Path)->Result<()> {
  #[cfg(target_os="macos")]
  let status=std::process::Command::new("/usr/bin/open").arg("-R").arg(path).status()?;
  #[cfg(target_os="windows")]
  let status=std::process::Command::new("explorer.exe").arg(format!("/select,{}",path.display())).status()?;
  #[cfg(not(any(target_os="macos",target_os="windows")))]
  let status=std::process::Command::new("xdg-open").arg(path.parent().context("Missing parent folder")?).status()?;
  anyhow::ensure!(status.success(),"The file manager could not show this file");Ok(())
}
#[derive(Debug, Deserialize)]
struct ShareAlbum {title:String,artist:String,track_ids:Vec<i64>,path:PathBuf}
#[tauri::command]
async fn share_album(app:tauri::AppHandle,request:ShareAlbum)->ApiResult<Value> {
 blocking(move||{
  let config=app.state::<AppState>().config();
  let snapshot=LocalLibraryRepository::new(&config.db_path,&config.media_dir).snapshot(&LibraryQuery::default())?;
  let tracks:Vec<_>=request.track_ids.iter().filter_map(|id|snapshot.tracks.iter().find(|track|track.id==*id)).cloned().collect();
  let path=if request.path.extension().is_some_and(|value|value.eq_ignore_ascii_case("zip")) {request.path} else {let mut path=request.path.into_os_string();path.push(".zip");path.into()};
  let shared=crate::music_zip::share(&request.title,&request.artist,&tracks,&path)?;
  // The zip is already saved, so a file manager that will not open is not a failure.
  let _=reveal(&path);
  Ok(json!({"songs":shared.songs,"missing":shared.missing}))
 }).await
}

#[tauri::command]
async fn mini_player(window: tauri::WebviewWindow, state: State<'_, AppState>, mode: String, menu_open: Option<bool>, pinned: Option<bool>) -> ApiResult<()> {
    let mode=if mode=="slim" {"tall".to_owned()} else {mode};
    if !matches!(mode.as_str(), "normal" | "tall" | "queue") {
        return Err(anyhow::anyhow!("Unknown player layout.").into());
    }
    let _operation = state.player_window_operation.lock().await;
    let result: Result<()> = async {
    // Never hold a state mutex while dispatching AppKit work. Resize/focus
    // callbacks can ask for chrome state on the main thread.
    let saved = state.mini_player.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if mode != "normal" && saved.is_none() {
        let bounds = PlayerWindowBounds {
            size: window.inner_size()?, position: window.outer_position()?,
            maximized: window.is_maximized()?, fullscreen: window.is_fullscreen()?,
            always_on_top: window.is_always_on_top()?,
        };
        *state.mini_player.lock().unwrap_or_else(|e| e.into_inner()) = Some(bounds);
    }
    if mode == "normal" {
        if state.mini_layout.lock().unwrap_or_else(|e|e.into_inner()).as_str()!="normal" {let density=state.preferences.lock().unwrap_or_else(|e|e.into_inner()).mini_player_density.clone();state.mini_sizes.lock().unwrap_or_else(|e|e.into_inner()).insert(density,window.inner_size()?);}
        if let Some(bounds) = saved.as_ref() {
            window.set_always_on_top(bounds.always_on_top)?;
            window.set_max_size(None::<tauri::LogicalSize<f64>>)?;
            window.set_resizable(true)?;
            #[cfg(not(target_os = "macos"))]
            window.set_decorations(true)?;
            window.set_min_size(Some(tauri::LogicalSize::new(480.0, 480.0)))?;
            window.set_size(bounds.size)?;
            window.set_position(bounds.position)?;
            if bounds.maximized { window.maximize()?; }
            if bounds.fullscreen { window.set_fullscreen(true)?; }
        }
    } else {
        let factor = window.scale_factor()?;
        let old_layout = state.mini_layout.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let menu_size = *state.mini_menu_size.lock().unwrap_or_else(|e| e.into_inner());
        let density=state.preferences.lock().unwrap_or_else(|e|e.into_inner()).mini_player_density.clone();
        let minimum=mini_minimum(&density);
        let key = |_layout: &str| density.as_str();
        if old_layout != "normal" && menu_size.is_none() {
            state.mini_sizes.lock().unwrap_or_else(|e| e.into_inner()).insert(key(&old_layout).into(), window.inner_size()?);
        }
        let base_size = menu_size.or_else(|| state.mini_sizes.lock().unwrap_or_else(|e| e.into_inner()).get(key(&mode)).copied())
            .unwrap_or_else(|| tauri::LogicalSize::new(minimum.0, minimum.1).to_physical::<u32>(factor));
        let expanded = menu_open == Some(true);
        if expanded {
            let position = window.outer_position()?;
            state.mini_menu_position.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(position);
            *state.mini_menu_size.lock().unwrap_or_else(|e| e.into_inner()) = Some(base_size);
        }
        window.set_fullscreen(false)?;
        window.unmaximize()?;
        window.set_min_size(None::<tauri::LogicalSize<f64>>)?;
        window.set_max_size(None::<tauri::LogicalSize<f64>>)?;
        #[cfg(not(target_os = "macos"))]
        window.set_decorations(false)?;
        window.set_resizable(!expanded)?;
        let work_height=window.current_monitor()?.map(|monitor|monitor.work_area().size.height).unwrap_or(u32::MAX);
        let size = tauri::PhysicalSize::new(base_size.width, if expanded {mini_menu_height(base_size.height,(244.0*factor).round() as u32,work_height)}else{base_size.height});
        window.set_size(size)?;
        window.set_min_size(Some(tauri::LogicalSize::new(minimum.0, if expanded {size.height as f64 / factor} else {minimum.1})))?;
        window.set_always_on_top(pinned.unwrap_or(true))?;
        if expanded {
            if let Some(monitor) = window.current_monitor()? {
                let area = monitor.work_area();
                let position = window.outer_position()?;
                let right = area.position.x + area.size.width as i32 - size.width as i32;
                let bottom = area.position.y + area.size.height as i32 - size.height as i32;
                window.set_position(tauri::PhysicalPosition::new(position.x.clamp(area.position.x, right.max(area.position.x)),position.y.clamp(area.position.y,bottom.max(area.position.y))))?;
            }
        } else {
            *state.mini_menu_size.lock().unwrap_or_else(|e| e.into_inner()) = None;
            let position = state.mini_menu_position.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(position) = position { window.set_position(position)?; }
        }

    }
    window.set_background_color(if cfg!(target_os="macos") || mode!="normal" {Some(tauri::window::Color(0,0,0,0))} else {None})?;
    #[cfg(target_os = "macos")]
    {
        let normal = mode == "normal";
        let resizable = menu_open != Some(true);
        let focus = menu_open != Some(false);
        let (send, receive) = tokio::sync::oneshot::channel();
        window.with_webview(move |webview| {
            use objc2_app_kit::{NSWindow, NSWindowStyleMask};
            let native: &NSWindow = unsafe { &*webview.ns_window().cast() };
            // Apply the complete mask once, after Tao's queued resize changes.
            // A retained overlay titlebar intercepts clicks in a 48px player.
            let mask = if normal {
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable | NSWindowStyleMask::FullSizeContentView
            } else if resizable { NSWindowStyleMask::Borderless | NSWindowStyleMask::Resizable } else { NSWindowStyleMask::Borderless };
            if native.styleMask() != mask { native.setStyleMask(mask); }
            native.setOpaque(false);
            native.setHasShadow(true);
            native.invalidateShadow();
            native.setMovable(true);
            if focus { native.makeKeyAndOrderFront(None); }
            let _ = send.send(());
        })?;
        receive.await.map_err(|_| anyhow::anyhow!("The player window could not be updated."))?;
    }
    *state.mini_layout.lock().unwrap_or_else(|e| e.into_inner()) = mode.clone();
    if mode == "normal" {
        *state.mini_menu_size.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *state.mini_player.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *state.mini_menu_position.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    #[cfg(not(target_os = "macos"))]
    if menu_open != Some(false) { window.set_focus()?; }
    Ok(())
    }.await;
    result.map_err(AppError::from)
}

fn mini_menu_height(base:u32,extra:u32,work:u32)->u32{base.saturating_add(extra).min(work.max(base))}

fn mini_minimum(density:&str)->(f64,f64){if density=="wide"{(320.,120.)}else if density=="compact"{(220.,120.)}else{(244.,320.)}}

#[tauri::command]
async fn mini_resize(window:tauri::WebviewWindow,state:State<'_,AppState>,width:f64,height:f64)->ApiResult<()> {
    let _operation=state.player_window_operation.lock().await;
    let result:Result<()>= (|| {
        anyhow::ensure!(width.is_finite()&&height.is_finite(),"Player size must be finite.");
        let mode=state.mini_layout.lock().unwrap_or_else(|e|e.into_inner()).clone();
        if mode=="normal"||state.mini_menu_size.lock().unwrap_or_else(|e|e.into_inner()).is_some(){return Ok(());}
        let factor=window.scale_factor()?;
        let bounds=window.current_monitor()?.map(|m|(m.work_area().size.width as f64/factor,m.work_area().size.height as f64/factor)).unwrap_or((2400.,1400.));
        
        let density=state.preferences.lock().unwrap_or_else(|e|e.into_inner()).mini_player_density.clone();let minimum=mini_minimum(&density);
        let size=tauri::LogicalSize::new(width.clamp(minimum.0,bounds.0.max(minimum.0)),height.clamp(minimum.1,bounds.1.max(minimum.1)));
        window.set_size(size)?;
        state.mini_sizes.lock().unwrap_or_else(|e|e.into_inner()).insert(density,size.to_physical::<u32>(factor));
        Ok(())
    })();result.map_err(AppError::from)
}

#[tauri::command]
async fn window_pin(window: tauri::WebviewWindow, state: State<'_, AppState>, enabled: bool) -> ApiResult<()> {
    let _operation = state.player_window_operation.lock().await;
    window.set_always_on_top(enabled).map_err(|e| AppError::from(anyhow::Error::from(e)))
}

fn emit_task(app: &tauri::AppHandle, mut task: Task) {
    let state = app.state::<AppState>();
    {
        let mut current=state.task.lock().unwrap_or_else(|e| e.into_inner());
        task.activity_id=current.activity_id.clone();
        *current=task.clone();
    }
    if let Some(id)=&task.activity_id{
        let title=match task.kind.as_str(){"enrich"=>"Metadata suggestions","sync"=>"Sync music","rescan"=>"Check music folders",_=>"Add music"};
        let phase=if task.running{"running"}else if task.cancelled{"cancelled"}else if task.error.is_some(){"failed"}else{"complete"};
        let _=crate::activity::update(&state.config().db_path,crate::activity::Job{
            id:id.clone(),kind:task.kind.clone(),title:title.into(),state:phase.into(),completed:task.processed,total:task.total,
            message:task.error.clone().unwrap_or_else(||task.message.clone()),finished_at:None,
        });
    }
    let _ = app.emit("task", &task);
}

#[tauri::command]
async fn activity_jobs(app:tauri::AppHandle)->ApiResult<Vec<crate::activity::Job>>{
    let db=app.state::<AppState>().config().db_path;
    blocking(move||crate::activity::list(&db)).await
}

#[tauri::command]
async fn track_waveform(app:tauri::AppHandle,track_id:i64)->ApiResult<crate::waveform::Waveform>{
    let db=app.state::<AppState>().config().db_path;
    blocking(move||{
        static WORKER:std::sync::Mutex<()>=std::sync::Mutex::new(());
        let _worker=WORKER.lock().unwrap_or_else(|error|error.into_inner());
        let track=musicos_init::database::Db::open(&db.to_string_lossy())?.get_track_by_id(track_id)?.context("Song unavailable")?;
        crate::waveform::read(&db.with_file_name("waveform-previews-v1"),Path::new(&track.path),f64::from(track.duration))
    }).await
}
fn allow_art(app: &tauri::AppHandle, path: &str) {
    if let Ok(path) = Path::new(path).canonicalize() {
        if path.is_file() {
            let state = app.state::<AppState>();
            let mut allowed = state
                .artwork
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !allowed.contains(&path) && app.asset_protocol_scope().allow_file(&path).is_ok() {
                allowed.insert(path);
            }
        }
    }
}
pub(crate)fn publish_cached_cover(app:&tauri::AppHandle,id:i64){if load_library(app).ok().is_some_and(|l|l.albums.iter().any(|a|a.track_ids.contains(&id)&&a.cover.is_some())){return;}let db=app.state::<AppState>().config().db_path;if let Some(path)=crate::apple_enrichment::background::cached_cover(&db,id){allow_art(app,&path);let _=app.emit_to("main","apple-cover-cached",json!({"track_id":id,"path":path}));}}
fn queue_artist(app: &tauri::AppHandle, name: &str) {
    let state = app.state::<AppState>();
    if !providers::artist_due(name) {
        return;
    }
    state
        .artist_jobs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(name.into());
    if state
        .artist_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        let state = app.state::<AppState>();
        if state.stopped.load(Ordering::Relaxed) {
            state.artist_running.store(false, Ordering::Relaxed);
            break;
        }
        let name = {
            let jobs = state.artist_jobs.lock().unwrap_or_else(|e| e.into_inner());
            let name = jobs.first().cloned();
            if name.is_none() {
                state.artist_running.store(false, Ordering::SeqCst);
            }
            name
        };
        let Some(name) = name else {
            break;
        };
        let config = state.config();
        let mut info = providers::revalidate_artist(&config.db_path, &name, &state.stopped)
            .unwrap_or_default();
        info.lookup_status = if info.artist_mbid.is_some() {
            "cached"
        } else {
            "unavailable"
        }
        .into();
        {
            if let Some(path) = &info.portrait {
                allow_art(&app, path);
            }
            // A portrait update is not a catalog change. Refreshing the entire
            // library here invalidated every cover for each background lookup.
            let _ = app.emit("artist-profile", json!({"name":name,"info":info}));
        }
        state
            .artist_jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&name);
    });
}
fn load_library(app: &tauri::AppHandle) -> Result<Arc<library::Library>> {
    let state = app.state::<AppState>();
    let config = state.config();
    let mut snapshot = LocalLibraryRepository::new(&config.db_path, &config.media_dir)
        .snapshot(&LibraryQuery::default())?;
    // Older imports missed two-digit space-separated filename prefixes. Recover
    // display/play order without changing source tags or explicit user numbers.
    let numbered=musicos_init::database::Connection::open(&config.db_path)?.prepare("SELECT track_id FROM track_metadata_overrides WHERE origin='user' AND track_number IS NOT NULL")?.query_map([],|r|r.get::<_,i64>(0))?.collect::<rusqlite::Result<std::collections::HashSet<_>>>()?;
    library::recover_filename_numbers(&mut snapshot.tracks,&numbered);
    let protected_albums=musicos_init::database::Connection::open(&config.db_path)?.prepare("SELECT track_id FROM track_metadata_overrides WHERE origin='user' AND album IS NOT NULL")?.query_map([],|r|r.get::<_,i64>(0))?.collect::<rusqlite::Result<std::collections::HashSet<_>>>()?;
    let protected_artists=musicos_init::database::Connection::open(&config.db_path)?.prepare("SELECT track_id FROM track_metadata_overrides WHERE origin='user' AND artist IS NOT NULL")?.query_map([],|r|r.get::<_,i64>(0))?.collect::<rusqlite::Result<std::collections::HashSet<_>>>()?;
    let metadata = crate::desktop_metadata::cached_many(&config.db_path, &snapshot.tracks);
    for track in &mut snapshot.tracks {
        if let Some(m) = metadata.get(&track.id) {
            if !protected_albums.contains(&track.id)&&m.standalone_title.is_some(){track.album=track.title.clone();}
            let artist=track.artist.clone();crate::desktop_metadata::apply(track,m.clone());if protected_artists.contains(&track.id){track.artist=artist;}
            if !protected_albums.contains(&track.id)&&m.standalone_title.is_some()&&track.release_id.is_none(){track.release_id=Some(format!("loose/{}",track.id));}
        }
    }
    {let db=musicos_init::database::Connection::open(&config.db_path)?;let overrides=db.prepare("SELECT track_id,album_artist FROM track_metadata_overrides WHERE album_artist IS NOT NULL")?.query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?)))?.collect::<rusqlite::Result<std::collections::HashMap<_,_>>>()?;for track in &mut snapshot.tracks {if let Some(value)=overrides.get(&track.id){track.album_artist=(!value.is_empty()).then(||value.clone());}}}
    if state.startup_ready.load(Ordering::Relaxed) && state
        .metadata_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::Relaxed)
        .is_ok()
    {
        let app = app.clone();
        let tracks = snapshot
            .tracks
            .iter()
            .filter(|t| metadata.get(&t.id).is_none_or(|m|m.needs_refresh))
            .cloned()
            .collect::<Vec<_>>();
        let db = config.db_path.clone();
        std::thread::spawn(move || {
            let state = app.state::<AppState>();
            let mut changed = false;
            for (index,track) in tracks.into_iter().enumerate() {
                if state.stopped.load(Ordering::Relaxed) {
                    break;
                }
                if crate::desktop_metadata::cached(&db, &track).is_none() {
                    match crate::desktop_metadata::ensure(&db, &track) {
                        Ok(_) => {changed = true;if index%16==15{let _=app.emit("library-changed",json!({"reason":"metadata"}));}},
                        Err(e) => eprintln!("Metadata probe {}: {e:#}", track.id),
                    }
                }
            }
            state.metadata_running.store(false, Ordering::Relaxed);
            if changed {
                let _ = app.emit("library-changed",json!({"reason":"metadata"}));
            }
        });
    }
    let mut result = library::group(snapshot);
    let managed=config.media_dir.canonicalize().unwrap_or_else(|_|config.media_dir.clone());
    result.protected_source_ids=result.sources.iter().filter(|source|source.path.canonicalize().unwrap_or_else(|_|source.path.clone())==managed).map(|source|source.id).collect();
    library::canonical_artwork(&config.db_path,&mut result)?;
    for album in &mut result.albums {
        let types=album.track_ids.iter().filter_map(|id|metadata.get(id)?.release_type.clone()).collect::<std::collections::BTreeSet<_>>();
        if types.len()==1 {album.release_type=types.first().cloned();album.release_type_source=Some("file_tag".into());}
    }
    if let Ok(db)=musicos_init::database::Connection::open(&config.db_path){for album in &mut result.albums {
        if album.release_type.is_none(){if let Ok(kind)=db.query_row("SELECT kind FROM desktop_album_type_v1 WHERE album_id=?",[&album.id],|r|r.get::<_,String>(0)){album.release_type=Some(kind);album.release_type_source=Some("verified_release".into());}}
    }}
    apply_release_totals(&mut result, &metadata);
    for a in &mut result.artists {
        // Opening Library reads cached portraits. Only visible artist requests
        // schedule provider work; a library refresh is not an enrichment job.
        a.portrait = providers::cached_artist_info(&a.name).and_then(|info| info.portrait);
    }
    for a in &mut result.albums {
        if a.cover.as_ref().is_some_and(|p| !Path::new(p).is_file()) {
            a.cover = None;
        }
    }
    // Register local artwork before the first image request, once per distinct path.
    let mut seen = HashSet::new();
    for path in result.tracks.iter().filter_map(|t| t.cover_art_path.as_deref())
        .chain(result.artists.iter().filter_map(|a| a.portrait.as_deref().map(Path::new)))
        .chain(result.albums.iter().filter_map(|a| a.cover.as_deref().map(Path::new)))
    {
        if seen.insert(path) {
            allow_art(app, &path.to_string_lossy());
        }
    }
    *state.album_artwork.lock().unwrap_or_else(|e|e.into_inner())=result.tracks.iter().map(|t|(t.id,t.cover_art_path.clone())).collect();
    let result = Arc::new(result);
    *state.library_snapshot.lock().unwrap_or_else(|e|e.into_inner())=Some(Arc::clone(&result));
    Ok(result)
}

fn apply_release_totals(library: &mut library::Library, metadata: &HashMap<i64, crate::desktop_metadata::Metadata>) {
    let disc_numbers: HashMap<_, _> = library.tracks.iter().filter_map(|track| {
        metadata.get(&track.id)?.release_track_total?;
        Some((track.id, track.disc_number.max(1)))
    }).collect();
    for album in &mut library.albums {
        let mut discs = BTreeMap::<i32, usize>::new();
        let mut expected_discs = 1;
        for id in &album.track_ids {
            let Some(meta) = metadata.get(id) else { continue };
            expected_discs = expected_discs.max(meta.release_disc_total.unwrap_or(1));
            if let Some(total) = meta.release_track_total {
                let count = discs.entry(disc_numbers.get(id).copied().unwrap_or(1)).or_default();
                *count = (*count).max(total as usize);
            }
        }
        let mut total = discs.values().sum::<usize>().max(album.track_ids.len());
        if expected_discs as usize > discs.len().max(1) {
            total = total.max(7);
        }
        let tagged = !discs.is_empty();
        album.release_track_total = tagged.then_some(total);
        library::infer_release_type(album, total);
        if tagged && album.release_type_source.as_deref() == Some("count_fallback") {
            album.release_type_source = Some("tagged_total_fallback".into());
        }
    }
}
// Borrow the published state. Tauri serializes only events that actually
// change, and clock ticks avoid constructing and cloning an intermediate JSON tree.
#[derive(Clone, Serialize, PartialEq)]
struct PlaybackEvent<'a> {
    audition: &'a Option<AuditionStatus>,
    track: &'a Option<Track>,
    queue_index: Option<usize>,
    is_playing: bool,
    position: f32,
    volume: f32,
    shuffle: bool,
    dj_mode: bool,
    pinned_entries: &'a [u64],
    arranged_entries: &'a [u64],
    plan_revision: u64,
    dj_transition: &'a Option<TransitionStatus>,
    listening: &'a Listening,
    listening_applied: bool,
    ai_stems_active: bool,
    stem_render: crate::stem_models::RenderStatus,
    applied_listening_revision: u64,
    requested_listening_revision: u64,
    applied_reverb: f32,
    applied_reverb_depth: f32,
    reverb_processed_frames: u64,
    transition_outcome: &'a Option<TransitionOutcome>,
    failed_entries: &'a [u64],
    audio_levels: [f32; 3],
    repeat: &'a str,
    error: &'a Option<String>,
    backend: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    queue: Option<&'a [Track]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    queue_entry_ids: Option<&'a [u64]>,
}

impl<'a> PlaybackEvent<'a> {
    fn new(snapshot: &'a LocalPlaybackSnapshot, include_queue: bool, stem_render: crate::stem_models::RenderStatus) -> Self {
        Self {
            audition: &snapshot.audition,
            track: &snapshot.track,
            queue_index: snapshot.queue_index,
            is_playing: snapshot.is_playing,
            position: snapshot.position,
            volume: snapshot.volume,
            shuffle: snapshot.shuffle,
            dj_mode: snapshot.dj_mode,
            pinned_entries: &snapshot.pinned_entries,
            arranged_entries: &snapshot.arranged_entries,
            plan_revision: snapshot.plan_revision,
            dj_transition: &snapshot.dj_transition,
            listening: &snapshot.listening,
            listening_applied: snapshot.listening_applied,
            ai_stems_active: snapshot.ai_stems_active,
            stem_render,
            applied_listening_revision: snapshot.applied_listening_revision,
            requested_listening_revision: snapshot.requested_listening_revision,
            applied_reverb: snapshot.applied_reverb,
            applied_reverb_depth: snapshot.applied_reverb_depth,
            reverb_processed_frames: snapshot.reverb_processed_frames,
            transition_outcome: &snapshot.transition_outcome,
            failed_entries: &snapshot.failed_entries,
            audio_levels: snapshot.audio_levels,
            repeat: &snapshot.repeat,
            error: &snapshot.error,
            backend: &snapshot.backend,
            queue: include_queue.then_some(snapshot.queue.as_ref()),
            queue_entry_ids: include_queue.then_some(&snapshot.queue_entry_ids),
        }
    }
}

fn playback_value(state: &AppState) -> Value {
    let snapshot = state.playback.lock().unwrap_or_else(|e| e.into_inner()).snapshot();
    let (track, status) = *state.stem_render_status.lock().unwrap_or_else(|e| e.into_inner());
    let status = if track == snapshot.track.as_ref().map(|track| track.id) { status } else { Default::default() };
    let mut payload = json!(PlaybackEvent::new(&snapshot, true, status));
    payload["dj_queue_mixes"] = json!(*state.dj_queue_mixes.lock().unwrap_or_else(|e| e.into_inner()));
    payload
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> ApiResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError {
            code: "worker_failed".into(),
            message: e.to_string(),
        })?
        .map_err(Into::into)
}
#[tauri::command]
async fn library_ready(app:tauri::AppHandle)->ApiResult<()> {
 if app.state::<AppState>().startup_ready.swap(true,Ordering::SeqCst){return Ok(());}
 app.state::<AppState>().integrations.activate();
 blocking(move||{load_library(&app)?;Ok(())}).await
}
#[tauri::command]
fn bootstrap_state(state: State<AppState>) -> Value {
 let preferences=state.preferences.lock().unwrap_or_else(|e|e.into_inner()).clone();
 let task=state.task.lock().unwrap_or_else(|e|e.into_inner()).clone();
 json!({"preferences":preferences,"playback":playback_value(&state),"task":task,"preference_error":state.preference_error})
}
#[tauri::command]
async fn bootstrap(app: tauri::AppHandle) -> ApiResult<Value> {
    blocking(move || {
        let library = load_library(&app)?;
        let state = app.state::<AppState>();
        let preferences = state
            .preferences
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let task = state.task.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Ok(json!({
            "library": library,
            "preference_error": state.preference_error,
            "preferences": preferences,
            "playback": playback_value(&state),
            "task": task,
        }))
    })
    .await
}
#[tauri::command]
async fn refresh_library(app: tauri::AppHandle) -> ApiResult<Arc<library::Library>> {
    blocking(move || load_library(&app)).await
}
#[tauri::command]
async fn remove_duplicate_tracks(app: tauri::AppHandle, track_ids: Vec<i64>) -> ApiResult<usize> {
    blocking(move || {
        let state = app.state::<AppState>();
        let task = state.task.lock().unwrap_or_else(|e| e.into_inner());
        anyhow::ensure!(
            !task.running,
            "Wait for the current library task to finish."
        );
        let playback = state.playback.lock().unwrap_or_else(|e| e.into_inner());
        let snapshot = playback.snapshot();
        let selected = track_ids
            .iter()
            .copied()
            .collect::<std::collections::HashSet<_>>();
        anyhow::ensure!(
            !snapshot
                .queue
                .iter()
                .any(|track| selected.contains(&track.id))
                && !snapshot
                    .track
                    .as_ref()
                    .is_some_and(|track| selected.contains(&track.id))
                && !snapshot
                    .audition
                    .as_ref()
                    .is_some_and(|track| selected.contains(&track.track_id)),
            "Clear the selected copies from playback and Up next before removing them."
        );
        let db = musicos_init::database::Db::open(&state.config().db_path.to_string_lossy())?;
        let removed = db.hide_track_records(&track_ids)?;
        if removed > 0 {
            let _ = app.emit("library-changed", json!({ "reason": "metadata" }));
        }
        Ok(removed)
    })
    .await
}
#[tauri::command]
fn save_preferences(state: State<AppState>, preferences: Preferences) -> ApiResult<Preferences> {
    preferences.validate().map_err(AppError::from)?;
    let mut normalized = preferences.normalize();
    let previous = {
        let mut current = state.preferences.lock().unwrap_or_else(|e| e.into_inner());
        // The playback switch owns DJ mode. A settings save can carry an older copy.
        normalized.dj_config.enabled = current.dj_config.enabled;
        preferences::save(&normalized).map_err(AppError::from)?;
        std::mem::replace(&mut *current, normalized.clone())
    };
    if previous.sparklist_beta && !normalized.sparklist_beta {state.analysis.stop_batch();crate::spark_install::cancel();}
    if !previous.sparklist_beta && normalized.sparklist_beta {state.analysis.allow_automatic();}
    let snapshot=state.playback.lock().unwrap_or_else(|e|e.into_inner()).snapshot();
    if previous.skip_silence != normalized.skip_silence {
        state.playback.lock().unwrap_or_else(|e|e.into_inner())
            .send(LocalPlaybackCommand::SetSkipSilence(normalized.skip_silence))
            .map_err(AppError::from)?;
    }
    let track=snapshot.track.as_ref().map(|t|t.id);
    let listening=normalized.listening_for(track);
    // A preview or crossfade owns the shared effects; the playback watcher applies the saved settings once it ends.
    if !listening_deferred(&snapshot) && (previous.listening_for(track) != listening || snapshot.listening!=listening||!snapshot.listening_applied||(snapshot.applied_reverb-listening.reverb).abs()>0.001||(snapshot.applied_reverb_depth-listening.reverb_depth).abs()>0.001) {state.playback.lock().unwrap_or_else(|e|e.into_inner()).send(LocalPlaybackCommand::SetListening(listening)).map_err(AppError::from)?;}
    Ok(normalized)
}
fn analyzed_dj_track(duration:f32,f:Option<&crate::analysis::Features>)->crate::dj_plan::Track<'_>{
    crate::dj_plan::Track{key_index:f.filter(|f|f.key_confidence>=0.5).and_then(|f|f.key_index),duration:f.and_then(|f|f.structure.as_ref()).map(|s|s.duration).unwrap_or(duration),bpm:f.and_then(|f|f.bpm),structure:f.and_then(|f|f.structure.as_ref())}
}
#[derive(Clone, Debug, PartialEq, Serialize)]
struct QueueMix {
    outgoing_entry: u64,
    incoming_entry: u64,
    kind: crate::dj_plan::Kind,
    seconds: f32,
    outgoing_cue: f32,
}

#[derive(Default)]
struct DjQueue {
    upcoming: Vec<u64>,
    mixes: Vec<QueueMix>,
    next: Option<(u64, u64, crate::dj_plan::Plan)>,
}

fn project_dj_queue(
    snapshot: &LocalPlaybackSnapshot,
    current: usize,
    end: usize,
    features: &[Option<crate::analysis::Features>],
    config: &crate::dj_plan::Config,
) -> DjQueue {
    use crate::dj_plan::Kind;
    let window = &snapshot.queue[current..end];
    let entries = &snapshot.queue_entry_ids[current..end];
    let feature = |index: usize| features[index].as_ref();
    let safe_cue = snapshot.position + 2. * snapshot.listening.speed;
    let mut candidates = std::collections::HashMap::new();
    let mut pair = |from: usize, to: usize| candidates.entry((from, to)).or_insert_with(|| {
        crate::dj_plan::plan_after(
            analyzed_dj_track(window[from].duration as f32, feature(from)),
            analyzed_dj_track(window[to].duration as f32, feature(to)),
            config,
            false,
            if from == 0 && snapshot.dj_transition.is_none() { safe_cue } else { 0. },
        )
    }).clone();
    let pins = entries.iter().enumerate().filter(|(_, id)| {
        snapshot.pinned_entries.contains(id)
            || snapshot.failed_entries.contains(id)
            || snapshot.dj_transition.as_ref().is_some_and(|plan| plan.incoming_entry == **id)
    }).map(|(index, _)| index).collect();
    let order = if config.preserve_energy && window.len() > 2 && snapshot.dj_transition.is_none() {
        crate::dj_plan::order_upcoming(window, 1, &pins, |previous, index| {
            let Some(from) = previous else { return 0.; };
            if snapshot.failed_entries.contains(&entries[from]) || snapshot.failed_entries.contains(&entries[index]) {
                return 0.;
            }
            let (a, b) = (feature(from), feature(index));
            let energy = match (a.and_then(|f| f.structure.as_ref()), b.and_then(|f| f.structure.as_ref())) {
                (Some(a), Some(b)) => (a.energy - b.energy).abs() * 2.,
                _ => 0.,
            };
            let mix_value = pair(from, index).map_or(0., |plan| match plan.kind {
                Kind::BeatMatch => 3. + plan.confidence * 0.5,
                Kind::OutroFade => 1.25,
                Kind::Crossfade | Kind::Gapless => 0.,
            });
            crate::analysis::compatibility(a, b) + energy - mix_value
        })
    } else {
        (1..entries.len()).collect()
    };
    let mut forecast = DjQueue {
        upcoming: order.iter().map(|&index| entries[index]).collect(),
        ..Default::default()
    };
    for (from, to) in std::iter::once(0).chain(order.iter().copied())
        .filter(|&index| !snapshot.failed_entries.contains(&entries[index]))
        .collect::<Vec<_>>().windows(2).map(|pair| (pair[0], pair[1]))
    {
        let Some(plan) = pair(from, to) else { continue; };
        let (outgoing_entry, incoming_entry) = (entries[from], entries[to]);
        let mut mix = QueueMix { outgoing_entry, incoming_entry, kind: plan.kind, seconds: plan.duration, outgoing_cue: plan.outgoing_cue };
        if from == 0 {
            if let Some(actual) = snapshot.dj_transition.as_ref().filter(|actual| actual.incoming_entry == incoming_entry) {
                mix.seconds = actual.source_seconds;
                mix.outgoing_cue = actual.outgoing_cue;
                if mix.seconds == 0. {
                    mix.kind = Kind::Gapless;
                } else if (actual.incoming_cue - plan.incoming_cue).abs() > 0.02
                    || (actual.outgoing_cue - plan.outgoing_cue).abs() > 0.02
                {
                    mix.kind = Kind::Crossfade;
                }
            }
            forecast.next = Some((outgoing_entry, incoming_entry, plan));
        }
        forecast.mixes.push(mix);
    }
    forecast
}

fn publish_dj_queue(app: &tauri::AppHandle, state: &AppState, mixes: &[QueueMix]) {
    let mut published = state.dj_queue_mixes.lock().unwrap_or_else(|e| e.into_inner());
    if published.as_slice() != mixes {
        *published = mixes.to_vec();
        drop(published);
        let _ = app.emit("playback", json!({ "dj_queue_mixes": mixes }));
    }
}

#[tauri::command]
async fn audition(state:tauri::State<'_,AppState>,action:String,track_id:Option<i64>)->ApiResult<Value>{
    let preview_listening=track_id.map(|id|state.preferences.lock().unwrap_or_else(|e|e.into_inner()).listening_for(Some(id)));
    let service=state.playback.lock().unwrap_or_else(|e|e.into_inner());
    match action.as_str(){
        "start"=>{
            let id=track_id.ok_or_else(||AppError::from(anyhow::anyhow!("Choose a song to preview")))?;
            let listening=preview_listening.unwrap_or_default();
            service.send(LocalPlaybackCommand::AuditionWith(id,listening)).map_err(AppError::from)?
        },
        "stop"=>service.send(LocalPlaybackCommand::EndAudition).map_err(AppError::from)?,
        "status"=>{},_=>return Err(AppError::from(anyhow::anyhow!("Unknown preview action")))
    }
    let snapshot=service.snapshot();Ok(json!({"preview":snapshot.audition,"error":snapshot.error}))
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum PlaybackAction {
    Play {
        ids: Vec<i64>,
        start_index: usize,
        shuffle: bool,
    },
    Toggle,
    Previous,
    Next,
    Seek {
        position: f32,
    },
    Volume {
        volume: f32,
    },
    Shuffle,
    Repeat,
    Move {
        from: usize,
        to: usize,
    },
    PlayNext { id: i64 },
    AddToQueue { id: i64, index:Option<usize> },
    ClearUpcoming,
    DjMode {
        enabled: bool,
    },
    DjOrder,
    Select {
        index: usize,
    },
    Remove {
        index: usize,
    },
}
fn sequence(ids: Vec<i64>, start: usize, shuffle: bool) -> Result<(Vec<i64>, usize)> {
    anyhow::ensure!(
        !ids.is_empty(),
        "There are no playable tracks in this selection."
    );
    anyhow::ensure!(
        start < ids.len(),
        "The selected track is no longer available."
    );
    let mut ids = ids;
    if shuffle {
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos() as u64;
        for i in (1..ids.len()).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            ids.swap(i, (seed as usize) % (i + 1));
        }
        Ok((ids, 0))
    } else {
        Ok((ids, start))
    }
}
#[tauri::command]
async fn playback(app: tauri::AppHandle, action: PlaybackAction) -> ApiResult<Value> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.playback.lock().unwrap_or_else(|e| e.into_inner());
        let command = match action {
            PlaybackAction::Play {
                ids,
                start_index,
                shuffle,
            } => {
                let config = state.config();
                let db = musicos_init::database::Db::open(
                    config.db_path.to_str().context("Invalid library path")?,
                )?;
                for id in &ids {
                    let t = db
                        .get_track_by_id(*id)?
                        .context("A track is no longer in the library.")?;
                    anyhow::ensure!(
                        Path::new(&t.path).is_file(),
                        "{} is unavailable. Reconnect its folder and rescan.",
                        t.title
                    );
                }
                let dj_mode = service.snapshot().dj_mode;
                let (ids, start_index) = sequence(ids, start_index, shuffle && !dj_mode)?;
                service.send(LocalPlaybackCommand::SetShuffle(shuffle && !dj_mode))?;
                LocalPlaybackCommand::PlayTracks { ids, start_index }
            }
            PlaybackAction::DjMode { enabled } => {
                {
                    let mut prefs = state.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    let mut next = prefs.clone().normalize();
                    next.dj_config.enabled = enabled;
                    preferences::save(&next)?;
                    *prefs = next;
                }
                let client = service.client();
                let mut snapshot = client.snapshot();
                if snapshot.dj_mode != enabled {
                    client.send(LocalPlaybackCommand::SetDjMode(enabled))?;
                    let deadline = std::time::Instant::now() + Duration::from_secs(1);
                    while snapshot.dj_mode != enabled {
                        snapshot = client.wait_for_snapshot(Some(snapshot.revision),
                            deadline.saturating_duration_since(std::time::Instant::now()))
                            .context("DJ mode did not respond")?;
                    }
                }
                drop(service);
                return Ok(playback_value(&state));
            }
            PlaybackAction::DjOrder => {
                anyhow::ensure!(
                    order_dj_queue(&state, &service)? > 0,
                    "Analyze songs in this queue first to order by BPM and key."
                );
                drop(service);
                return Ok(playback_value(&state));
            }
            PlaybackAction::Toggle => LocalPlaybackCommand::PlayPause,
            PlaybackAction::Previous => LocalPlaybackCommand::Previous,
            PlaybackAction::Next => LocalPlaybackCommand::Next,
            PlaybackAction::Seek { position } => {
                anyhow::ensure!(
                    position.is_finite() && position >= 0.,
                    "Invalid playback position"
                );
                LocalPlaybackCommand::SeekAbsolute(position)
            }
            PlaybackAction::Volume { volume } => {
                anyhow::ensure!(volume.is_finite(), "Invalid volume");
                LocalPlaybackCommand::SetVolume(volume.clamp(0., 1.))
            }
            PlaybackAction::Shuffle => LocalPlaybackCommand::ToggleShuffle,
            PlaybackAction::Repeat => LocalPlaybackCommand::CycleRepeat,
            PlaybackAction::Select { index } => LocalPlaybackCommand::SelectQueueIndex(index),
            PlaybackAction::Remove { index } => LocalPlaybackCommand::RemoveQueueIndex(index),
            PlaybackAction::Move { from, to } => LocalPlaybackCommand::MoveQueueItem { from, to },
            PlaybackAction::PlayNext { id } => LocalPlaybackCommand::PlayNext(id),
            PlaybackAction::AddToQueue { id,index } => match index {Some(index)=>LocalPlaybackCommand::InsertQueue{id,index},None=>LocalPlaybackCommand::AddToQueue(id)},
            PlaybackAction::ClearUpcoming => LocalPlaybackCommand::ClearUpcoming,
        };
        service.send(command)?;
        drop(service);
        Ok(playback_value(&state))
    })
    .await
}
fn order_dj_queue(state: &AppState, service: &LocalPlaybackService) -> Result<usize> {
    let snapshot = service.snapshot();
    let config = state.config();
    let start = snapshot.queue_index.map(|i| i + 1).unwrap_or(0);
    let features = crate::analysis::cached_many(
        &config.db_path,
        &snapshot
            .queue
            .iter()
            .map(|t| (t.id, t.path.as_str()))
            .collect::<Vec<_>>(),
    );

    let analyzed = features
        .iter()
        .flatten()
        .filter(|f| f.bpm.is_some() || f.key.is_some())
        .count();
    if analyzed == 0 {
        return Ok(0);
    }
    let artists = snapshot
        .queue
        .iter()
        .map(|t| t.artist.as_str())
        .collect::<Vec<_>>();
    let order = dj_order(&features, &artists, start, snapshot.queue_index);
    let mut positions = (0..snapshot.queue.len()).collect::<Vec<_>>();
    for (offset, index) in order.into_iter().enumerate() {
        let from = positions.iter().position(|p| *p == index).unwrap();
        let to = start + offset;
        if from != to {
            service.send(LocalPlaybackCommand::MoveQueueItem { from, to })?;
            let token = positions.remove(from);
            positions.insert(to, token);
        }
    }
    Ok(analyzed)
}
fn dj_order(
    features: &[Option<crate::analysis::Features>],
    artists: &[&str],
    start: usize,
    mut previous: Option<usize>,
) -> Vec<usize> {
    let mut remaining = (start..features.len()).collect::<Vec<_>>();
    let mut order = Vec::new();
    while !remaining.is_empty() {
        let selected = remaining
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let score = |index: usize| {
                    crate::analysis::compatibility(
                        previous.and_then(|p| features[p].as_ref()),
                        features[index].as_ref(),
                    ) + if previous.is_some_and(|p| artists[p] == artists[index]) {
                        0.25
                    } else {
                        0.
                    }
                };
                score(**a).total_cmp(&score(**b))
            })
            .map(|(i, _)| i)
            .unwrap();
        let index = remaining.remove(selected);
        order.push(index);
        previous = Some(index);
    }
    order
}
#[tauri::command]
async fn sparklist(
    app: tauri::AppHandle,
    request: crate::spark_commands::Request,
) -> ApiResult<crate::spark_commands::State> {
    blocking(move || {
        let state = app.state::<AppState>();
        let config = state.config();
        let repo = LocalLibraryRepository::new(&config.db_path, &config.media_dir);
        let runtime = app
            .path()
            .resource_dir()?
            .join(crate::platform::onnx_resource());
        let setup = crate::spark_commands::Setup::for_library(&config.db_path, runtime,app.path().resource_dir()?,state.preferences.lock().unwrap_or_else(|e|e.into_inner()).sparklist_beta);
        match &request {
            crate::spark_commands::Request::RemoveModel=>state.analysis.stop_batch(),
            crate::spark_commands::Request::InstallStaged|crate::spark_commands::Request::Install{..}=>state.analysis.allow_automatic(),
            _=>{}
        }
        let mut value=crate::spark_commands::execute(&repo, &setup, request)?;let analysis=state.analysis.progress();value.analysis=crate::spark_commands::Activity{running:analysis.running,paused:analysis.paused,processed:analysis.processed,total:analysis.total};Ok(value)
    })
    .await
}
#[tauri::command]
async fn audio_tempos(app:tauri::AppHandle)->ApiResult<Value>{
 blocking(move||{let state=app.state::<AppState>();let config=state.config();let database=musicos_init::database::Db::open(&config.db_path.to_string_lossy())?;let tracks=database.get_tracks()?;let tempos=crate::analysis::cached_rhythms(&config.db_path,&tracks.iter().map(|t|(t.id,t.path.as_str())).collect::<Vec<_>>())?;Ok(json!({"running":state.analysis.progress().running,"tempos":tempos.into_iter().map(|(track_id,bpm,beat_offset)|json!({"track_id":track_id,"bpm":bpm,"beat_offset":beat_offset})).collect::<Vec<_>>()}))}).await
}
fn installed_spark_model(
    app: &tauri::AppHandle,
    db: &Path,
    state: &AppState,
) -> Option<(PathBuf, PathBuf, bool)> {
    let resources = app.path().resource_dir().ok()?;
    let setup = crate::spark_commands::Setup::for_library(
        db,
        resources.join(crate::platform::onnx_resource()),
        resources,
        state.preferences.lock().unwrap_or_else(|e| e.into_inner()).sparklist_beta,
    );
    (setup.evaluation && setup.dir.join("manifest.json").is_file())
        .then_some((setup.dir, setup.runtime, setup.evaluation))
}

#[tauri::command]
async fn audio_analysis(
    app: tauri::AppHandle,
    action: String,
    ids: Option<Vec<i64>>,
) -> ApiResult<crate::analysis::Status> {
    blocking(move || {
        let state = app.state::<AppState>();
        let config = state.config();
        if action == "analyze_seed" && state.analysis.snapshot().running {
            let repo=LocalLibraryRepository::new(&config.db_path,&config.media_dir);
            let tracks=repo.snapshot(&LibraryQuery::default())?.tracks.into_iter().filter(|t|ids.as_ref().is_some_and(|ids|ids.contains(&t.id))).map(|t|(t.id,t.path,t.duration as i64)).collect();
            let setup=crate::spark_commands::Setup::for_library(&config.db_path,app.path().resource_dir()?.join(crate::platform::onnx_resource()),app.path().resource_dir()?,state.preferences.lock().unwrap_or_else(|e|e.into_inner()).sparklist_beta);
            let model=setup.evaluation.then_some((setup.dir,setup.runtime,setup.evaluation));
            if state.analysis.request_seeds(tracks,model){return Ok(state.analysis.snapshot());}
        }
        if matches!(action.as_str(),"start"|"analyze_seed"|"rescan"|"rescan_all") {
            if action=="analyze_seed" {state.analysis.prioritize_seed(ids.clone().unwrap_or_default());}
            let repo = LocalLibraryRepository::new(&config.db_path, &config.media_dir);
            let snapshot = repo.snapshot(&LibraryQuery::default())?;
            let mut tracks = snapshot
                .tracks
                .into_iter()
                .filter(|t| Path::new(&t.path).is_file())
                .filter(|t| action=="analyze_seed" || ids.as_ref().is_none_or(|ids| ids.contains(&t.id)))
                .collect::<Vec<_>>();
            if action=="rescan" {tracks.retain(|t|crate::analysis::cached_current(&config.db_path,t.id,&t.path).is_none()||crate::desktop_metadata::cached(&config.db_path,t).is_none_or(|m|m.probe_error.is_some()));}
            if let Some(ids) = &ids {
                tracks.sort_by_key(|t| ids.iter().position(|id| *id == t.id).unwrap_or(usize::MAX));
            }
            let model = installed_spark_model(&app, &config.db_path, &state);
            let tracks=tracks.into_iter().map(|t|(t.id,t.path,t.duration as i64)).collect();
            if action.starts_with("rescan") {
                state.analysis.rescan(config.db_path.clone(),tracks,model,action=="rescan_all")?;
                let notify=app.clone();let worker=state.analysis.clone();
                std::thread::spawn(move||{while worker.progress().running{std::thread::sleep(Duration::from_millis(250));}let _=notify.emit("audio-rescanned",());let _=notify.emit("library-changed",json!({"reason":"analysis"}));});
            } else {state.analysis.start_with_model(
                config.db_path.clone(),
                tracks,
                model,
            )?;}
        } else if action != "status" {
            state.analysis.control(&action)?;
        }
        let mut status = state.analysis.snapshot();
        {
            // Coverage is persisted cache state, not the current worker batch.
            let repo = LocalLibraryRepository::new(&config.db_path, &config.media_dir);
            status.features = crate::analysis::cached_many(
                &config.db_path,
                &repo
                    .snapshot(&LibraryQuery::default())?
                    .tracks
                    .iter()
                    .map(|t| (t.id, t.path.as_str()))
                    .collect::<Vec<_>>(),
            )
            .into_iter()
            .flatten()
            .collect();
        }
        Ok(status)
    })
    .await
}
#[derive(Debug, Deserialize)]
struct TaskRequest {
    kind: String,
    #[serde(default)]
    paths: Vec<PathBuf>,
    root: Option<PathBuf>,
    album_id: Option<String>,
    #[serde(default)]
    dropped: bool,
}

#[derive(Default)]
struct LibraryTaskQueue {
    pending: VecDeque<TaskRequest>,
}

impl LibraryTaskQueue {
    fn admit(&mut self, active: &Task, request: TaskRequest) -> Result<Option<TaskRequest>> {
        if !active.running {
            return Ok(Some(request));
        }
        anyhow::ensure!(
            request.kind == "copy" && request.dropped && active.kind != "organize",
            "Wait for the current task to finish, or cancel it first."
        );
        self.pending.push_back(request);
        Ok(None)
    }
}

fn begin_task(state: &AppState, kind: &str) -> Result<()> {
    anyhow::ensure!(!crate::file_organization::pending(&state.config().db_path)?,"Finish interrupted file organization before rescanning or importing. Open Smartly organize my files and retry recovery.");
    let mut task = state.task.lock().unwrap_or_else(|e| e.into_inner());
    anyhow::ensure!(
        !task.running,
        "Wait for the current task to finish, or cancel it first."
    );
    state.cancel.store(false, Ordering::Relaxed);
    *task = Task {
        activity_id:Some(crate::activity::id(kind)),
        running: true,
        kind: kind.into(),
        message: "Starting…".into(),
        ..Default::default()
    };
    Ok(())
}
#[tauri::command]
async fn inspect_import(paths: Vec<PathBuf>) -> ApiResult<bool> {
    blocking(move || {
        anyhow::ensure!(!paths.is_empty(), "Drop music files or folders.");
        for path in &paths {
            anyhow::ensure!(path.exists(), "{} is unavailable.", path.display());
        }
        Ok(paths.iter().all(|p| p.is_dir()))
    })
    .await
}
#[tauri::command]
fn library_task(app: tauri::AppHandle, request: TaskRequest) -> ApiResult<()> {
    if !["reference", "copy", "rescan", "enrich", "sync"].contains(&request.kind.as_str()) {
        return Err(AppError {
            code: "invalid_task".into(),
            message: "Unknown task".into(),
        });
    }
    let state = app.state::<AppState>();
    let mut queue = state.library_task_queue.lock().unwrap_or_else(|e| e.into_inner());
    let active = state.task.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(mut request) = queue.admit(&active, request)? else {
        return Ok(());
    };
    start_library_task(&app, &state, &request.kind)?;
    drop(queue);
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        loop {
            let mut finished = run_library_task(app.clone(), request);
            let mut queue = state.library_task_queue.lock().unwrap_or_else(|e| e.into_inner());
            finished.cancelled = state.cancel.load(Ordering::Relaxed);
            let changed = finished.kind != "enrich";
            emit_task(&app, finished);
            if changed {
                let _ = app.emit("library-changed",json!({"reason":"metadata"}));
            }
            let Some(next) = queue.pending.pop_front() else { break };
            if let Err(error) = start_library_task(&app, &state, &next.kind) {
                queue.pending.clear();
                emit_task(&app, Task {
                    kind: next.kind,
                    message: "Queued imports could not start".into(),
                    error: Some(format!("{error:#}")),
                    ..Default::default()
                });
                break;
            }
            request = next;
        }
    });
    Ok(())
}

fn start_library_task(app: &tauri::AppHandle, state: &AppState, kind: &str) -> Result<()> {
    begin_task(state, kind)?;
    let initial = state.task.lock().unwrap_or_else(|e| e.into_inner()).clone();
    emit_task(app, initial);
    Ok(())
}

fn run_library_task(app: tauri::AppHandle, request: TaskRequest) -> Task {
    let state = app.state::<AppState>();
    let config = state.config();
    let kind = request.kind.clone();
    let report = (|| -> Result<String> {
            let repo = LocalLibraryRepository::new(&config.db_path, &config.media_dir);
            if kind == "sync" {
                let root = request.root.as_deref().unwrap_or(&config.media_dir);
                let target = ApiClient::new(&config.device_target)?;
                let profile = config
                    .format_profiles
                    .iter()
                    .find(|p| p.id == config.selected_sync_profile)
                    .or_else(|| config.format_profiles.first())
                    .context("No sync format configured")?;
                let p = musicos_desktop::sync::sync_files(
                    root,
                    None,
                    &target,
                    &profile.to_transcode_options(),
                    &state.cancel,
                    |p| {
                        emit_task(
                            &app,
                            Task {
                                running: true,
                                kind: kind.clone(),
                                processed: p.uploaded + p.skipped + p.failed,
                                total: p.found,
                                message: p.current.clone(),
                                error: None,
                                cancelled: p.cancel_requested,
                                activity_id:None,
                            },
                        )
                    },
                )?;
                storage::append_sync_history(&p)?;
                anyhow::ensure!(
                    p.failed == 0,
                    "{} file transfers failed: {}",
                    p.failed,
                    p.errors.join("; ")
                );
                return Ok(format!(
                    "{} files transferred; {} unchanged.",
                    p.uploaded, p.skipped
                ));
            }
            if kind == "enrich" {
                let library = load_library(&app)?;
                let (ids, albums) = if let Some(id) = request.album_id.as_deref() {
                    let ids = library.albums.iter().find(|album| album.id == id)
                        .context("This album is no longer in your library")?.track_ids.clone();
                    (ids.clone(),vec![ids])
                } else {
                    let ids = library.tracks.iter().map(|track|track.id).collect();
                    let albums = library.albums.iter().map(|album|album.track_ids.clone()).collect();
                    (ids,albums)
                };
                let p = musicos_desktop::local::enrichment::find_metadata_suggestions_for_albums(
                    &config.db_path,
                    &ids,
                    &albums,
                    &config.enrichment,
                    &config.artwork,
                    &state.cancel,
                    true,
                    |p| {
                        emit_task(
                            &app,
                            Task {
                                running: true,
                                kind: kind.clone(),
                                processed: p.processed,
                                total: p.total,
                                message: p.current,
                                ..Default::default()
                            },
                        )
                    },
                )?;
                return Ok(format!(
                    "Suggestions for {} songs · No confident match for {} · {} lookup errors. No changes applied.",
                    p.review, p.unmatched, p.failed
                ));
            }
            if kind == "reference" {
                anyhow::ensure!(!request.paths.is_empty(), "Choose a folder.");
                for path in &request.paths {
                    if state.cancel.load(Ordering::Relaxed) {
                        return Ok("Cancelled.".into());
                    }
                    repo.add_reference_source(path)?;
                }
            }
            let report_index = |p: musicos_init::media::ScanProgress| {
                emit_task(
                    &app,
                    Task {
                        running: true,
                        kind: kind.clone(),
                        processed: p.processed,
                        total: p.discovered,
                        message: p.current_root.unwrap_or_else(|| "Indexing music…".into()),
                        ..Default::default()
                    },
                )
            };
            let mut drop_scan = None;
            if kind == "copy" {
                let unpacked = crate::music_zip::unpack(&request.paths, &state.cancel, |processed, total, name| {
                    emit_task(&app, Task { running: true, kind: kind.clone(), processed, total, message: format!("Unpacking {name}"), ..Default::default() })
                })?;
                let skip_library_files = request.dropped
                    && state
                        .preferences
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .copy_only_non_library_drops;
                let db = if request.dropped || request.root.is_some() {
                    repo.ensure_ready()?;
                    Some(musicos_init::database::Db::open_background(
                        config.db_path.to_str().context("library database path is not valid UTF-8")?,
                    )?)
                } else {
                    None
                };
                let sources = if let Some(db) = &db {
                    db.library_sources()?
                } else {
                    Vec::new()
                };
                let target = if let Some(root) = request.root.as_deref() {
                    let target = root
                        .canonicalize()
                        .context("The drop destination is unavailable. Check Music folders.")?;
                    let known = sources.iter().any(|source| {
                        source.enabled
                            && source.available
                            && Path::new(&source.path).canonicalize().is_ok_and(|p| p == target)
                    });
                    anyhow::ensure!(
                        known,
                        "Choose an available Music folder before copying dropped music."
                    );
                    target
                } else {
                    config.media_dir.clone()
                };
                let excluded_roots = if skip_library_files {
                    sources.into_iter().map(|source| PathBuf::from(source.path)).collect()
                } else {
                    Vec::new()
                };
                let (p, paths) = musicos_desktop::library_import::import_managed_library_excluding(
                    &unpacked.paths,
                    &target,
                    &excluded_roots,
                    &state.cancel,
                    |p| {
                        emit_task(
                            &app,
                            Task {
                                running: true,
                                kind: kind.clone(),
                                processed: p.processed,
                                total: p.found,
                                message: p.current.clone(),
                                ..Default::default()
                            },
                        )
                    },
                )?;
                if request.dropped {
                    let db = db.as_ref().context("Drop library is unavailable")?;
                    let (scan, ids) = musicos_init::media::index_library_paths_with_progress(
                        db,
                        &paths,
                        &state.cancel,
                        report_index,
                    )?;
                    if !ids.is_empty() && !scan.cancelled {
                        let mut tracks = Vec::new();
                        for &id in &ids {
                            if let Some(track) = db.get_track_by_id(id)? {
                                tracks.push((id, track.path, track.duration as i64));
                            }
                        }
                        state.analysis.analyze_imports(
                            config.db_path.clone(),
                            tracks,
                            installed_spark_model(&app, &config.db_path, &state),
                        )?;
                    }
                    drop_scan = Some((scan, ids));
                }
                anyhow::ensure!(
                    p.failed == 0,
                    "{} files could not be imported: {}",
                    p.failed,
                    p.errors.join("; ")
                );
            }
            let (p, drop_ids) = match drop_scan {
                Some((scan, ids)) => (scan, Some(ids)),
                None => {
                    let mode = if kind == "rescan" {
                        musicos_init::media::ScanMode::Full
                    } else {
                        musicos_init::media::ScanMode::Changed
                    };
                    (repo.scan(mode, &state.cancel, report_index)?, None)
                }
            };
            if config.enrichment.enabled && !state.cancel.load(Ordering::Relaxed)
                && drop_ids.as_ref().is_none_or(|ids| !ids.is_empty())
            {
                let ids = match drop_ids {
                    Some(ids) => ids,
                    None => repo.snapshot(&LibraryQuery::default())?.tracks.iter().map(|t|t.id).collect(),
                };
                let _=musicos_desktop::local::enrichment::find_metadata_suggestions(&config.db_path,&ids,&config.enrichment,&config.artwork,&state.cancel,false,|progress|emit_task(&app,Task{running:true,kind:kind.clone(),processed:progress.processed,total:progress.total,message:format!("Finding suggestions · {}",progress.current),..Default::default()}));
            }
            Ok(format!("{} files indexed. Metadata suggestions are ready for review.", p.indexed))
    })();
    let (message, error) = match report {
        Ok(m) => (m, None),
        Err(e) => ("Task failed".into(), Some(format!("{e:#}"))),
    };
    Task {
        kind,
        message,
        error,
        ..Default::default()
    }
}
#[tauri::command]
fn cancel_task(state: State<AppState>) {
    let mut queue = state.library_task_queue.lock().unwrap_or_else(|e| e.into_inner());
    queue.pending.clear();
    state.cancel.store(true, Ordering::Relaxed)
}
#[tauri::command]
async fn metadata_edit(
    app: tauri::AppHandle,
    ids: Vec<i64>,
    patch: crate::metadata::MetadataPatch,
    write_files:Option<bool>,
    revisions:Option<Vec<(i64,i64)>>,
) -> ApiResult<usize> {
    blocking(move || {
        let state=app.state::<AppState>();let guard=write_files.unwrap_or(false).then(||state.playback.lock().unwrap_or_else(|e|e.into_inner()));if let Some(service)=&guard{anyhow::ensure!(!service.snapshot().is_playing,"Pause playback before writing music files");anyhow::ensure!(revisions.as_ref().is_some_and(|r|r.len()==ids.len()),"Review these songs before writing files");}
        let reviews=revisions.unwrap_or_default().into_iter().map(|(id,revision)|(id,revision,String::new())).collect::<Vec<_>>();
        let changed = crate::metadata::edit_with_files(&state.config().db_path, &ids, patch,write_files.unwrap_or(false),&reviews)?;
        let _ = app.emit("library-changed",json!({"reason":"metadata","track_ids":ids}));
        Ok(changed)
    })
    .await
}
#[tauri::command]
fn controller(app:tauri::AppHandle,window:tauri::WebviewWindow,request:crate::controller::Request)->crate::controller::Status{let service=app.state::<crate::controller::Service>();match request{crate::controller::Request::Configure{active,sequence}=>service.configure(window.label().into(),active,sequence,app.state::<AppState>().preferences.lock().unwrap_or_else(|e|e.into_inner()).controller.clone()),crate::controller::Request::Feedback{kind,key,track_id}=>{if app.state::<AppState>().controller_feedback_allowed(kind,track_id){service.feedback(window.label().into(),kind,key,track_id);}},crate::controller::Request::Stop=>service.stop(),crate::controller::Request::Status=>{}}service.status()}
#[tauri::command]
async fn trackpad_feedback(app:tauri::AppHandle,window:tauri::WebviewWindow,request:crate::haptics::Request){crate::haptics::request(app,window,request).await}
#[tauri::command]
async fn lyric_edition(app:tauri::AppHandle,request:crate::lyric_edition::Request)->ApiResult<Value>{blocking(move||crate::lyric_edition::action(&app.state::<AppState>().config().db_path,request)).await}
#[tauri::command]
async fn visualizer(app:tauri::AppHandle,window:tauri::WebviewWindow,request:crate::visualizer::Request)->ApiResult<crate::visualizer::Status>{
    #[cfg(not(target_os="macos"))]
    {let _=(app,window,request);return Err(AppError::from(anyhow::anyhow!("The native visualizer is currently available on macOS desktop.")));}
    #[cfg(target_os="macos")]
    {
        if window.label()!="main"{return Err(AppError::from(anyhow::anyhow!("Open visualizers in the musicOS player window")));}
        let state=app.state::<AppState>();
        match request.action.as_str(){
            "status"=>Ok(state.visualizer.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map(|s|s.status()).unwrap_or_default()),
            "close"=>{let session=state.visualizer.lock().unwrap_or_else(|e|e.into_inner()).take();let status=session.as_ref().map(|s|s.status()).unwrap_or_default();drop(session);Ok(status)},
            "refresh"=>{let mut owned=state.visualizer.lock().unwrap_or_else(|e|e.into_inner());let session=owned.as_mut().ok_or_else(||AppError::from(anyhow::anyhow!("Open the visualizer first")))?;if let Some(settings)=request.settings{session.update(settings);}Ok(session.status())},
            "open"=>{
                let settings=request.settings.unwrap_or_default();let client=state.playback.lock().unwrap_or_else(|e|e.into_inner()).client();let (send,receive)=tokio::sync::oneshot::channel();
                window.with_webview(move|web|{let state=app.state::<AppState>();let mut owned=state.visualizer.lock().unwrap_or_else(|e|e.into_inner());let result=(||->anyhow::Result<crate::visualizer::Status>{if let Some(session)=owned.as_ref(){session.update(settings);return Ok(session.status());}let session=unsafe{crate::visualizer::surface::Session::render(web.inner(),client,settings,app.clone())}?;let status=session.status();*owned=Some(session);Ok(status)})();let _=send.send(result.map_err(AppError::from));}).map_err(|e|AppError::from(anyhow::anyhow!(e)))?;
                receive.await.map_err(|_|AppError::from(anyhow::anyhow!("The visualizer window closed during startup")))?
            },
            _=>Err(AppError::from(anyhow::anyhow!("Unknown visualizer action")))
        }
    }
}
#[tauri::command]
async fn apple_enrichment(app:tauri::AppHandle,request:crate::apple_enrichment::Request)->ApiResult<Value>{blocking(move||{let state=app.state::<AppState>();let changed=request.action=="transfer_playlist";let value=crate::apple_enrichment::action(&app,&state.config().db_path,request)?;if changed{let _=app.emit("library-changed",json!({"reason":"collections"}));}if let Some(path)=value["staticPath"].as_str(){allow_art(&app,path);}Ok(value)}).await}

#[tauri::command]
async fn lyrics(app:tauri::AppHandle,request:crate::lyrics::Request)->ApiResult<Value>{blocking(move||{let state=app.state::<AppState>();let _guard=if request.action=="write_tags"{let guard=state.playback.lock().unwrap_or_else(|e|e.into_inner());anyhow::ensure!(!guard.snapshot().is_playing,"Pause playback before writing music files");Some(guard)}else{None};let edits=matches!(request.action.as_str(),"save"|"select"|"undo");let result=crate::lyrics::execute(&state.config().db_path,request)?;if edits{state.icloud.mark_dirty();}Ok(result)}).await}
#[tauri::command]
async fn lyric_translation(app: tauri::AppHandle, request: crate::translation::Request) -> ApiResult<crate::translation::Response> {
    blocking(move || crate::translation::execute(&app.state::<AppState>().config().db_path, request)).await
}
#[tauri::command]
async fn extensions(app: tauri::AppHandle, request: crate::extensions::Request) -> ApiResult<Value> {
    blocking(move || {
        let changes = matches!(request.action.as_str(), "install" | "install_folder" | "reload" | "enable" | "remove");
        let result = crate::extensions::execute(request)?;
        if changes {
            let state = app.state::<AppState>();
            state.song_mods.apply(crate::extensions::allows(crate::song_mods::PERMISSION), &state.playback_client())?;
        }
        Ok(result)
    }).await
}
#[tauri::command]
async fn extension_file(request: crate::extensions::FileRequest) -> ApiResult<Option<String>> {
    blocking(move || crate::extensions::file(request)).await
}
#[tauri::command]
async fn song_mods(app: tauri::AppHandle, request: crate::song_mods::Request) -> ApiResult<Value> {
    blocking(move || crate::song_mods::execute(&app, request)).await
}
/// The playing cover as image data, because extension frames cannot open files.
#[tauri::command]
async fn extension_artwork(app: tauri::AppHandle, path: String) -> ApiResult<String> {
    use base64::Engine;
    let output = artwork_rendition(app, path, 640).await?;
    blocking(move || {
        let kind = if output.ends_with(".png") { "png" } else if output.ends_with(".webp") { "webp" } else { "jpeg" };
        let bytes = std::fs::read(output)?;
        anyhow::ensure!(bytes.len() <= 4 * 1024 * 1024, "This cover is too large.");
        Ok(format!("data:image/{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
    }).await
}
#[tauri::command]
async fn metadata_files(app:tauri::AppHandle,action:String,ids:Option<Vec<i64>>,id:Option<String>,write_files:Option<bool>)->ApiResult<Value>{blocking(move||{let config=app.state::<AppState>().config();match action.as_str(){"inspect"=>{let database=musicos_init::database::Db::open(&config.db_path.to_string_lossy())?;let ids=ids.context("Choose songs")?;let values=ids.iter().map(|id|database.metadata_values(*id)).collect::<Result<Vec<_>>>()?;let files=if write_files.unwrap_or(false){crate::file_tags::preflight(&config.db_path,&ids)?}else{Value::Null};Ok(json!({"values":values,"files":files}))},"status"=>crate::file_tags::status(&config.db_path),"undo_lyrics"=>{let state=app.state::<AppState>();let guard=state.playback.lock().unwrap_or_else(|e|e.into_inner());anyhow::ensure!(!guard.snapshot().is_playing,"Pause playback before restoring music files");crate::file_tags::undo_plain_lyrics(&config.db_path,&id.context("Choose a file change")?)?;crate::file_tags::status(&config.db_path)},"recover"=>{let state=app.state::<AppState>();let guard=state.playback.lock().unwrap_or_else(|e|e.into_inner());anyhow::ensure!(!guard.snapshot().is_playing,"Pause playback before retrying file recovery");crate::file_tags::recover(&config.db_path)?;crate::file_organization::recover(&config.db_path)?;crate::source_forget::recover(&config.db_path)?;let _=app.emit("library-changed",json!({"reason":"metadata"}));crate::file_tags::status(&config.db_path)},"remove"=>{crate::file_tags::remove_backup(&config.db_path,&id.context("Choose a backup")?)?;crate::file_tags::status(&config.db_path)},_=>anyhow::bail!("Unknown backup action")}}).await}
#[tauri::command]
async fn album_metadata(app: tauri::AppHandle, request: crate::album_metadata::Request) -> ApiResult<Value> {
    blocking(move || {
        let state = app.state::<AppState>();
        let config = state.config();
        if request.action == "stage_cover" {
            let result=crate::album_metadata::stage_cover(&config.db_path,&request)?;
            if let Some(path)=result["imported_cover"]["path"].as_str(){allow_art(&app,path);}
            return Ok(result);
        }
        let cached = (!matches!(request.action.as_str(),"apply"|"apply_cover"|"apply_positions"))
            .then(|| state.library_snapshot.lock().unwrap_or_else(|e| e.into_inner()).clone())
            .flatten();
        let library = match cached {
            Some(library) => library,
            None => load_library(&app)?,
        };
        let allow_comparison = |album: &Value| {
            if let Some(path) = album["cover"].as_str() {
                allow_art(&app, path);
            }
            if let Some(rows) = album["rows"].as_array() {
                for row in rows {
                    if let Some(path) = row["candidate"]["artwork_path"].as_str() {
                        allow_art(&app, path);
                    }
                }
            }
        };
        match request.action.as_str() {
            "summary" => crate::album_metadata::summary(&config.db_path, &library),
            "select_release"=>{
                let id=request.album_id.as_deref().context("Choose an album")?;let album=library.albums.iter().find(|a|a.id==id).context("Album is unavailable")?;
                musicos_desktop::local::enrichment::select_release_choice(&config.db_path,&album.track_ids,request.release_id.as_deref().context("Choose a release")?,config.enrichment.download_artwork,&config.artwork)?;
                let result=crate::album_metadata::detail(&config.db_path,&library,id)?;allow_comparison(&result);Ok(json!({"album":result}))
            }
            "detail" => {
                let id = request.album_id.as_deref().context("Choose an album")?;
                let album = crate::album_metadata::detail(&config.db_path, &library, id)?;
                allow_comparison(&album);
                Ok(json!({"album": album}))
            }
            "list" => {
                let result = crate::album_metadata::list(&config.db_path, &library, request.search.as_deref().unwrap_or(""))?;
                for album in result["albums"].as_array().into_iter().flatten() {
                    allow_comparison(album);
                }
                Ok(result)
            }
            "apply" | "apply_cover" | "apply_positions" => {
                let guard = request.write_files.unwrap_or(false)
                    .then(|| state.playback.lock().unwrap_or_else(|e| e.into_inner()));
                if let Some(service) = &guard {
                    anyhow::ensure!(!service.snapshot().is_playing, "Pause playback before writing music files");
                }
                let result = if request.action=="apply" {
                    crate::album_metadata::apply(&config.db_path,&library,request)?
                } else {
                    crate::album_metadata::apply_manual(&config.db_path,&library,request)?
                };
                let _ = app.emit("library-changed", json!({"reason":"metadata"}));
                Ok(result)
            }
            _ => anyhow::bail!("Unknown album review action"),
        }
    }).await
}
#[tauri::command]
async fn metadata_workspace(app:tauri::AppHandle,request:crate::metadata::WorkspaceRequest)->ApiResult<Value>{
    blocking(move||{let state=app.state::<AppState>();let guard=if request.action=="undo"&&crate::file_tags::restores_files(&state.config().db_path,request.id.context("Choose a change")?)?{let guard=state.playback.lock().unwrap_or_else(|e|e.into_inner());anyhow::ensure!(!guard.snapshot().is_playing,"Pause playback before restoring music files");Some(guard)}else{None};let _guard=guard;let mutating=matches!(request.action.as_str(),"apply"|"undo");let mut result=crate::metadata::workspace(&app.state::<AppState>().config().db_path,request)?;
    if let Some(items)=result.get_mut("items").and_then(Value::as_array_mut){for item in items {
        if let Some(id)=item["track_id"].as_i64(){if let Some(Some(path))=app.state::<AppState>().album_artwork.lock().unwrap_or_else(|e|e.into_inner()).get(&id){item["current_artwork"]=path.to_string_lossy().into_owned().into();}}
        for path in [item["current_artwork"].as_str(),item["candidate"]["artwork_path"].as_str()].into_iter().flatten(){allow_art(&app,path);}
    }}
    if mutating{let _=app.emit("library-changed",json!({"reason":"metadata"}));}Ok(result)}).await
}
#[tauri::command]
async fn metadata_review(
    app: tauri::AppHandle,
    track_id: Option<i64>,
    accept: Option<bool>,
) -> ApiResult<Value> {
    blocking(move || {
        let config = app.state::<AppState>().config();
        if let Some(id) = track_id {
            if accept.unwrap_or(false) {
                musicos_desktop::local::accept_metadata_review(&config.db_path, id)?;
            } else {
                musicos_desktop::local::dismiss_metadata_review(&config.db_path, id)?;
            }
        }
        Ok(serde_json::to_value(
            musicos_desktop::local::load_metadata_review_items(&config.db_path, 200)?,
        )?)
    })
    .await
}
#[tauri::command]
async fn collections(
    app: tauri::AppHandle,
    request: Option<crate::collections::Request>,
) -> ApiResult<Vec<crate::collections::Collection>> {
    blocking(move || {
        let config = app.state::<AppState>().config();
        let repo = LocalLibraryRepository::new(&config.db_path, &config.media_dir);
        let items = if let Some(request) = request {
            let items = crate::collections::change(&repo, request)?;
            app.state::<AppState>().icloud.mark_dirty();
            items
        } else {
            crate::collections::list(&repo)?
        };
        for item in &items {
            if let Some(path) = &item.artwork {
                allow_art(&app, path);
            }
        }
        Ok(items)
    })
    .await
}
#[tauri::command]
async fn playlist_file(
    app: tauri::AppHandle,
    action: String,
    id: Option<String>,
    path: String,
) -> ApiResult<Value> {
    blocking(move || {
        let config = app.state::<AppState>().config();
        let repo = LocalLibraryRepository::new(&config.db_path, &config.media_dir);
        let result =
            crate::collections::file_action(&repo, &action, id.as_deref(), Path::new(&path))?;
        if action != "export" {
            app.state::<AppState>().icloud.mark_dirty();
        }
        for item in crate::collections::list(&repo)? {
            if let Some(path) = item.artwork {
                allow_art(&app, &path);
            }
        }
        Ok(result)
    })
    .await
}
#[tauri::command]
async fn home_activity(app:tauri::AppHandle)->ApiResult<crate::home::Activity>{blocking(move||{
 let config=app.state::<AppState>().config();let database=musicos_init::database::Db::open(&config.db_path.to_string_lossy())?;
 Ok(crate::home::summarize(database.get_tracks()?.into_iter().map(|t|(t.id,t.play_count,t.last_played))))
}).await}
#[tauri::command]
async fn spark_recommendations(app:tauri::AppHandle,current:Option<i64>)->ApiResult<Vec<crate::spark_recommendations::Recommendation>>{blocking(move||{
 let state=app.state::<AppState>();let config=state.config();let repo=LocalLibraryRepository::new(&config.db_path,&config.media_dir);
 let items=crate::collections::list(&repo)?;if !items.iter().any(|c|c.kind=="audio"){return Ok(vec![]);}
 let library=repo.snapshot(&LibraryQuery::default())?;
 let database=musicos_init::database::Db::open(&config.db_path.to_string_lossy())?;
 let mut played=database.get_tracks()?.into_iter().filter(|t|t.last_played.is_some_and(|time|time>0)).collect::<Vec<_>>();played.sort_by_key(|t|(std::cmp::Reverse(t.last_played),t.id));
 let recent=played.iter().take(12).map(|t|t.id).collect::<Vec<_>>();
 let beta=state.preferences.lock().unwrap_or_else(|e|e.into_inner()).sparklist_beta;
 let setup=crate::spark_commands::Setup::for_library(&config.db_path,app.path().resource_dir()?.join(crate::platform::onnx_resource()),app.path().resource_dir()?,beta);
 let audio=if beta{crate::spark_engine::read_manifest(&setup.dir,setup.evaluation).ok().map(|manifest|crate::embeddings::candidates(&config.db_path,&library.tracks,&format!("{}@{}",manifest.id,manifest.revision))).unwrap_or_default()}else{vec![]};
 Ok(crate::spark_recommendations::rank(&items,&library.tracks,&audio,current,&recent))
}).await}
#[tauri::command]
async fn playlist_suggestions(app:tauri::AppHandle,id:String)->ApiResult<Value>{blocking(move||{
 let state=app.state::<AppState>();let config=state.config();let repo=LocalLibraryRepository::new(&config.db_path,&config.media_dir);let item=crate::collections::list(&repo)?.into_iter().find(|c|c.id==id).context("Playlist no longer exists")?;anyhow::ensure!(item.kind=="manual","Suggestions are for manual playlists");
 let beta=state.preferences.lock().unwrap_or_else(|e|e.into_inner()).sparklist_beta;if !beta{return Ok(json!({"ids":[],"state":"setup","message":"Enable Sparklist audio suggestions in Audio settings."}));}
 let setup=crate::spark_commands::Setup::for_library(&config.db_path,app.path().resource_dir()?.join(crate::platform::onnx_resource()),app.path().resource_dir()?,beta);
 let manifest=match crate::spark_engine::read_manifest(&setup.dir,setup.evaluation){Ok(value)=>value,Err(_)=>return Ok(json!({"ids":[],"state":"setup","message":"Set up the Sparklist audio model to get suggestions."}))};
 let library=repo.snapshot(&LibraryQuery::default())?;let existing_hashes=library.tracks.iter().filter(|t|item.track_ids.contains(&t.id)).filter_map(|t|t.content_hash.clone()).collect::<std::collections::HashSet<_>>();
 let database=musicos_init::database::Db::open(&config.db_path.to_string_lossy())?;let applied=database.metadata_enrichment_statuses("applied",100000)?;let recordings=applied.iter().filter(|r|item.track_ids.contains(&r.track_id)).filter_map(|r|r.recording_mbid.as_ref()).collect::<std::collections::HashSet<_>>();let duplicate_ids=applied.iter().filter(|r|r.recording_mbid.as_ref().is_some_and(|id|recordings.contains(id))).map(|r|r.track_id).collect::<std::collections::HashSet<_>>();
 let tracks=library.tracks.iter().filter(|t|item.track_ids.contains(&t.id)||(!duplicate_ids.contains(&t.id)&&t.content_hash.as_ref().is_none_or(|hash|!existing_hashes.contains(hash)))).cloned().collect::<Vec<_>>();
 let candidates=crate::embeddings::candidates(&config.db_path,&tracks,&format!("{}@{}",manifest.id,manifest.revision));
 let ids=crate::spark_engine::suggest(&candidates,&item.track_ids);Ok(json!({"ids":ids,"state":if item.track_ids.is_empty(){"empty"}else if ids.is_empty(){"analysis"}else{"ready"},"message":if ids.is_empty(){"Analyze songs in Audio settings to find similar vibes."}else{"Suggested from this playlist’s sound."}}))
}).await}
#[tauri::command]
async fn icloud_sync(app: tauri::AppHandle, request: crate::icloud::Request) -> ApiResult<crate::icloud::Status> {
    blocking(move || {
        let service = app.state::<AppState>().icloud.clone();
        if let Some(job) = service.handle(request)? {
            run_icloud(app.clone(), job);
        }
        Ok(service.status())
    })
    .await
}
fn start_icloud(app: tauri::AppHandle) {
    use tauri::Listener;
    let service = app.state::<AppState>().icloud.clone();
    let changed = service.clone();
    app.listen_any("library-changed", move |_| changed.mark_dirty());
    std::thread::spawn(move || {
        if let Err(error) = repair_track_numbers(&app) {
            eprintln!("Track numbers: {error:#}");
        }
        for tick in 1u64.. {
            // Changes from other devices are picked up within 15 seconds. This library's own are
            // gathered for a minute, because edits and background lookups arrive in bursts.
            std::thread::sleep(Duration::from_secs(15));
            let state = app.state::<AppState>();
            if state.stopped.load(Ordering::Relaxed) {
                break;
            }
            if state.task.lock().unwrap_or_else(|e| e.into_inner()).running {
                continue;
            }
            if tick % 4 == 1 {
                if let Err(error) = prepare_icloud_songs(&app) {
                    eprintln!("Sparklist preparation: {error:#}");
                }
            }
            if !(tick % 4 == 0 || service.remote_changed()) {
                continue;
            }
            if let Some(job) = service.automatic_job() {
                run_icloud(app.clone(), job);
            }
        }
    });
}
/// Songs from other devices skip the import that prepares them for Sparklist. Checking the library,
/// rather than each sync, also covers songs that arrived before the model was installed.
fn prepare_icloud_songs(app: &tauri::AppHandle) -> Result<()> {
    let state = app.state::<AppState>();
    if !state.analysis.auto_allowed() || state.analysis.progress().running {
        return Ok(());
    }
    let config = state.config();
    let downloads = config.media_dir.join("iCloud");
    let Ok(canonical) = downloads.canonicalize() else { return Ok(()) };
    let Some(model) = installed_spark_model(app, &config.db_path, &state) else { return Ok(()) };
    let manifest = crate::spark_engine::read_manifest(&model.0, model.2)?;
    let tracks = musicos_init::database::Db::open(&config.db_path.to_string_lossy())?
        .get_tracks()?
        .into_iter()
        .filter(|t| Path::new(&t.path).starts_with(&canonical) || Path::new(&t.path).starts_with(&downloads))
        .map(|t| (t.id, t.path, t.duration as i64))
        .collect();
    let missing = crate::embeddings::missing(&config.db_path, tracks, &format!("{}@{}", manifest.id, manifest.revision))?;
    state.analysis.catch_up(config.db_path.clone(), missing, model)?;
    Ok(())
}
/// Earlier versions could not read numbers written as "5/12", so albums played in title order.
fn repair_track_numbers(app: &tauri::AppHandle) -> Result<()> {
    let state = app.state::<AppState>();
    let config = state.config();
    let c = musicos_init::database::Connection::open(&config.db_path)?;
    c.busy_timeout(Duration::from_secs(5))?;
    let db = musicos_init::database::Db::open(&config.db_path.to_string_lossy())?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS desktop_repairs_v1(name TEXT PRIMARY KEY)")?;
    if c.query_row("SELECT EXISTS(SELECT 1 FROM desktop_repairs_v1 WHERE name='track-numbers')", [], |r| r.get(0))? {
        return Ok(());
    }
    let (changed, complete) = musicos_init::media::repair_track_numbers(&db, &state.stopped)?;
    if complete {
        c.execute("INSERT OR IGNORE INTO desktop_repairs_v1 VALUES('track-numbers')", [])?;
    }
    if changed > 0 {
        let _ = app.emit("library-changed", json!({"reason":"metadata"}));
    }
    Ok(())
}
fn run_icloud(app: tauri::AppHandle, job: crate::icloud::Job) {
    std::thread::spawn(move || {
        let service = app.state::<AppState>().icloud.clone();
        let result = icloud_job(&app, &service, job);
        service.finish(result);
        let _ = app.emit("icloud", service.status());
    });
}
fn icloud_device_name(display: &str) -> String {
    let kind = if cfg!(target_os = "macos") { "Mac" } else if cfg!(windows) { "PC" } else { "computer" };
    match display.trim() {
        "" => format!("musicOS {kind}"),
        name => format!("{name}’s {kind}"),
    }
}
fn plural(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}
fn icloud_job(app: &tauri::AppHandle, service: &crate::icloud::Service, job: crate::icloud::Job) -> Result<String> {
    use crate::{cloud_library, icloud::{HashCache, Job}};
    let Job::Sync = job;
    let folder = service.library_folder().context("Choose an iCloud Drive folder first.")?;
    let state = app.state::<AppState>();
    anyhow::ensure!(!state.task.lock().unwrap_or_else(|e| e.into_inner()).running, "Wait for the current library task to finish.");
    let config = state.config();
    let repo = LocalLibraryRepository::new(&config.db_path, &config.media_dir);
    repo.ensure_ready()?;
    let progress = |done, total| service.progress(done, total);
    let (copies, unreadable) = crate::icloud::index(&folder)?;
    let pending = service.found(&copies);
    let cache = service.hash_cache_path();
    let mut hashes = HashCache::load(&cache);
    let memory = service.state_path();
    let mut shared = cloud_library::State::load(&memory)?;
    let server = state.wifi.server_id();
    let downloads = config.media_dir.join("iCloud");
    let place = cloud_library::Shared {
        folder: &folder,
        downloads: &downloads,
        server: server.as_deref(),
        now_ms: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as i64,
    };
    let pulled = cloud_library::pull(&repo, &place, &pending, &mut shared, &mut hashes, &service.cancel, &progress);
    let _ = hashes.save(&cache);
    let (pulled, local) = pulled?;
    shared.save(&memory)?;
    for (device, updated) in &pulled.finished {
        service.applied(device, *updated);
    }
    if pulled.added > 0 || pulled.applied.changed() {
        let _ = app.emit("library-changed", json!({"reason":"icloud"}));
    }
    let library = load_library(app)?;
    let collections = crate::collections::list(&repo)?;
    let name = icloud_device_name(&state.preferences.lock().unwrap_or_else(|e| e.into_inner()).display_name);
    let device = service.device();
    let request = crate::icloud::Upload {
        library: &library, collections: &collections, device: &device, name: &name, server: server.as_deref(),
        ledger: &shared.ledger, uids: &local.uids, blobs: &local.blobs,
    };
    let result = crate::icloud::upload(&folder, request, &mut hashes, &service.cancel, &progress);
    let _ = hashes.save(&cache);
    let (manifest, unread) = result?;
    service.saved(&manifest);
    let waiting = pulled.waiting + unreadable + unread;
    service.waiting(waiting);
    let lossless = crate::icloud::lossless_songs(&library);
    let mut message = format!(
        "{} in sync in {} original quality{}.",
        plural(manifest.songs, "song"),
        if manifest.songs == 1 { "its" } else { "their" },
        if lossless > 0 { format!(", {lossless} lossless") } else { String::new() }
    );
    let changes: Vec<String> = [
        (pulled.added, "song"),
        (pulled.applied.favorites, "favorite change"),
        (pulled.applied.playlists, "playlist change"),
        (pulled.applied.edits, "song edit"),
        (pulled.applied.lyrics, "lyric change"),
        (pulled.applied.covers, "cover"),
        (pulled.applied.details, "song detail"),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, name)| plural(count, name))
    .collect();
    if !changes.is_empty() {
        message.push_str(&format!(" From your other devices: {}.", changes.join(", ")));
    }
    if waiting > 0 {
        message.push_str(&format!(" {} still on the way; musicOS keeps checking.", plural(waiting, "file")));
    }
    if pulled.skipped > 0 {
        message.push_str(&format!(" {} can’t be stored on this computer.", plural(pulled.skipped, "song")));
    }
    Ok(message)
}
#[tauri::command]
async fn toggle_favorite(app: tauri::AppHandle, track_id: i64) -> ApiResult<bool> {
    blocking(move || {
        let config = app.state::<AppState>().config();
        let db = musicos_init::database::Db::open(&config.db_path.to_string_lossy())?;
        let value = db.toggle_favorite(track_id)?;
        let _ = app.emit("library-changed",json!({"reason":"favorites","track_ids":[track_id],"favorite_updates":[{"track_id":track_id,"favorited":value}]}));
        Ok(value)
    })
    .await
}
#[tauri::command]
async fn album_info(app: tauri::AppHandle, album_id: String) -> ApiResult<providers::AlbumInfo> {
    blocking(move || {
        let state = app.state::<AppState>();
        let data = load_library(&app)?;
        let album = data
            .albums
            .iter()
            .find(|a| a.id == album_id || a.legacy_ids.contains(&album_id))
            .ok_or_else(|| anyhow::anyhow!("Album is no longer in the library"))?;
        let info=providers::album_info(&state.config().db_path, album, &state.stopped)?;
        if let Some(kind)=&info.release_type {
            let db=musicos_init::database::Connection::open(&state.config().db_path)?;db.execute_batch("CREATE TABLE IF NOT EXISTS desktop_album_type_v1(album_id TEXT PRIMARY KEY,kind TEXT NOT NULL)")?;
            let old=db.query_row("SELECT kind FROM desktop_album_type_v1 WHERE album_id=?",[&album.id],|r|r.get::<_,String>(0)).ok();
            if old.as_ref()!=Some(kind){db.execute("INSERT INTO desktop_album_type_v1 VALUES(?,?) ON CONFLICT(album_id) DO UPDATE SET kind=excluded.kind",rusqlite::params![album.id,kind])?;let _=app.emit("library-changed",json!({"reason":"metadata"}));}
        }
        Ok(info)
    })
    .await
}
#[tauri::command]
async fn artist_info(
    app: tauri::AppHandle,
    name: String,
    refresh: Option<bool>,
) -> ApiResult<providers::ArtistInfo> {
    blocking(move || {
        anyhow::ensure!(name.chars().count() <= 200, "Artist name is too long");
        let pending = providers::artist_due(&name)
            || app
                .state::<AppState>()
                .artist_jobs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(&name);
        if refresh.unwrap_or(false) || providers::cached_artist_info(&name).is_none() || providers::artist_due(&name) {
            queue_artist(&app, &name);
        }
        let info = providers::cached_artist_info(&name).unwrap_or_else(|| providers::ArtistInfo {
            lookup_status: if pending { "loading" } else { "unavailable" }.into(),
            ..Default::default()
        });
        if let Some(p) = &info.portrait {
            allow_art(&app, p)
        }
        Ok(info)
    })
    .await
}
#[derive(Serialize)]
struct MetadataStatus {
    cached: usize,
    checking: usize,
    unavailable: usize,
    retryable: usize,
}
#[tauri::command]
async fn metadata_status(app: tauri::AppHandle, retry: Option<bool>) -> ApiResult<MetadataStatus> {
    blocking(move || {
        let state = app.state::<AppState>();
        let config = state.config();
        let snapshot = LocalLibraryRepository::new(&config.db_path, &config.media_dir)
            .snapshot(&LibraryQuery::default())?;
        let library = library::group(snapshot);
        let mut result = MetadataStatus { cached:0, checking:0, unavailable:0, retryable:0 };
        for artist in &library.artists {
            let cached = providers::cached_artist_info(&artist.name)
                .is_some_and(|info| info.artist_mbid.is_some() || info.biography.is_some() || info.portrait.is_some());
            if retry.unwrap_or(false) && !cached { queue_artist(&app, &artist.name); }
            let checking = state.artist_jobs.lock().unwrap_or_else(|e|e.into_inner()).contains(&artist.name);
            if cached { result.cached += 1; }
            if checking { result.checking += 1; }
            else if !cached {
                result.unavailable += 1;
                if providers::artist_due(&artist.name) { result.retryable += 1; }
            }
        }
        Ok(result)
    }).await
}
#[tauri::command]
async fn library_source(app: tauri::AppHandle, id: i64, enabled: bool) -> ApiResult<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        anyhow::ensure!(
            !state.task.lock().unwrap_or_else(|e| e.into_inner()).running,
            "Wait for the current library task to finish"
        );
        let config = state.config();
        let db = musicos_init::database::Db::open(&config.db_path.to_string_lossy())?;
        let source = db
            .library_sources()?
            .into_iter()
            .find(|s| s.id == id)
            .context("Folder no longer exists")?;
        anyhow::ensure!(
            source.kind != "managed",
            "The managed musicOS library stays available"
        );
        LocalLibraryRepository::new(&config.db_path, &config.media_dir)
            .update_source(id, enabled)?;
        let _ = app.emit("library-changed",json!({"reason":"sources"}));
        Ok(())
    })
    .await
}
#[tauri::command]
async fn forget_source(app:tauri::AppHandle,id:i64,token:Option<String>)->ApiResult<Value>{blocking(move||{let state=app.state::<AppState>();anyhow::ensure!(!state.task.lock().unwrap_or_else(|e|e.into_inner()).running,"Wait for the current library task");let config=state.config();if let Some(token)=token{let service=state.playback.lock().unwrap_or_else(|e|e.into_inner());let queued=service.snapshot().queue.iter().map(|t|t.id).collect::<Vec<_>>();let count=crate::source_forget::apply(&config.db_path,id,&config.media_dir,&token,&queued)?;let _=app.emit("library-changed",json!({"reason":"sources"}));Ok(json!({"count":count}))}else{Ok(serde_json::to_value(crate::source_forget::preview(&config.db_path,id,&config.media_dir)?)?)}}).await}
#[tauri::command]
async fn relocate_source(app:tauri::AppHandle,id:i64,directory:String)->ApiResult<Value>{
    blocking(move||{let state=app.state::<AppState>();anyhow::ensure!(!state.task.lock().unwrap_or_else(|e|e.into_inner()).running,"Wait for the current library task to finish");let db=musicos_init::database::Db::open(&state.config().db_path.to_string_lossy())?;let (matched,unmatched)=db.relocate_library_source(id,std::path::Path::new(&directory))?;let _=app.emit("library-changed",json!({"reason":"sources"}));Ok(json!({"matched":matched,"unmatched":unmatched}))}).await
}
#[tauri::command]
async fn organize_files(app:tauri::AppHandle,action:String,token:Option<String>)->ApiResult<Value>{
 blocking(move||{let state=app.state::<AppState>();let queue=state.library_task_queue.lock().unwrap_or_else(|e| e.into_inner());let mut task=state.task.lock().unwrap_or_else(|e|e.into_inner());anyhow::ensure!(!task.running,"Wait for the current library task to finish");state.cancel.store(false,Ordering::Relaxed);*task=Task{running:true,kind:"organize".into(),message:"Preparing file organization".into(),..Default::default()};drop(task);drop(queue);
 let result=(||->Result<Value>{let config=state.config();if action=="preview"{return Ok(serde_json::to_value(crate::file_organization::preview_with_progress(&config.db_path,load_library(&app)?.as_ref(),&state.cancel,|processed,total|{let task=Task{running:true,kind:"organize".into(),processed,total,message:format!("Checking {processed} of {total} files"),..Default::default()};*state.task.lock().unwrap_or_else(|e|e.into_inner())=task.clone();let _=app.emit("task",task);})?)?);}
 let service=state.playback.lock().unwrap_or_else(|e|e.into_inner());anyhow::ensure!(!service.snapshot().is_playing,"Pause playback before moving music files");
 let result=match action.as_str(){"apply"=>crate::file_organization::apply_with_progress(&config.db_path,token.as_deref().context("Preview first")?,&state.cancel,|completed,total|{let progress=Task{running:true,kind:"organize".into(),message:format!("Organized {completed} of {total} files"),processed:completed,total,..Default::default()};*state.task.lock().unwrap_or_else(|e|e.into_inner())=progress.clone();let _=app.emit("task",progress);}),"undo"=>crate::file_organization::undo(&config.db_path),"recover"=>crate::file_organization::recover(&config.db_path).map(|_|0),_=>anyhow::bail!("Unknown organization action")};
 // Even a partial move keeps its durable path and must refresh queued paths.
 service.send(LocalPlaybackCommand::RefreshPaths)?;let _=app.emit("library-changed",json!({"reason":"sources"}));Ok(json!({"count":result?}))})();let mut task=state.task.lock().unwrap_or_else(|e|e.into_inner());task.running=false;task.cancelled=state.cancel.load(Ordering::Relaxed);task.message=if task.cancelled{"Stopped between files. Completed moves can be undone.".into()}else{"File organization finished".into()};task.error=result.as_ref().err().map(ToString::to_string);let _=app.emit("task",task.clone());result
 }).await
}
#[tauri::command]
async fn audio_specs(app: tauri::AppHandle, track_id: i64) -> ApiResult<Value> {
    blocking(move || {
        let config = app.state::<AppState>().config();
        let db = musicos_init::database::Db::open(&config.db_path.to_string_lossy())?;
        let track = musicos_desktop::local::library::track_from_init(
            db.get_track_by_id(track_id)?
                .context("Song no longer exists")?,
        );
        Ok(serde_json::to_value(
            crate::desktop_metadata::ensure(&config.db_path, &track)?
                .quality
                .context("Audio specifications unavailable")?,
        )?)
    })
    .await
}
#[tauri::command]
async fn discover(
    app: tauri::AppHandle,
    term: String,
    kind: String,
    lookup: Option<String>,
) -> ApiResult<Vec<providers::CatalogItem>> {
    let token = app
        .state::<AppState>()
        .search_generation
        .fetch_add(1, Ordering::Relaxed)
        + 1;
    providers::discover(
        &term,
        &kind,
        lookup.as_deref(),
        &app.state::<AppState>().search_generation,
        token,
    )
    .await
    .map_err(Into::into)
}
#[tauri::command]
fn cancel_search(state: State<AppState>) {
    state.search_generation.fetch_add(1, Ordering::Relaxed);
}
#[tauri::command]
async fn library_artwork(app: tauri::AppHandle, track_id: i64, per_track: Option<bool>) -> ApiResult<Option<String>> {
    blocking(move || {
        let config = app.state::<AppState>().config();
        let db = musicos_init::database::Db::open(
            config.db_path.to_str().context("Invalid library path")?,
        )?;
        let Some(_track) = db.get_track_by_id(track_id)? else {
            return Ok(None);
        };
        let _=per_track;
        let grouped=load_library(&app)?;
        let Some(album)=grouped.albums.iter().find(|a|a.track_ids.contains(&track_id)) else{return Ok(None)};
        if let Some(path)=&album.cover {allow_art(&app,path);return Ok(Some(path.clone()));}
        if let Some(path)=crate::apple_enrichment::background::cached_cover(&config.db_path,track_id){allow_art(&app,&path);return Ok(Some(path));}
        if let Some(path)=library::recover_album_artwork(&config.db_path,album)? {
            allow_art(&app,&path);
            let _=app.emit("artwork-found",json!({"track_id":track_id,"path":path}));
            let _=app.emit("library-changed",json!({"reason":"metadata"}));return Ok(Some(path));
        }
        Ok(None)
    })
    .await
}
#[tauri::command]
async fn cache_artwork(app: tauri::AppHandle, url: String) -> ApiResult<String> {
    blocking(move || {
        let path = providers::cache_artwork(&url)?
            .to_string_lossy()
            .into_owned();
        allow_art(&app, &path);
        Ok(path)
    })
    .await
}
#[tauri::command]
async fn artwork_rendition(app:tauri::AppHandle,path:String,pixels:u32)->ApiResult<String>{blocking(move||{let source=Path::new(&path).canonicalize()?;anyhow::ensure!(app.state::<AppState>().artwork.lock().unwrap_or_else(|e|e.into_inner()).contains(&source),"Artwork is not registered");let original=crate::artwork_renditions::original(&app.state::<AppState>().config().db_path,&source)?;if original!=source{allow_art(&app,&original.to_string_lossy());let _=app.emit("library-changed",json!({"reason":"metadata"}));}let output=crate::artwork_renditions::rendition(&original,pixels)?.to_string_lossy().into_owned();allow_art(&app,&output);Ok(output)}).await}
#[tauri::command]
fn dj_diagnostics()->Vec<musicos_desktop::local::dj_diagnostics::Record>{musicos_desktop::local::dj_diagnostics::snapshot()}
#[tauri::command]
async fn artwork_performance(sample:crate::depth::FrameMetrics)->ApiResult<()>{blocking(move||crate::depth::record_metrics(sample)).await}
#[tauri::command]
async fn depth_setup(app:tauri::AppHandle,action:String,variant:Option<crate::depth::Variant>)->ApiResult<crate::depth::Status>{
 blocking(move||{let variant=variant.unwrap_or_else(||app.state::<AppState>().preferences.lock().unwrap_or_else(|e|e.into_inner()).artwork_depth_model);crate::depth::action(&action,variant)}).await
}
#[tauri::command]
async fn stem_setup(app: tauri::AppHandle, action: String, variant: musicos_desktop::local::ai_stems::Variant) -> ApiResult<crate::stem_models::Status> {
    blocking(move || {
        let runtime = app.path().resource_dir()?.join(crate::platform::onnx_resource());
        crate::stem_models::setup(&action, variant, &runtime)
    }).await
}
#[tauri::command]
async fn depth_artwork(app:tauri::AppHandle,path:String,variant:Option<crate::depth::Variant>)->ApiResult<Option<crate::depth::Artwork>>{
 blocking(move||{let state=app.state::<AppState>();let selected={let prefs=state.preferences.lock().unwrap_or_else(|e|e.into_inner());anyhow::ensure!(prefs.artwork_depth,"Enable Depth artwork in Appearance first");prefs.artwork_depth_model};
 anyhow::ensure!(variant.is_none_or(|variant|variant==selected),"The selected depth model changed");
 let source=Path::new(&path).canonicalize()?;anyhow::ensure!(state.artwork.lock().unwrap_or_else(|e|e.into_inner()).contains(&source),"Depth source is not registered artwork");
 let (map,fresh)=crate::depth::generate_report(&crate::depth::root(),&source,selected)?;map.map(|map|{let mut result=crate::depth::textures(&source,&map)?;result.fresh=fresh;Ok(result)}).transpose()}).await
}
#[tauri::command]
async fn portrait_artwork(app:tauri::AppHandle,path:String)->ApiResult<String>{
 blocking(move||{
  let source=Path::new(&path).canonicalize()?;
  anyhow::ensure!(app.state::<AppState>().artwork.lock().unwrap_or_else(|e|e.into_inner()).contains(&source),"Portrait is not registered artwork");
  let framed=crate::portrait::crop(&source)?.to_string_lossy().into_owned();allow_art(&app,&framed);Ok(framed)
 }).await
}
#[tauri::command]
async fn artwork_palette(app: tauri::AppHandle, path: String) -> ApiResult<providers::Palette> {
    blocking(move || {
        let canonical = Path::new(&path).canonicalize()?;
        anyhow::ensure!(
            app.state::<AppState>()
                .artwork
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(&canonical),
            "Artwork is not in the library cache."
        );
        providers::palette(&canonical)
    })
    .await
}
#[tauri::command]
async fn wifi_sync(app:tauri::AppHandle,action:String,track_ids:Option<Vec<i64>>,peer_id:Option<String>,copy_format:Option<crate::wifi::CopyFormat>)->ApiResult<Value>{
    if action=="status"{return Ok(app.state::<AppState>().wifi.status());}
    if action!="start"{return app.state::<AppState>().wifi.action(&action,peer_id.as_deref()).map_err(Into::into);}
    let ids=track_ids.context("Choose music to copy")?;if ids.is_empty()||ids.len()>50000{return Err(anyhow::anyhow!("Choose between 1 and 50,000 songs").into());}
    let remote_app=app.clone();
    let state=app.state::<AppState>();
    let client=state.playback.lock().unwrap_or_else(|e|e.into_inner()).client();
    state.wifi.enable_remote_host(client,std::sync::Arc::new(move||{
        let state=remote_app.state::<AppState>();
        let cached=state.library_snapshot.lock().unwrap_or_else(|e|e.into_inner()).clone();
        Ok(cached.map_or_else(||load_library(&remote_app),Ok)?.as_ref().clone())
    }));
    let notify=app.clone();let db=app.state::<AppState>().config().db_path;
    app.state::<AppState>().wifi.configure(db,std::sync::Arc::new(move|result|{let event=if let (Some(id),Some(favorited))=(result["track_id"].as_i64(),result["favorited"].as_bool()){json!({"reason":"favorites","favorite_updates":[{"track_id":id,"favorited":favorited}]})}else{json!({"reason":"collections"})};let _=notify.emit("library-changed",event);}));
    let format=copy_format.unwrap_or_default();let generation=app.state::<AppState>().wifi.begin_preparation(format,ids.len());
    let mut job=crate::activity::Job{id:crate::activity::id("wifi"),kind:"wifi".into(),title:"Prepare Wi-Fi sync".into(),state:"running".into(),
        completed:0,total:ids.len(),message:"Preparing your selection".into(),finished_at:None};
    let job_db=app.state::<AppState>().config().db_path;
    let _=crate::activity::update(&job_db,job.clone());
    // Open the opt-in listener before hashing/conversion; pairing is independent of preparation.
    let mut empty=crate::wifi::Share::default();empty.format=format;
    let status=match app.state::<AppState>().wifi.start(empty,"musicOS Mac".into(),generation).await {Ok(status)=>status,Err(error)=>{
        app.state::<AppState>().wifi.fail(generation,error.to_string());job.state="failed".into();job.message=error.to_string();
        let _=crate::activity::update(&job_db,job);return Err(error.into());}};
    tauri::async_runtime::spawn(async move {
        let prepare_app=app.clone();
        let progress=job.clone();
        let result=blocking(move||{let state=prepare_app.state::<AppState>();let _cache=state.wifi.prepare_guard();anyhow::ensure!(state.wifi.current(generation),"Sharing preparation was cancelled");let config=state.config();let library=load_library(&prepare_app)?;let collections=crate::collections::list(&LocalLibraryRepository::new(&config.db_path,&config.media_dir))?;let name=state.preferences.lock().unwrap_or_else(|e|e.into_inner()).display_name.clone();
            let last=std::cell::Cell::new(std::time::Instant::now());
            let mut share=crate::wifi::prepare_with(&library,collections,&ids,name,format,&state.wifi.cache_folder(),&||state.wifi.current(generation),&|done,total,title|{
                state.wifi.progress(generation,done,total,title);
                if last.get().elapsed()>=Duration::from_secs(1){
                    let _=crate::activity::update(&config.db_path,crate::activity::Job{completed:done,total,..progress.clone()});
                    last.set(std::time::Instant::now());
                }
            })?;
            crate::wifi::enrich_assets(&mut share,&config.db_path,&state.wifi.cache_folder())?;Ok(share)
        }).await.map_err(|e|anyhow::anyhow!(e.message));
        let wifi=&app.state::<AppState>().wifi;
        job.state=if !wifi.current(generation){"cancelled"}else if result.is_err(){"failed"}else{"complete"}.into();
        job.completed=wifi.status()["preparation"]["completed"].as_u64().unwrap_or(0) as usize;
        job.message=match job.state.as_str(){"complete"=>"Ready to copy to your iPhone","cancelled"=>"Preparation stopped",_=>"Could not prepare the selected songs"}.into();
        let _=wifi.finish(generation,result);
        let _=crate::activity::update(&job_db,job);
    });
    Ok(status)
}
#[tauri::command]
async fn device(
    app: tauri::AppHandle,
    action: String,
    target: Option<String>,
    root: Option<PathBuf>,
) -> ApiResult<Value> {
    blocking(move || {
        let state = app.state::<AppState>();
        if let Some(target) = target {
            let url = url::Url::parse(&target)?;
            anyhow::ensure!(["http", "https"].contains(&url.scheme()) && url.host_str().is_some(), "Enter an HTTP device address.");
            let mut config = state.config.lock().unwrap_or_else(|e| e.into_inner());
            config.device_target = target;
            storage::save_config(&config)?;
        }
        match action.as_str() {
            "status" => {
                let config = state.config();
                let response = ApiClient::with_timeout(&config.device_target, Duration::from_secs(5))?.status();
                let preview = state.runtime.lock().unwrap_or_else(|e| e.into_inner()).refresh();
                Ok(json!({"target": config.device_target, "connected": response.is_ok(), "status": response.as_ref().ok(), "error": response.err().map(|e| e.to_string()), "preview": preview}))
            }
            "preview_start" => Ok(serde_json::to_value(state.runtime.lock().unwrap_or_else(|e| e.into_inner()).start()?)?),
            "preview_stop" => Ok(serde_json::to_value(state.runtime.lock().unwrap_or_else(|e| e.into_inner()).stop()?)?),
            "plan" => {
                let config = state.config();
                let root = root.unwrap_or(config.media_dir);
                let files = musicos_desktop::sync::resolve_sync_files(&root, None)?;
                let bytes: u64 = files.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
                Ok(json!({"root": root, "files": files.len(), "bytes": bytes, "target": config.device_target, "profile": config.selected_sync_profile}))
            }
            _ => anyhow::bail!("Unknown device operation"),
        }
    }).await
}
// Keep the OS controls centered in the actual rendered header at every scale.
#[tauri::command]
fn sync_window_chrome(window: tauri::WebviewWindow, state: State<'_, AppState>, center_y: f64) -> ApiResult<()> {
    if state.mini_player.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return Ok(());
    }
    if !center_y.is_finite() || !(16.0..=150.0).contains(&center_y) {
        return Err(AppError {
            code: "invalid_chrome".into(),
            message: "Invalid titlebar geometry.".into(),
        });
    }
    #[cfg(target_os = "macos")]
    window
        .with_webview(move |webview| {
            use objc2_app_kit::{NSWindow, NSWindowButton};
            use objc2_foundation::NSPoint;
            // Tauri guarantees this callback runs on the UI thread, with a live NSWindow.
            let native: &NSWindow = unsafe { &*webview.ns_window().cast() };
            if native.styleMask().contains(objc2_app_kit::NSWindowStyleMask::FullScreen) {
                return;
            }
            let Some(close) = native.standardWindowButton(NSWindowButton::CloseButton) else { return; };
            let Some(mini) = native.standardWindowButton(NSWindowButton::MiniaturizeButton) else { return; };
            let Some(zoom) = native.standardWindowButton(NSWindowButton::ZoomButton) else { return; };
            let Some(group) = (unsafe { close.superview() }) else { return; };
            let Some(parent) = (unsafe { group.superview() }) else { return; };

            let rect = close.frame();
            let height = center_y + rect.origin.y + rect.size.height / 2.0;
            let mut container = parent.frame();
            let y = native.frame().size.height - height;
            let changed = |current: f64, target: f64| (current - target).abs() >= 0.25;
            // Width-only changes and unrelated webview resizes leave the native
            // views alone so AppKit keeps the existing hover and inactive paint.
            if changed(container.size.height, height) || changed(container.origin.y, y) {
                container.size.height = height;
                container.origin.y = y;
                parent.setFrame(container);
            }
            let gap = mini.frame().origin.x - rect.origin.x;
            for (index, button) in [close, mini, zoom].into_iter().enumerate() {
                let x = 18.0 + index as f64 * gap;
                if changed(button.frame().origin.x, x) {
                    button.setFrameOrigin(NSPoint::new(x, rect.origin.y));
                }
                if button.isHidden() { button.setHidden(false); }
            }
            // The hierarchy can be hidden when returning from Mini Player.
            if group.isHidden() { group.setHidden(false); }
            if parent.isHidden() { parent.setHidden(false); }
        })
        .map_err(|e| AppError::from(anyhow::Error::from(e)))?;
    #[cfg(not(target_os = "macos"))]
    let _ = window;
    Ok(())
}
#[tauri::command]
async fn integration_status(state: State<'_, AppState>) -> ApiResult<IntegrationStatus> {
    let service = state.integrations.clone();
    blocking(move || Ok(service.status())).await
}
#[tauri::command]
async fn integration_action(
    state: State<'_, AppState>,
    request: IntegrationRequest,
) -> ApiResult<IntegrationResponse> {
    let service = state.integrations.clone();
    blocking(move || service.action(request)).await
}
#[tauri::command]
fn open_provider(url: String) -> ApiResult<()> {
    let u = url::Url::parse(&url).map_err(|e| AppError::from(anyhow::Error::from(e)))?;
    let host = u.host_str().unwrap_or("");
    if u.scheme() != "https"
        || !(host == "music.apple.com"
            || host == "itunes.apple.com"
            || host.ends_with(".wikipedia.org")
            || host == "commons.wikimedia.org"
            || host == "musicbrainz.org"
            || (host == "lrclib.net" && u.path().starts_with("/api/get/"))
            || (host == "huggingface.co" && u.path().starts_with("/apple/coreml-depth-anything-v2-small"))
            || (host == "huggingface.co" && matches!(u.path(), "/timcsy/demucs-web-onnx" | "/Acapellas/htdemucs-6s-onnx" | "/phuongnse/mel-roformer-kim-onnx"))
            || host == "www.last.fm"
            || host == "last.fm"
            || (host == "github.com" && u.path().starts_with("/HenryTheAddict/MusicOS/releases/tag/v"))
            || (host == "github.com" && u.path() == "/HenryTheAddict/musicOS-Extentions")
            || (host == "discord.com" && u.path().starts_with("/developers/applications")))
    {
        return Err(AppError {
            code: "invalid_link".into(),
            message: "This provider link is not supported.".into(),
        });
    }
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").arg(&url).status();
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", &url])
        .status();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = std::process::Command::new("xdg-open").arg(&url).status();
    let status = status.map_err(|e| AppError::from(anyhow::Error::from(e)))?;
    if !status.success() {
        return Err(AppError {
            code: "open_failed".into(),
            message: "Could not open the provider link.".into(),
        });
    }
    Ok(())
}
#[cfg(any(target_os = "linux", test))]
fn is_gamescope_session(display: Option<&std::ffi::OsStr>, desktop: Option<&str>) -> bool {
    display.is_some_and(|display| !display.is_empty())
        || desktop.is_some_and(|desktop| {
            desktop.split(':').any(|name| name.eq_ignore_ascii_case("gamescope"))
        })
}

#[cfg(any(target_os = "linux", test))]
fn gamescope_uses_xwayland(
    gamescope_display: Option<&std::ffi::OsStr>,
    wayland_display: Option<&std::ffi::OsStr>,
) -> bool {
    match wayland_display.filter(|display| !display.is_empty()) {
        None => true,
        Some(wayland) => {
            gamescope_display.is_some_and(|display| !display.is_empty() && display != wayland)
        }
    }
}

pub fn run() {
    #[cfg(target_os = "linux")]
    let gamescope = {
        let display = std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY");
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
        let gamescope = is_gamescope_session(display.as_deref(), desktop.as_deref());
        if gamescope
            && std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty())
            && gamescope_uses_xwayland(
                display.as_deref(),
                std::env::var_os("WAYLAND_DISPLAY").as_deref(),
            )
        {
            // With WAYLAND_DISPLAY unset, GTK can still open the host's wayland-0.
            std::env::set_var("GDK_BACKEND", "x11");
        }
        gamescope
    };
    let context = tauri::generate_context!();
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    let builder = if context.config().plugins.0.contains_key("updater") {
        builder.plugin(tauri_plugin_updater::Builder::new().build())
    } else {
        builder
    };
    let app = builder
        .register_uri_scheme_protocol(crate::extensions::SCHEME, |_, request| crate::extensions::serve(request.uri().path()))
        .manage(crate::desktop_updates::PendingUpdate::default())
        .invoke_handler(tauri::generate_handler![audition,controller,lyric_edition,trackpad_feedback,
            crate::desktop_updates::desktop_update_status, crate::desktop_updates::desktop_update_check,
            crate::desktop_updates::desktop_update_download, crate::desktop_updates::desktop_update_restart,
            audio_analysis, audio_tempos, playlist_file, sparklist,
            present_shell, save_launch_palette, bootstrap, bootstrap_state, library_ready, refresh_library, remove_duplicate_tracks, save_preferences, playback, library_task, activity_jobs, track_waveform, song_mods, share_album, extension_file,
            cancel_task, inspect_import, metadata_review, metadata_workspace, metadata_edit, metadata_files, lyrics, lyric_translation, extensions, extension_artwork, apple_enrichment, album_metadata, collections, home_activity, spark_recommendations, playlist_suggestions, toggle_favorite, album_info, artist_info, metadata_status, library_source, relocate_source, forget_source, organize_files, audio_specs, discover, cancel_search,
            visualizer, artwork_palette, cache_artwork, artwork_rendition, portrait_artwork, depth_setup, depth_artwork, stem_setup, dj_diagnostics, artwork_performance, library_artwork, device, wifi_sync, icloud_sync, open_provider, integration_status, integration_action, sync_window_chrome, mini_player, mini_resize, window_pin, reveal_track
        ])
        .setup(move |app| {
            if let Err(error) = crate::desktop_updates::initialize(app.handle()) {
                eprintln!("Could not initialize desktop updates: {error:#}");
            }
            let state = AppState::new()?;
            let launch_appearance=state.preferences.lock().unwrap_or_else(|e|e.into_inner()).resolved_appearance();
            let client = state.playback.lock().unwrap_or_else(|e|e.into_inner()).client();
            client.send(LocalPlaybackCommand::SetListening(state.preferences.lock().unwrap_or_else(|e|e.into_inner()).listening.clone()))?;
            crate::activity::recover(&state.config().db_path);
            app.manage(state);
            start_icloud(app.handle().clone());
            crate::desktop_updates::apply_on_launch(app.handle());
            app.manage(crate::controller::Service::new(app.handle().clone()));
            crate::apple_enrichment::background::resume(app.handle().clone(),app.state::<AppState>().config().db_path.clone());
            #[cfg(target_os="macos")]crate::apple_enrichment::install_power_events(app.handle());
            let launch=crate::launch_palette::load().filter(|s|s.valid()&&s.appearance==launch_appearance);
            let init=format!("window.__MUSICOS_LAUNCH_APPEARANCE__={};window.__MUSICOS_LAUNCH_PALETTE__={};",serde_json::to_string(&launch_appearance)?,serde_json::to_string(&launch)?);
            let builder=tauri::WebviewWindowBuilder::from_config(app.handle(),&app.config().app.windows[0])?
                .initialization_script(init).visible(false);
            #[cfg(target_os = "linux")]
            let builder = if gamescope {
                builder.fullscreen(true)
            } else {
                builder
            };
            #[cfg(target_os="macos")]
            let builder=builder.transparent(true).background_color(tauri::window::Color(0,0,0,0));
            #[cfg(target_os="macos")]
            let builder={
                let (configuration,enabled)=musicos_desktop::local::decoded_audio::apple::native_refresh_configuration();
                eprintln!("artwork rendering: native refresh preference {}",if enabled{"applied"}else{"unavailable; platform pacing retained"});
                match unsafe{objc2::rc::Retained::from_raw(configuration.cast())}{Some(configuration)=>builder.with_webview_configuration(configuration),None=>builder}
            };
            let window=builder.build()?;
            crate::player_shortcuts::install(app.handle(),"main");
            #[cfg(not(target_os="macos"))]
            {
                let dark=launch_appearance.mode=="dark" || (launch_appearance.mode=="system"&&window.theme().ok()==Some(tauri::Theme::Dark));
                window.set_background_color(Some(launch.as_ref().filter(|s|s.matches(&launch_appearance,dark)).map(|s|s.native_color()).unwrap_or(if dark {tauri::window::Color(32,33,36,255)}else{tauri::window::Color(203,241,255,255)})))?;
            }
            #[cfg(target_os="macos")]
            if let Some(window)=app.get_webview_window("main") {
                let swipe_app=app.handle().clone();
                let _=window.with_webview(move |view| {
                    let native:&objc2_app_kit::NSWindow=unsafe{&*view.ns_window().cast()};
                    native.setOpaque(false);
                    native.setHasShadow(true);
                    native.invalidateShadow();
                    crate::trackpad_phase::install(&swipe_app,view.inner().cast());
                });
            }

            #[cfg(target_os="macos")]
            crate::system_media::register(client.clone(),app.handle().clone())?;
            // The renderer presents after applying its first palette. A failed
            // renderer still exposes its window for diagnosis after a bounded wait.
            let fallback=window.clone();std::thread::spawn(move||{std::thread::sleep(Duration::from_secs(2));if fallback.is_visible().ok()==Some(false){let _=fallback.show();}});
            let handle = app.handle().clone();
            let stem_runtime = app.path().resource_dir()?.join(crate::platform::onnx_resource());
            std::thread::spawn(move || {
                let mut stem_renderer = crate::stem_models::PlaybackRenderer::new(stem_runtime);
                let mut last_sent: Option<LocalPlaybackSnapshot> = None;
                let mut last_stem_status = crate::stem_models::RenderStatus::default();
                let mut planned=None;
                let mut dj_queue_stamp=None;
                let mut dj_queue=DjQueue::default();
                let mut prioritized_queue=None;
                let mut analysis_requested=std::collections::BTreeMap::<i64,String>::new();
                let mut analysis_check=std::time::Instant::now()-Duration::from_secs(1);
                let mut last_snapshot=None;
                let mut listening_track=None;
                let mut listening_sent=None;
                #[cfg(target_os="macos")]
                let mut media_update=crate::system_media::Publication::default();
                loop {
                    if handle.state::<AppState>().stopped.load(Ordering::Relaxed) { break; }
                    // Stems on screen keep separating while the song is paused.
                    let watching=handle.state::<AppState>().song_mods.watching();
                    let s=match client.wait_for_snapshot(last_snapshot,Duration::from_millis(if watching {250} else {1000})) {
                        Some(snapshot)=>snapshot,
                        None if watching=>client.snapshot(),
                        None=>continue,
                    };
                    last_snapshot=Some(s.revision);
                    let state=handle.state::<AppState>();
                    let track=s.track.as_ref().map(|t|t.id);
                    if track!=listening_track {listening_track=track;listening_sent=None;}
                    if listening_send_settled(&s,listening_sent.as_ref()) {listening_sent=None;}
                    let (wanted, stem_model) = {
                        let prefs = state.preferences.lock().unwrap_or_else(|e|e.into_inner());
                        (prefs.listening_for(track), prefs.stem_model)
                    };
                    let stem_status = {
                        let listening = |id| state.preferences.lock().unwrap_or_else(|e| e.into_inner()).listening_for(Some(id)).stems;
                        let wanted = |id| listening(id) != musicos_desktop::local::stems::Stems::Mix || state.song_mods.wants_stems(id);
                        stem_renderer.update(&s, wanted, stem_model, &client)
                    };
                    if stem_status != last_stem_status || track != last_sent.as_ref().and_then(|s| s.track.as_ref().map(|track| track.id)) {
                        *state.stem_render_status.lock().unwrap_or_else(|e| e.into_inner()) = (track, stem_status);
                    }
                    if let Some(listening)=listening_to_send(&s,wanted,listening_sent.as_ref()) {listening_sent=Some(listening.clone());let _=client.send(LocalPlaybackCommand::SetListening(listening));}
                    #[cfg(target_os="macos")]
                    {
                        let artwork=s.track.as_ref().and_then(|track|state.album_artwork.lock().unwrap_or_else(|e|e.into_inner()).get(&track.id).cloned());
                        if media_update.should_publish(&s,artwork.as_ref()) {
                            let mut snapshot=s.clone();
                            if let (Some(track),Some(artwork))=(snapshot.track.as_mut(),artwork){track.cover_art_path=artwork;}
                            let _=handle.run_on_main_thread(move||crate::system_media::publish(&snapshot));
                        }
                    }
                    let mut config=if s.dj_mode {
                        state.preferences.lock().unwrap_or_else(|e|e.into_inner()).dj_config.clone()
                    } else {
                        crate::dj_plan::Config::default()
                    };
                    config.enabled=s.dj_mode;
                    if s.dj_mode && s.is_playing && s.audition.is_none() {if let Some(current)=s.queue_index {
                     let priority=(s.queue_revision,current);
                     if prioritized_queue!=Some(priority) {
                        state.analysis.prioritize(s.queue.iter().skip(current).take(5).map(|track|track.id).collect());
                        prioritized_queue=Some(priority);
                     }
                     if analysis_check.elapsed()>=Duration::from_secs(1)&&state.analysis.auto_allowed()&&!state.analysis.progress().running {
                        analysis_check=std::time::Instant::now();
                        let db=state.config().db_path;
                        let candidates=s.queue.iter().skip(current).take(5).map(|t|{let metadata=std::fs::metadata(&t.path).ok();let key=format!("{}|{:?}|{:?}",t.path,metadata.as_ref().map(|m|m.len()),metadata.and_then(|m|m.modified().ok()));(t,key)}).collect::<Vec<_>>();
                        let missing=candidates.iter().filter(|(t,key)|analysis_requested.get(&t.id)!=Some(key)&&crate::analysis::cached_current(&db,t.id,&t.path).is_none()).map(|(t,_)|(t.id,t.path.clone(),t.duration as i64)).collect::<Vec<_>>();
                        if !missing.is_empty()&&state.analysis.start(db.clone(),missing.clone()).is_ok(){for(id,_,_)in missing{if let Some((_,key))=candidates.iter().find(|(t,_)|t.id==id){analysis_requested.insert(id,key.clone());}}}
                     }

                    }}
                    let current = s.queue_index.filter(|&index| index < s.queue.len() && s.queue.len() == s.queue_entry_ids.len());
                    if let Some(current) = current.filter(|_| s.dj_mode && s.repeat != "one" && s.audition.is_none()) {
                        let end = (current + 13).min(s.queue.len());
                        let window = &s.queue[current..end];
                        let ids = window.iter().map(|track| track.id).collect::<Vec<_>>();
                        let stamp = (s.queue_revision, s.plan_revision, current, config.clone(), state.analysis.pair_revision(&ids),
                            s.dj_transition.as_ref().map(|plan| plan.plan_id));
                        if dj_queue_stamp.as_ref() != Some(&stamp) {
                            dj_queue_stamp = Some(stamp);
                            let features = crate::analysis::cached_many(&state.config().db_path,
                                &window.iter().map(|track| (track.id, track.path.as_str())).collect::<Vec<_>>());
                            let forecast = project_dj_queue(&s, current, end, &features, &config);
                            if forecast.upcoming != s.queue_entry_ids[current + 1..end] && s.dj_transition.is_none() {
                                let mut order = forecast.upcoming;
                                order.extend_from_slice(&s.queue_entry_ids[end..]);
                                if client.send(LocalPlaybackCommand::ArrangeUpcoming { ids: order, revision: s.queue_revision }).is_ok() {
                                    continue;
                                }
                                dj_queue_stamp = None;
                                dj_queue = DjQueue::default();
                                publish_dj_queue(&handle, &state, &[]);
                            } else {
                                dj_queue = forecast;
                                publish_dj_queue(&handle, &state, &dj_queue.mixes);
                            }
                        }
                        if s.is_playing && s.dj_transition.is_none() {
                            if let Some((outgoing, incoming, plan)) = dj_queue.next.as_ref() {
                                let request = (s.plan_revision, *outgoing, *incoming);
                                if planned != Some(request) && plan.ready_to_schedule(config.mode, s.position, s.listening.speed) {
                                    let effect = serde_json::to_value(&plan.effect).ok()
                                        .and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default();
                                    let transition = musicos_desktop::local::deck_playback::Transition {
                                        request_id: musicos_desktop::local::deck_playback::next_request_id(),
                                        outgoing: *outgoing, incoming: *incoming, outgoing_cue: plan.outgoing_cue,
                                        incoming_cue: plan.incoming_cue, duration: plan.duration, tempo: plan.incoming_tempo, effect,
                                    };
                                    if client.send(LocalPlaybackCommand::PlanTransition(transition)).is_ok() {
                                        planned = Some(request);
                                    }
                                }
                            }
                        }
                    } else if dj_queue_stamp.take().is_some() {
                        planned = None;
                        prioritized_queue = None;
                        dj_queue = DjQueue::default();
                        publish_dj_queue(&handle, &state, &[]);
                    }

                    let queue_changed = last_sent.as_ref().is_none_or(|last| last.queue_revision != s.queue_revision);
                    if queue_changed || last_sent.as_ref().is_some_and(|last| {
                        PlaybackEvent::new(last, false, last_stem_status) != PlaybackEvent::new(&s, false, stem_status)
                    }) {
                        let _ = handle.emit("playback", PlaybackEvent::new(&s, queue_changed, stem_status));
                        last_sent = Some(s);
                        last_stem_status = stem_status;
                    }
                }
            });
            Ok(())
        })
        .build(context)
        .expect("Could not start musicOS");
    app.run(|handle, event| {
        #[cfg(target_os="macos")]
        if matches!(&event,tauri::RunEvent::WindowEvent{label,event:tauri::WindowEvent::Destroyed,..} if label=="main") {
            drop(handle.state::<AppState>().visualizer.lock().unwrap_or_else(|e|e.into_inner()).take());
            crate::player_shortcuts::shutdown();
        }
        if matches!(event, tauri::RunEvent::Exit) {
            handle.state::<crate::controller::Service>().shutdown();
            save_playback_session(handle);
            #[cfg(target_os="macos")]
            {let state=handle.state::<AppState>();drop(state.visualizer.lock().unwrap_or_else(|e|e.into_inner()).take());crate::system_media::shutdown();crate::trackpad_phase::shutdown();crate::apple_enrichment::shutdown_power_events();crate::player_shortcuts::shutdown();}
            crate::spark_install::cancel();
            handle.state::<AppState>().integrations.shutdown();
            let _ = handle.state::<AppState>().analysis.control("cancel");
            handle
                .state::<AppState>()
                .stopped
                .store(true, Ordering::Relaxed);
            handle
                .state::<AppState>()
                .cancel
                .store(true, Ordering::Relaxed);
            let _ = stop_preview_runtime(handle);
            crate::desktop_updates::release_instance(handle);
        }
    });
}
pub(crate) fn hold_audio_for_update(handle: &tauri::AppHandle, pause: bool) -> Result<Arc<()>> {
    let state = handle.state::<AppState>();
    let client = state.playback.lock().unwrap_or_else(|e| e.into_inner()).client();
    client.hold_audio_for_update(pause)
}
pub(crate) fn stop_preview_runtime(handle: &tauri::AppHandle) -> Result<()> {
    handle.state::<AppState>().runtime.lock().unwrap_or_else(|e| e.into_inner()).stop().map(|_| ())
}
pub(crate) fn save_playback_session(handle: &tauri::AppHandle) {
    let state = handle.state::<AppState>();
    let snapshot = state.playback.lock().unwrap_or_else(|e| e.into_inner()).snapshot();
    let mut config = state.config.lock().unwrap_or_else(|e| e.into_inner());
    config.playback = saved_playback(&snapshot);
    if let Err(error) = storage::save_config(&config) {
        eprintln!("Could not save playback session: {error:#}");
    }
}
fn listening_deferred(snapshot:&LocalPlaybackSnapshot)->bool {
    snapshot.audition.is_some()||snapshot.dj_transition.as_ref().is_some_and(|t|t.active)
}

/// Whether the last send is no longer in flight: playback applied it, or a preview or crossfade
/// took over the shared effects, so a later edit (even back to an earlier value) is sent again.
fn listening_send_settled(snapshot:&LocalPlaybackSnapshot,sent:Option<&musicos_desktop::local::listening::Listening>)->bool {
    sent.is_some_and(|sent|listening_deferred(snapshot)||snapshot.listening==*sent)
}

/// The playing song's settings when playback still lacks them. Waits out a DJ crossfade or a
/// preview (which carries its own song's settings), because `SetListening` would cut either
/// short, and never repeats the last send.
fn listening_to_send(snapshot:&LocalPlaybackSnapshot,wanted:musicos_desktop::local::listening::Listening,sent:Option<&musicos_desktop::local::listening::Listening>)->Option<musicos_desktop::local::listening::Listening> {
    (!listening_deferred(snapshot)&&snapshot.listening!=wanted&&sent!=Some(&wanted)).then_some(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn additional_drops_queue_while_indexing_and_keep_their_destinations() {
        let mut queue = LibraryTaskQueue::default();
        let drop_request = |path: &str, root: &str| TaskRequest {
            kind: "copy".into(),
            paths: vec![path.into()],
            root: Some(root.into()),
            album_id: None,
            dropped: true,
        };
        let first = queue.admit(&Task::default(), drop_request("first.mp3", "music")).unwrap();
        assert!(first.is_some());
        let active = Task { running: true, kind: "copy".into(), ..Default::default() };
        assert!(queue.admit(&active, drop_request("second.mp3", "music")).unwrap().is_none());
        assert!(queue.admit(&active, drop_request("folder", "other")).unwrap().is_none());
        let mut manual = drop_request("manual", "music");
        manual.dropped = false;
        assert!(queue.admit(&active, manual).is_err());
        assert_eq!(queue.pending.pop_front().unwrap().paths, [PathBuf::from("second.mp3")]);
        let third = queue.pending.pop_front().unwrap();
        assert_eq!(third.paths, [PathBuf::from("folder")]);
        assert_eq!(third.root, Some(PathBuf::from("other")));
        assert!(queue.pending.is_empty());
    }

    #[test]
    fn gamescope_startup_requires_a_compositor_signal() {
        use std::ffi::OsStr;

        assert!(is_gamescope_session(Some(OsStr::new("gamescope-0")), Some("KDE")));
        assert!(is_gamescope_session(None, Some("gamescope")));
        assert!(is_gamescope_session(None, Some("KDE:Gamescope")));
        assert!(!is_gamescope_session(None, Some("KDE")));
        assert!(!is_gamescope_session(Some(OsStr::new("")), Some("KDE")));
        assert!(!is_gamescope_session(None, Some("not-gamescope")));
        assert!(!is_gamescope_session(None, None));
    }

    #[test]
    fn gamescope_falls_back_to_its_x11_display_instead_of_host_wayland() {
        use std::ffi::OsStr;

        let gamescope = Some(OsStr::new("gamescope-0"));
        assert!(gamescope_uses_xwayland(gamescope, None));
        assert!(gamescope_uses_xwayland(gamescope, Some(OsStr::new(""))));
        assert!(gamescope_uses_xwayland(
            gamescope,
            Some(OsStr::new("wayland-0")),
        ));
        assert!(!gamescope_uses_xwayland(gamescope, gamescope));
        assert!(!gamescope_uses_xwayland(None, Some(OsStr::new("gamescope-0"))));
    }

    #[test]
    fn release_totals_preserve_disc_maxima_and_incomplete_album_inference() {
        use crate::desktop_metadata::Metadata;
        let track = |id, album: &str, disc_number| Track {
            id,
            artist: "Test Artist".into(),
            album: album.into(),
            disc_number,
            ..Default::default()
        };
        let mut library = library::group(musicos_desktop::models::LibrarySnapshot {
            tracks: vec![track(1, "Complete", 0), track(2, "Complete", 1),
                track(3, "Complete", 2), track(4, "Incomplete", 1), track(5, "Untagged", 1)],
            ..Default::default()
        });
        let tagged = |total| Metadata {
            release_track_total: Some(total),
            release_disc_total: Some(2),
            ..Default::default()
        };
        apply_release_totals(&mut library, &HashMap::from([
            (1, tagged(3)), (2, tagged(4)), (3, tagged(4)), (4, tagged(3)),
        ]));
        let album = |title| library.albums.iter().find(|a| a.title == title).unwrap();
        assert_eq!(album("Complete").release_track_total, Some(8));
        assert_eq!(album("Incomplete").release_track_total, Some(7));
        assert_eq!(album("Incomplete").release_type_source.as_deref(), Some("tagged_total_fallback"));
        assert_eq!(album("Untagged").release_track_total, None);
        assert_eq!(album("Untagged").release_type.as_deref(), Some("single"));
    }

    #[test]
    fn song_listening_waits_for_crossfades_and_previews_and_retries_after_restore() {
        use musicos_desktop::local::listening::Listening;
        let wanted=Listening{reverb:0.45,..Default::default()};
        let mut snapshot=LocalPlaybackSnapshot::default();
        assert_eq!(listening_to_send(&snapshot,wanted.clone(),None),Some(wanted.clone()));
        assert_eq!(listening_to_send(&snapshot,wanted.clone(),Some(&wanted)),None);
        snapshot.listening=Listening{reverb:0.2,..Default::default()};
        assert_eq!(listening_to_send(&snapshot,wanted.clone(),Some(&Listening::default())),Some(wanted.clone()));
        snapshot.dj_transition=Some(musicos_desktop::local::deck_playback::TransitionStatus{outgoing_entry:1,plan_id:1,incoming_entry:2,active:true,status:"active",outgoing_cue:0.,incoming_cue:0.,seconds:8.,source_seconds:8.,tempo:1.});
        assert_eq!(listening_to_send(&snapshot,wanted.clone(),None),None);
        snapshot.dj_transition=None;
        snapshot.audition=Some(musicos_desktop::local::deck_playback::AuditionStatus{track_id:9,position:0.,duration:30.,preparing:false});
        assert_eq!(listening_to_send(&snapshot,wanted.clone(),None),None);
        snapshot.audition=None;snapshot.listening=wanted.clone();
        assert_eq!(listening_to_send(&snapshot,wanted.clone(),None),None);
    }
    #[test]
    fn song_listening_resends_an_earlier_value_after_a_crossfade_into_the_same_song() {
        use musicos_desktop::local::listening::Listening;
        let a=Listening::default();let b=Listening{reverb:0.45,..Default::default()};
        let mut snapshot=LocalPlaybackSnapshot::default();
        // The watcher sent A and playback applied it: the send is retired.
        assert!(listening_send_settled(&snapshot,Some(&a)));
        // A save applied B; a crossfade into another entry of the same song starts and the panel goes back to A.
        snapshot.listening=b.clone();
        snapshot.dj_transition=Some(musicos_desktop::local::deck_playback::TransitionStatus{outgoing_entry:1,plan_id:1,incoming_entry:2,active:true,status:"active",outgoing_cue:0.,incoming_cue:0.,seconds:8.,source_seconds:8.,tempo:1.});
        assert!(listening_send_settled(&snapshot,Some(&a)));
        assert_eq!(listening_to_send(&snapshot,a.clone(),None),None);
        snapshot.dj_transition=None;
        assert_eq!(listening_to_send(&snapshot,a.clone(),None),Some(a.clone()));
        // An unacknowledged send stays in flight and is not repeated.
        assert!(!listening_send_settled(&snapshot,Some(&a)));
        assert_eq!(listening_to_send(&snapshot,a.clone(),Some(&a)),None);
    }
    #[test]
    fn playback_session_retains_source_position() {
        let mut snapshot=musicos_desktop::local::LocalPlaybackSnapshot::default();
        snapshot.queue_index=Some(2);snapshot.position=163.7;snapshot.volume=0.4;
        let saved=saved_playback(&snapshot);assert_eq!(saved.queue_index,2);assert_eq!(saved.position,163.7);assert_eq!(saved.volume,0.4);
    }
    #[test]
    fn dj_queue_previews_the_beats_in_the_order_it_selects() {
        let mut snapshot = LocalPlaybackSnapshot {
            queue: [1, 2, 3, 2, 4].map(|id| Track { id, duration: 180, available: true, ..Default::default() }).into(),
            queue_entry_ids: [11, 12, 13, 14, 15].into(),
            pinned_entries: vec![14],
            queue_index: Some(0),
            dj_mode: true,
            ..Default::default()
        };
        let feature = |id, period: f32| Some(crate::analysis::Features {
            track_id: id, bpm: Some(60. / period), bpm_confidence: 0.9, key: None, key_index: None,
            key_confidence: 0.,
            structure: Some(crate::structure::Structure {
                duration: 180.,
                beat_confidence: 0.9,
                beats: (0..400).map(|i| i as f32 * period).collect(),
                ..Default::default()
            }),
        });
        let features = [feature(1, 0.5), feature(2, 0.68), feature(3, 0.51), feature(2, 0.68), None];
        let config = crate::dj_plan::Config { enabled: true, ..Default::default() };
        let forecast = project_dj_queue(&snapshot, 0, 5, &features, &config);
        assert_eq!(forecast.upcoming[0], 13);
        assert_eq!(forecast.upcoming[2], 14);
        let (outgoing, incoming, mix) = forecast.next.unwrap();
        assert_eq!((outgoing, incoming, mix.kind), (11, 13, crate::dj_plan::Kind::BeatMatch));
        assert_eq!(forecast.mixes[0].seconds, mix.duration);
        let order = [11].into_iter().chain(forecast.upcoming.iter().copied()).collect::<Vec<_>>();
        assert_eq!(forecast.mixes.iter().map(|mix| (mix.outgoing_entry, mix.incoming_entry)).collect::<Vec<_>>(),
            order.windows(2).map(|pair| (pair[0], pair[1])).collect::<Vec<_>>());

        snapshot.dj_transition = Some(TransitionStatus {
            outgoing_entry: 11, incoming_entry: 12, plan_id: 20, active: false, status: "scheduled",
            outgoing_cue: 180., incoming_cue: 0., seconds: 0., source_seconds: 0., tempo: 1.,
        });
        let locked = project_dj_queue(&snapshot, 0, 5, &features, &config);
        assert_eq!(locked.upcoming, [12, 13, 14, 15]);
        assert_eq!(locked.mixes[0].kind, crate::dj_plan::Kind::Gapless);
    }

    #[test]
    fn dj_order_preserves_anchor_and_prefers_compatible_upcoming_tracks() {
        let feature = |id, bpm, key| {
            Some(crate::analysis::Features {
                track_id: id,
                bpm: Some(bpm),
                bpm_confidence: 1.,
                key: Some("known".into()),
                key_index: Some(key),
                key_confidence: 1.,
                structure: None,
            })
        };
        let features = vec![
            feature(1, 120., 0),
            feature(2, 90., 6),
            feature(3, 122., 0),
            feature(4, 124., 7),
        ];
        assert_eq!(
            dj_order(&features, &["a", "b", "c", "d"], 1, Some(0)),
            vec![2, 3, 1]
        );
        assert_eq!(
            dj_order(&features, &["a", "b", "c", "d"], 3, Some(2)),
            vec![3]
        );
        assert_eq!(
            dj_order(&[None, None, None], &["a", "b", "c"], 1, Some(0)),
            vec![1, 2]
        );
    }
    #[test]
    fn playback_selection_and_shuffle_preserve_members() {
        assert_eq!(
            sequence(vec![1, 2, 3], 1, false).unwrap(),
            (vec![1, 2, 3], 1)
        );
        let (mut shuffled, start) = sequence(vec![1, 2, 3], 0, true).unwrap();
        shuffled.sort();
        assert_eq!(shuffled, vec![1, 2, 3]);
        assert_eq!(start, 0);
        assert!(sequence(vec![], 0, false).is_err());
        assert!(sequence(vec![1], 2, false).is_err());
    }
    #[test]
    fn desktop_flac_decoder_supports_seek_and_rewind() {
        use rodio::Source;
        let bytes = include_bytes!("../tests/fixtures/seek.flac");
        let mut decoder = rodio::Decoder::new(std::io::Cursor::new(bytes.as_slice())).unwrap();
        assert!(decoder.next().is_some());
        decoder.try_seek(Duration::from_millis(800)).unwrap();
        assert!(decoder.next().is_some());
        decoder.try_seek(Duration::ZERO).unwrap();
        assert!(decoder.next().is_some());
    }
    #[test]
    fn reference_scan_and_lazy_cover_use_real_files() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        std::fs::create_dir(&source).unwrap();
        // A small PCM WAV fixture needs no external encoder.
        let samples = vec![0u8; 1600];
        let mut wav = b"RIFF".to_vec();
        wav.extend_from_slice(&(36u32 + samples.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&8000u32.to_le_bytes());
        wav.extend_from_slice(&16000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(samples.len() as u32).to_le_bytes());
        wav.extend_from_slice(&samples);
        let song = source.join("song.wav");
        std::fs::write(&song, &wav).unwrap();
        image::RgbImage::from_pixel(8, 8, image::Rgb([30, 90, 200]))
            .save(source.join("cover.png"))
            .unwrap();
        let db = temp.path().join("library.sqlite3");
        let repo = LocalLibraryRepository::new(&db, temp.path().join("managed"));
        repo.ensure_ready().unwrap();
        let reference = repo.add_reference_source(&source).unwrap();
        repo.scan(
            musicos_init::media::ScanMode::Changed,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let snapshot = repo.snapshot(&LibraryQuery::default()).unwrap();
        assert_eq!(snapshot.tracks.len(), 1);
        let source_id = reference.id;
        repo.update_source(source_id, false).unwrap();
        assert!(repo
            .snapshot(&LibraryQuery::default())
            .unwrap()
            .tracks
            .is_empty());
        repo.update_source(source_id, true).unwrap();
        assert_eq!(
            repo.snapshot(&LibraryQuery::default()).unwrap().tracks[0].id,
            snapshot.tracks[0].id
        );
        let cover = musicos_desktop::local::artwork::ensure_artwork(db, snapshot.tracks[0].id)
            .unwrap()
            .unwrap();
        assert!(cover.is_file());
        assert!(image::open(cover).is_ok());
        assert_eq!(std::fs::read(song).unwrap(), wav);
    }
    #[test]
    fn cancelled_import_does_not_copy_files() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        std::fs::create_dir(&source).unwrap();
        std::fs::write(source.join("song.mp3"), b"test fixture").unwrap();
        let target = temp.path().join("managed");
        let cancelled = AtomicBool::new(true);
        let result = musicos_desktop::library_import::import_managed_library(
            &[source],
            &target,
            &cancelled,
            |_| {},
        )
        .unwrap();
        assert_eq!(result.imported, 0);
        assert!(!target.join("song.mp3").exists());
    }
}

fn saved_playback(snapshot:&musicos_desktop::local::LocalPlaybackSnapshot)->musicos_desktop::models::PlaybackPreferences {
 musicos_desktop::models::PlaybackPreferences{queue_track_ids:snapshot.queue.iter().map(|t|t.id).collect(),queue_index:snapshot.queue_index.unwrap_or(0),position:snapshot.position.max(0.),volume:snapshot.volume,shuffle:snapshot.shuffle,repeat:snapshot.repeat.clone()}
}

#[cfg(test)]
mod mini_density_tests {
 #[test]fn action_space_stays_inside_the_work_area_without_shrinking_the_player(){assert_eq!(super::mini_menu_height(640,488,1000),1000);assert_eq!(super::mini_menu_height(1500,488,1500),1500);assert_eq!(super::mini_menu_height(1600,488,1500),1600);}
 #[test]fn native_minimums_match_the_density_contract(){assert_eq!(super::mini_minimum("wide"),(320.,120.));assert_eq!(super::mini_minimum("compact"),(220.,120.));assert_eq!(super::mini_minimum("standard"),(244.,320.));assert_eq!(super::mini_minimum("unknown"),(244.,320.));}
}

#[cfg(test)]
mod launch_window_tests {
    #[test]
    fn platform_window_overrides_keep_manual_creation_and_safe_background() {
        // Tauri replaces the windows array when merging a platform config.
        // Omitting create:false there causes a duplicate main-window launch.
        for raw in [include_str!("../tauri.conf.json"),include_str!("../tauri.macos.conf.json")] {
            let config:serde_json::Value=serde_json::from_str(raw).unwrap();
            let main=&config["app"]["windows"][0];
            assert_eq!(main["label"],"main");
            assert_eq!(main["create"],false);
            assert_eq!(main["backgroundColor"],"#282c3f");
        }
    }
}
