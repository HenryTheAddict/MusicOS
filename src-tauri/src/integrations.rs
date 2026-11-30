//! Opt-in desktop integrations. Credentials never cross back into the webview.
mod phone;
pub(crate) use phone::PhoneUpdate;
use phone::{ListenJournal, PhonePresence};
use anyhow::{bail, Context, Result};
use musicos_desktop::{
    local::{LocalPlaybackClient, LocalPlaybackSnapshot},
    storage,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub discord_enabled: bool,
    pub discord_client_id: String,
    pub lastfm_enabled: bool,
    pub lastfm_username: Option<String>,
}
#[derive(Clone, Serialize)]
pub struct Status {
    pub config: Config,
    pub discord: String,
    pub discord_artwork: String,
    pub discord_rpc: String,
    pub lastfm: String,
    pub lastfm_reconnect: bool,
    pub queued: usize,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Request {
    Configure {
        discord_enabled: bool,
        discord_client_id: String,
        lastfm_enabled: bool,
    },
    Authorize {
        api_key: String,
        shared_secret: String,
    },
    FinishAuthorization,
    DisconnectLastfm,
}
#[derive(Serialize)]
pub struct Response {
    pub status: Status,
    pub auth_url: Option<String>,
}
#[derive(Default, Serialize, Deserialize)]
struct Credentials {
    api_key: String,
    shared_secret: String,
    session_key: String,
    username: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Scrobble {
    artist: String,
    track: String,
    album: String,
    duration: i32,
    timestamp: u64,
    username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    album_artist: Option<String>,
}
impl Scrobble {
    fn new(track: &musicos_desktop::models::Track, timestamp: u64, username: &str) -> Self {
        Self {
            artist: track.artist.clone(),
            track: track.title.clone(),
            album: track.album.clone(),
            duration: track.duration,
            timestamp,
            username: username.into(),
            album_artist: lastfm_album_artist(track),
        }
    }
}
fn lastfm_album_artist(track: &musicos_desktop::models::Track) -> Option<String> {
    track
        .album_artist
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty() && *a != track.artist.trim())
        .map(str::to_owned)
}
const SCROBBLE_BATCH: usize = 50;
const RETRY_FLOOR: Duration = Duration::from_secs(30);
const RETRY_CEILING: Duration = Duration::from_secs(15 * 60);
/// Last.fm accepts up to 50 listens per `track.scrobble`; one request drains a backlog that used to take 25 minutes.
fn scrobble_batch(queue: &[Scrobble], limit: usize) -> (usize, BTreeMap<String, String>) {
    let Some(first) = queue.first() else {
        return (0, BTreeMap::new());
    };
    let mut params = BTreeMap::new();
    let items = queue
        .iter()
        .take(limit)
        .take_while(|item| item.username == first.username);
    let mut count = 0;
    for (i, item) in items.enumerate() {
        params.insert(format!("artist[{i}]"), item.artist.clone());
        params.insert(format!("track[{i}]"), item.track.clone());
        params.insert(format!("timestamp[{i}]"), item.timestamp.to_string());
        if !item.album.trim().is_empty() {
            params.insert(format!("album[{i}]"), item.album.clone());
        }
        if item.duration > 0 {
            params.insert(format!("duration[{i}]"), item.duration.to_string());
        }
        if let Some(artist) = &item.album_artist {
            params.insert(format!("albumArtist[{i}]"), artist.clone());
        }
        count = i + 1;
    }
    (count, params)
}
/// Last.fm's JSON reports counts as numbers, older responses as strings.
fn lastfm_count(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or(0)
}
#[derive(Debug)]
struct LastfmError {
    code: i64,
    message: &'static str,
}
impl std::fmt::Display for LastfmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message)
    }
}
impl std::error::Error for LastfmError {}
// Last.fm refused the listen itself; resending it can never succeed.
fn listen_rejected(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<LastfmError>()
        .is_some_and(|e| matches!(e.code, 6 | 7))
}
// Last.fm answered but would not take this batch; retrying it whole may never succeed.
fn batch_refused(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<LastfmError>()
        .is_some_and(|e| !matches!(e.code, 4 | 9 | 10 | 11 | 13 | 16 | 26 | 29))
}
// Last.fm reports API errors (including expired sessions) in the body, often with a 4xx status.
fn lastfm_body(status: u16, body: &str) -> Result<Value> {
    if status == 429 || status >= 500 {
        bail!("Last.fm is temporarily unavailable; queued listens are retained.");
    }
    let value = serde_json::from_str::<Value>(body).ok();
    if let Some(code) = value.as_ref().and_then(|v| v["error"].as_i64()) {
        let message = match code { 9=>"Last.fm session expired. Reconnect your account; queued listens are retained.", 4|10|13|26=>"Last.fm rejected the app credentials. Check your API key and shared secret.",6|7=>"Last.fm rejected a queued listen.",14=>"Authorize musicOS in your browser, then try again.",15=>"Authorization expired. Start connecting again.",11|16=>"Last.fm is temporarily unavailable; queued listens are retained.",29=>"Last.fm is rate limiting requests; queued listens will retry shortly.",_=>"Last.fm could not complete the request. Try again later." };
        return Err(LastfmError { code, message }.into());
    }
    if !(200..300).contains(&status) {
        return Err(LastfmError {
            code: 0,
            message: "Last.fm is temporarily unavailable.",
        }
        .into());
    }
    value.context("Last.fm returned an unreadable response.")
}
fn session_expired(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<LastfmError>()
        .is_some_and(|e| e.code == 9)
}
#[derive(Default)]
struct Listen {
    id: Option<i64>,
    entry: Option<u64>,
    repeat_iteration: u64,
    playing: bool,
    listened: f32,
    started: u64,
    sent: bool,
    now_sent: bool,
}
enum QueueListenError {
    Full,
    Write,
}
impl Listen {
    fn pending_repeat<'a>(&self, s: &'a LocalPlaybackSnapshot) -> Option<&'a musicos_desktop::local::deck_playback::CompletedRepeat> {
        s.completed_repeat.as_deref().filter(|completed| {
            !self.sent
                && self.id == Some(completed.track.id)
                && self.entry == Some(completed.entry)
                && self.repeat_iteration == completed.iteration
                && completed.track.duration > 30
                && completed.listened >= threshold(completed.track.duration)
        })
    }

    fn update(&mut self, s: &LocalPlaybackSnapshot, elapsed: f32, now: u64) -> bool {
        let id = s.track.as_ref().map(|t| t.id);
        let entry = s
            .queue_index
            .and_then(|i| s.queue_entry_ids.get(i))
            .copied();
        let repeated = s.repeat_iteration != self.repeat_iteration;
        if id != self.id || entry != self.entry || repeated {
            *self = Self {
                id,
                entry,
                repeat_iteration: s.repeat_iteration,
                started: now,
                ..Default::default()
            };
        } else if self.playing && s.is_playing {
            self.listened += elapsed.min(2.0);
        }
        if let Some(listened) = s.listened {
            self.listened = listened.max(0.);
        }
        self.playing = s.is_playing;
        s.track.as_ref().is_some_and(|t| {
            t.duration > 30 && self.listened >= threshold(t.duration) && !self.sent
        })
    }
}
fn threshold(duration: i32) -> f32 {
    (duration as f32 / 2.0).min(240.0)
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn persist<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    std::fs::create_dir_all(path.parent().context("Missing settings directory")?)?;
    let temporary = path.with_extension("pending");
    let mut file = std::fs::File::create(&temporary)?;
    use std::io::Write;
    file.write_all(&serde_json::to_vec(value)?)?;
    file.sync_all()?;
    std::fs::rename(temporary, path)?;
    Ok(())
}
fn signature(params: &BTreeMap<String, String>, secret: &str) -> String {
    let mut input = String::new();
    for (k, v) in params {
        if !matches!(k.as_str(), "format" | "api_sig" | "callback") {
            input.push_str(k);
            input.push_str(v);
        }
    }
    input.push_str(secret);
    format!("{:x}", md5::compute(input))
}
struct Worker {
    config: Config,
    directory: PathBuf,
    credentials: Option<Credentials>,
    token: Option<String>,
    http: reqwest::blocking::Client,
    discord: Discord,
    status: Status,
    journal: ListenJournal,
    phone_presence: Arc<Mutex<Option<PhonePresence>>>,
    listen: Listen,
    retry_repeat: Option<Scrobble>,
    last_tick: Instant,
    last_retry: Instant,
    retry_delay: Duration,
    // Listens of a refused batch still to be resent one at a time.
    isolating: usize,
    discord_key: String,
    discord_retry: Instant,
    covers: BTreeMap<String, CoverLookup>,
    cover_sender: std::sync::mpsc::Sender<(String, Instant, std::result::Result<Option<String>,String>)>,
    cover_receiver: std::sync::mpsc::Receiver<(String, Instant, std::result::Result<Option<String>,String>)>,
}
struct CoverLookup{url:Option<String>,attempts:u32,checked:Instant,pending:bool,error:Option<String>}
impl CoverLookup{fn due(&self)->bool{let delay=if self.pending{Duration::from_secs(45)}else if self.url.is_some(){Duration::from_secs(6*3600)}else{Duration::from_secs((30_u64*2_u64.pow(self.attempts.min(5))).min(15*60))};self.checked.elapsed()>=delay}}
fn accept_cover_result(lookup:&mut CoverLookup,started:Instant,result:std::result::Result<Option<String>,String>)->bool{
 if !lookup.pending||lookup.checked!=started{return false;}match result{Ok(url)=>{lookup.url=url;lookup.error=None;},Err(error)=>{lookup.error=Some(error);}}lookup.pending=false;lookup.checked=Instant::now();true
}
fn discord_artist(track:&musicos_desktop::models::Track)->String{let credits=track.album_artist.as_deref().filter(|s|!s.trim().is_empty()).unwrap_or(&track.artist);crate::library::split_artist_credits(credits).into_iter().next().unwrap_or_default().to_owned()}
impl Worker {
    fn entry(&self) -> Result<keyring::Entry> {
        let profile = format!(
            "{:x}",
            md5::compute(self.directory.to_string_lossy().as_bytes())
        );
        keyring::Entry::new("MusicOS Last.fm", &profile)
            .map_err(|_| anyhow::anyhow!("System credential storage is unavailable."))
    }
    fn load_credentials(&mut self) -> Result<()> {
        if self.credentials.is_none() {
            let raw = self
                .entry()?
                .get_password()
                .map_err(|_| anyhow::anyhow!("Reconnect Last.fm to restore its secure session."))?;
            self.credentials = Some(
                serde_json::from_str(&raw)
                    .context("Reconnect Last.fm: the saved session could not be read.")?,
            );
        }
        Ok(())
    }
    fn save_credentials(&self) -> Result<()> {
        let raw = serde_json::to_string(
            self.credentials
                .as_ref()
                .context("No Last.fm credentials")?,
        )?;
        self.entry()?.set_password(&raw).map_err(|_| {
            anyhow::anyhow!("Could not save Last.fm credentials in the system keychain.")
        })
    }
    fn lastfm(
        &self,
        method: &str,
        mut params: BTreeMap<String, String>,
        session: bool,
    ) -> Result<Value> {
        let c = self
            .credentials
            .as_ref()
            .context("Connect your Last.fm account first.")?;
        params.insert("method".into(), method.into());
        params.insert("api_key".into(), c.api_key.clone());
        if session {
            params.insert("sk".into(), c.session_key.clone());
        }
        params.insert("api_sig".into(), signature(&params, &c.shared_secret));
        params.insert("format".into(), "json".into());
        let response = self
            .http
            .post("https://ws.audioscrobbler.com/2.0/")
            .form(&params)
            .send()
            .map_err(|_| {
                anyhow::anyhow!(
                    "Last.fm is unreachable. Check your connection; queued listens are retained."
                )
            })?;
        let status = response.status().as_u16();
        let body = response
            .text()
            .context("Last.fm returned an unreadable response.")?;
        lastfm_body(status, &body)
    }
    fn response(&mut self, auth_url: Option<String>) -> Response {
        self.status.config = self.config.clone();
        self.status.queued = self.journal.queue.len();
        Response {
            status: self.status.clone(),
            auth_url,
        }
    }
    fn action(&mut self, request: Request) -> Result<Response> {
        match request {
            Request::Configure {
                discord_enabled,
                discord_client_id,
                lastfm_enabled,
            } => {
                let id = discord_client_id.trim().to_owned();
                if discord_enabled && !(17..=20).contains(&id.len())
                    || discord_enabled && !id.bytes().all(|c| c.is_ascii_digit())
                {
                    bail!("Enter the Application ID from your Discord developer application.");
                }
                // A pending reconnect keeps scrobbling on, so other settings can still be saved.
                let keeps_reconnect = self.status.lastfm_reconnect && self.config.lastfm_enabled;
                if lastfm_enabled && !keeps_reconnect {
                    self.load_credentials()?;
                    if self
                        .credentials
                        .as_ref()
                        .is_none_or(|c| c.session_key.is_empty())
                    {
                        bail!("Connect Last.fm before enabling scrobbling.");
                    }
                }
                let config = Config {
                    discord_enabled,
                    discord_client_id: id,
                    lastfm_enabled,
                    lastfm_username: self.config.lastfm_username.clone(),
                };
                persist(&self.directory.join("integrations-v1.json"), &config)
                    .context("Could not save musicOS Labs settings.")?;
                if !discord_enabled || config.discord_client_id != self.config.discord_client_id {
                    self.discord.clear();
                    self.discord = Discord::default();
                }
                let listening_changed = config.lastfm_enabled != self.config.lastfm_enabled;
                self.config = config;
                self.discord_key.clear();
                self.discord_retry = Instant::now() - Duration::from_secs(20);
                if listening_changed {
                    self.listen = Listen::default();
                }
                self.status.discord_artwork=if discord_enabled {"Waiting for playback"}else{"Off"}.into();
                self.status.discord_rpc="Not connected".into();
                self.status.discord = if discord_enabled {
                    "Waiting for Discord…"
                } else {
                    "Off"
                }
                .into();
                if !(lastfm_enabled && keeps_reconnect) {
                    self.status.lastfm = if lastfm_enabled {
                        "Ready to scrobble"
                    } else {
                        "Off"
                    }
                    .into();
                }
            }
            Request::Authorize {
                api_key,
                shared_secret,
            } => {
                if self.config.lastfm_username.is_some() && !self.status.lastfm_reconnect {
                    bail!("Disconnect the existing Last.fm account before connecting another.");
                }
                if api_key.trim().len() != 32 || shared_secret.trim().len() != 32 {
                    bail!("Enter the 32-character Last.fm API key and shared secret for your musicOS application.");
                }
                // While reconnecting, listens keep queuing under the account they belong to.
                let username = if self.status.lastfm_reconnect {
                    self.config.lastfm_username.clone().unwrap_or_default()
                } else {
                    String::new()
                };
                self.credentials = Some(Credentials {
                    api_key: api_key.trim().into(),
                    shared_secret: shared_secret.trim().into(),
                    username,
                    ..Default::default()
                });
                let value = self.lastfm("auth.getToken", BTreeMap::new(), false)?;
                let token = value["token"]
                    .as_str()
                    .context("Last.fm did not return an authorization token.")?
                    .to_owned();
                let mut url = url::Url::parse("https://www.last.fm/api/auth/")?;
                url.query_pairs_mut()
                    .append_pair("api_key", &self.credentials.as_ref().unwrap().api_key)
                    .append_pair("token", &token);
                self.token = Some(token);
                self.status.lastfm = "Waiting for browser authorization".into();
                return Ok(self.response(Some(url.to_string())));
            }
            Request::FinishAuthorization => {
                if self.token.is_none() && self.config.lastfm_username.is_some() && !self.status.lastfm_reconnect {
                    // A background check already finished this authorization.
                    return Ok(self.response(None));
                }
                let token = self
                    .token
                    .clone()
                    .context("Start connecting Last.fm again.")?;
                let value = self.lastfm(
                    "auth.getSession",
                    BTreeMap::from([("token".into(), token)]),
                    false,
                )?;
                let session = value["session"]["key"]
                    .as_str()
                    .context("Last.fm did not return a session.")?
                    .to_owned();
                let username = value["session"]["name"]
                    .as_str()
                    .context("Last.fm did not return an account name.")?
                    .to_owned();
                if self.status.lastfm_reconnect
                    && self.config.lastfm_username.as_deref() != Some(username.as_str())
                {
                    // Queued listens belong to the old account; switching needs an explicit disconnect.
                    self.token = None;
                    self.status.lastfm = format!(
                        "Approved as {username}. Reconnect as {}, or disconnect to switch accounts.",
                        self.config.lastfm_username.as_deref().unwrap_or_default()
                    );
                    return Ok(self.response(None));
                }
                let reconnected = self.status.lastfm_reconnect;
                let c = self
                    .credentials
                    .as_mut()
                    .context("Start connecting again.")?;
                c.session_key = session;
                c.username = username.clone();
                self.save_credentials()?;
                self.config.lastfm_username = Some(username);
                self.config.lastfm_enabled = reconnected && self.config.lastfm_enabled;
                persist(&self.directory.join("integrations-v1.json"), &self.config)?;
                self.token = None;
                self.status.lastfm_reconnect = false;
                self.retry_delay = Duration::ZERO;
                self.status.lastfm = if self.config.lastfm_enabled {
                    "Reconnected. Sending queued listens."
                } else {
                    "Connected. Enable scrobbling when you're ready."
                }
                .into();
            }
            Request::DisconnectLastfm => {
                match self.entry()?.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => {}
                    Err(_) => {
                        bail!("Could not remove the Last.fm session from the system keychain.")
                    }
                }
                self.config.lastfm_enabled = false;
                self.config.lastfm_username = None;
                persist(&self.directory.join("integrations-v1.json"), &self.config)?;
                self.credentials = None;
                self.token = None;
                self.retry_repeat = None;
                self.journal = ListenJournal::default();
                self.journal.save(&self.directory)?;
                self.status.lastfm_reconnect = false;
                self.status.lastfm = "Disconnected".into();
            }
        }
        Ok(self.response(None))
    }
    fn update_discord(&mut self, s: &LocalPlaybackSnapshot) {
        if self.config.discord_enabled {
            for (key, started, result) in self.cover_receiver.try_iter() {
                if let Some(lookup)=self.covers.get_mut(&key){accept_cover_result(lookup,started,result);}
            }
            let album_key = s
                .track
                .as_ref()
                .map(|t| format!("{}\0{}", discord_artist(t), t.album));
            if s.is_playing {
                if let (Some(track), Some(key)) = (s.track.as_ref(), album_key.as_ref()) {
                    if self.covers.get(key).is_none_or(CoverLookup::due) {
                        if self.covers.len()>=256&&!self.covers.contains_key(key){if let Some(oldest)=self.covers.iter().min_by_key(|(_,entry)|entry.checked).map(|(key,_)|key.clone()){self.covers.remove(&oldest);}}
                        let attempts=self.covers.get(key).map_or(1,|entry|entry.attempts+1);let url=self.covers.get(key).and_then(|entry|entry.url.clone());let started=Instant::now();self.covers.insert(key.clone(),CoverLookup{url,attempts,checked:started,pending:true,error:None});
                        let sender = self.cover_sender.clone();
                        let key = key.clone();
                        let artist = discord_artist(track);
                        let album = track.album.clone();
                        std::thread::spawn(move || {
                            let result = crate::providers::discord_album_cover(&artist, &album).map_err(|_|"Artwork provider unavailable".to_owned());
                            let _ = sender.send((key, started, result));
                        });
                    }
                }
            }
            self.status.discord_artwork=if !s.is_playing {"Waiting for playback"}else{match album_key.as_ref().and_then(|key|self.covers.get(key)){Some(lookup) if lookup.url.is_some()=>"Album artwork available",Some(lookup) if lookup.pending=>"Looking for album artwork · musicOS icon fallback",Some(lookup) if lookup.error.is_some()=>"Artwork lookup failed · musicOS icon fallback",_=>"No matching public cover · musicOS icon fallback"}}.into();
            let cover = album_key
                .as_ref()
                .and_then(|key| self.covers.get(key))
                .and_then(|lookup| lookup.url.as_deref());
            let key = format!(
                "{:?}:{}:{:?}:{}",
                s.track.as_ref().map(|t| t.id),
                s.is_playing,
                cover,
                if s.is_playing {
                    (now() as f64 - s.position as f64).round() as i64 / 3
                } else {
                    0
                }
            );
            if key != self.discord_key && self.discord_retry.elapsed() > Duration::from_secs(2) {
                self.discord_retry = Instant::now();
                match self
                    .discord
                    .update(&self.config.discord_client_id, s, cover)
                {
                    Ok(()) => {
                        self.status.discord_rpc="Acknowledged by Discord · image rendering not verified".into();
                        self.discord_key = key;
                        self.status.discord = if s.is_playing {
                            "Sharing your music"
                        } else {
                            "Connected · playback paused"
                        }
                        .into();
                    }
                    Err(_) => {
                        if cover.is_some()&&self.discord.update(&self.config.discord_client_id,s,None).is_ok(){
                            self.discord_key=key;self.status.discord="Sharing your music".into();self.status.discord_rpc="Fallback activity acknowledged · image rendering not verified".into();self.status.discord_artwork="Album image not accepted · musicOS icon fallback".into();
                            if let Some(lookup)=album_key.as_ref().and_then(|key|self.covers.get_mut(key)){lookup.url=None;lookup.pending=false;lookup.error=Some("Discord did not accept this image".into());lookup.checked=Instant::now();}
                        }else{
                            self.status.discord_rpc="Not acknowledged · check Discord and application assets".into();self.discord=Discord::default();self.status.discord=DISCORD_MISSING.into();self.discord_retry=Instant::now()+Duration::from_secs(13);
                        }
                    }
                }
            }
        }
    }

    fn flush_queue(&mut self) {
        self.last_retry = Instant::now();
        let username = &self.credentials.as_ref().unwrap().username;
        if self.journal.queue[0].username != *username {
            self.status.lastfm =
                "Queued listens belong to another account. Disconnect to clear them.".into();
            self.retry_delay = RETRY_CEILING;
            return;
        }
        let (count, params) = scrobble_batch(
            &self.journal.queue,
            if self.isolating > 0 { 1 } else { SCROBBLE_BATCH },
        );
        match self.lastfm("track.scrobble", params, true) {
            Ok(v) => {
                let accepted = lastfm_count(&v["scrobbles"]["@attr"]["accepted"]);
                let ignored = lastfm_count(&v["scrobbles"]["@attr"]["ignored"]);
                if accepted + ignored < count as u64 {
                    self.status.lastfm =
                        "Last.fm did not confirm the listens; retained for retry.".into();
                    self.retry_delay = (self.retry_delay * 2).clamp(RETRY_FLOOR, RETRY_CEILING);
                    return;
                }
                let mut journal = self.journal.clone();
                journal.queue.drain(..count);
                if journal.save(&self.directory).is_err() {
                    self.status.lastfm =
                        "Could not save listen history. Check available disk space.".into();
                    self.retry_delay = RETRY_FLOOR;
                    return;
                }
                self.journal = journal;
                self.isolating = self.isolating.saturating_sub(count);
                self.status.lastfm = match (accepted, ignored) {
                    (0, _) if count == 1 => "Last.fm declined this listen".into(),
                    (0, _) => format!("Last.fm declined {count} listens"),
                    (1, 0) => "Last listen scrobbled".into(),
                    (n, 0) => format!("{n} listens scrobbled"),
                    (n, skipped) => format!("{n} listens scrobbled · {skipped} declined"),
                };
                // Keep draining a backlog quickly; Last.fm allows several requests per second.
                self.retry_delay = if self.journal.queue.is_empty() {
                    RETRY_FLOOR
                } else {
                    Duration::from_secs(2)
                };
            }
            Err(e) if batch_refused(&e) && count > 1 => {
                // Find the listen Last.fm refuses by sending one at a time.
                self.isolating = count;
                self.retry_delay = Duration::from_secs(2);
            }
            Err(e) if listen_rejected(&e) => {
                let mut journal = self.journal.clone();
                journal.queue.remove(0);
                if journal.save(&self.directory).is_err() {
                    self.status.lastfm =
                        "Could not save listen history. Check available disk space.".into();
                    self.retry_delay = RETRY_FLOOR;
                    return;
                }
                self.journal = journal;
                self.isolating = 0;
                self.status.lastfm = "Last.fm declined this listen".into();
                self.retry_delay = Duration::from_secs(2);
            }
            Err(e) => {
                self.status.lastfm_reconnect = session_expired(&e);
                self.status.lastfm = e.to_string();
                self.retry_delay = (self.retry_delay * 2).clamp(RETRY_FLOOR, RETRY_CEILING);
            }
        }
    }
    fn tick(&mut self, s: LocalPlaybackSnapshot) {
        let elapsed = self.last_tick.elapsed().as_secs_f32();
        self.last_tick = Instant::now();
        let phone = if s.is_playing { None } else {
            self.phone_presence.lock().unwrap_or_else(|e| e.into_inner())
                .as_ref().and_then(PhonePresence::snapshot)
        };
        self.update_discord(phone.as_ref().unwrap_or(&s));
        if !self.config.lastfm_enabled {
            return;
        }
        if let Err(e) = self.load_credentials() {
            self.status.lastfm = e.to_string();
            return;
        }
        let reconnect = self.status.lastfm_reconnect;
        if let Some(repeat) = self.retry_repeat.take() {
            if self.queue_listen(&repeat).is_err() {
                self.retry_repeat = Some(repeat);
            }
        }
        let mut repeat_dropped = false;
        if let Some(completed) = self.listen.pending_repeat(&s) {
            let repeat = Scrobble::new(&completed.track, self.listen.started, &self.credentials.as_ref().unwrap().username);
            if self.queue_listen(&repeat).is_err() {
                repeat_dropped = self.retry_repeat.replace(repeat).is_some();
            }
            self.listen.sent = true;
        }
        let eligible = self.listen.update(&s, elapsed, now());
        if let Some(t) = s.track.as_ref() {
            if s.is_playing && !self.listen.now_sent && !reconnect {
                let mut p = BTreeMap::from([
                    ("artist".into(), t.artist.clone()),
                    ("track".into(), t.title.clone()),
                    ("duration".into(), t.duration.to_string()),
                ]);
                if !t.album.trim().is_empty() {
                    p.insert("album".into(), t.album.clone());
                }
                if let Some(artist) = lastfm_album_artist(t) {
                    p.insert("albumArtist".into(), artist);
                }
                // Now-playing failures are deliberately not queued or retried.
                self.listen.now_sent = true;
                if let Err(e) = self.lastfm("track.updateNowPlaying", p, true) {
                    self.status.lastfm_reconnect = session_expired(&e);
                    self.status.lastfm = e.to_string();
                }
            }
            if eligible {
                let scrobble = Scrobble::new(t, self.listen.started, &self.credentials.as_ref().unwrap().username);
                match self.queue_listen(&scrobble) {
                    Ok(()) => self.listen.sent = true,
                    Err(QueueListenError::Write) if self.retry_repeat.is_none() => return,
                    Err(_) => {}
                }
            }
        }
        self.service_listen_queue();
        if repeat_dropped {
            self.status.lastfm.push_str(" An earlier repeat could not be saved.");
        }
    }

    fn queue_listen(&mut self, scrobble: &Scrobble) -> Result<(), QueueListenError> {
        let mut journal = self.journal.clone();
        if journal.queue.len() >= 500 {
            self.status.lastfm = "Listening queue is full. Waiting to send saved listens.".into();
            return Err(QueueListenError::Full);
        }
        journal.queue.push(scrobble.clone());
        if journal.save(&self.directory).is_err() {
            self.status.lastfm = "Could not save listen history. Check available disk space.".into();
            return Err(QueueListenError::Write);
        }
        self.journal = journal;
        Ok(())
    }

    fn service_listen_queue(&mut self) {
        if !self.journal.queue.is_empty()
            && !self.status.lastfm_reconnect
            && self.last_retry.elapsed() >= self.retry_delay
        {
            self.flush_queue();
        }
        self.status.queued = self.journal.queue.len();
    }
}
#[derive(Clone)]
pub struct IntegrationService {
    active: Arc<AtomicBool>,
    worker: Arc<Mutex<Worker>>,
    phone_presence: Arc<Mutex<Option<PhonePresence>>>,
    stopped: Arc<AtomicBool>,
}
impl IntegrationService {
    pub(crate) fn open(directory: PathBuf) -> Result<Self> {
        let config: Config = std::fs::read(directory.join("integrations-v1.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let journal = ListenJournal::load(&directory);
        let phone_presence = Arc::new(Mutex::new(None));
        let status = Status {
            config: config.clone(),
            discord: if config.discord_enabled {
                "Waiting for Discord…"
            } else {
                "Off"
            }
            .into(),
            lastfm: if config.lastfm_enabled {
                "Ready to scrobble"
            } else {
                "Off"
            }
            .into(),
            discord_artwork: "Waiting for playback".into(),
            discord_rpc: "Not connected".into(),
            lastfm_reconnect: false,
            queued: journal.queue.len(),
        };
        let (cover_sender, cover_receiver) = std::sync::mpsc::channel();
        let worker = Arc::new(Mutex::new(Worker {
            config,
            directory,
            credentials: None,
            token: None,
            http: reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(8))
                .user_agent("MusicOS/0.1 (desktop beta)")
                .build()?,
            discord: Discord::default(),
            status,
            journal,
            phone_presence: phone_presence.clone(),
            listen: Listen::default(),
            retry_repeat: None,
            last_tick: Instant::now(),
            last_retry: Instant::now(),
            retry_delay: Duration::ZERO,
            isolating: 0,
            discord_key: String::new(),
            discord_retry: Instant::now() - Duration::from_secs(20),
            covers: BTreeMap::new(),
            cover_sender,
            cover_receiver,
        }));
        let stopped = Arc::new(AtomicBool::new(false));
        let active=Arc::new(AtomicBool::new(false));
        Ok(Self { worker, stopped, active, phone_presence })
    }

    pub fn start(client: LocalPlaybackClient) -> Result<Self> {
        let service = Self::open(storage::desktop_data_dir())?;
        let enabled = service.active.clone();
        let w = service.worker.clone();
        let stop = service.stopped.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                if !enabled.load(Ordering::Relaxed){std::thread::sleep(Duration::from_millis(100));continue;}
                w.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .tick(client.snapshot());
                std::thread::sleep(Duration::from_millis(500));
            }
            w.lock().unwrap_or_else(|e| e.into_inner()).discord.clear();
        });
        Ok(service)
    }
    pub fn activate(&self){self.active.store(true,Ordering::Relaxed);}
    pub fn status(&self) -> Status {
        let mut w = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        w.response(None).status
    }
    pub fn action(&self, r: Request) -> Result<Response> {
        self.worker
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .action(r)
    }
    pub fn shutdown(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}
#[cfg(unix)]
type IpcStream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type IpcStream = windows_ipc::Pipe;
const IPC_TIMEOUT: Duration = Duration::from_millis(750);
/// Socket folders for Discord, Vesktop/arRPC and their Flatpak or Snap sandboxes.
#[cfg(unix)]
fn ipc_paths() -> Vec<PathBuf> {
    let mut roots = vec![std::env::temp_dir(), PathBuf::from("/tmp")];
    for name in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Some(p) = std::env::var_os(name) {
            roots.push(p.into());
        }
    }
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
        for sandbox in [
            "app/com.discordapp.Discord",
            "app/com.discordapp.DiscordCanary",
            "app/dev.vencord.Vesktop",
            ".flatpak/dev.vencord.Vesktop/xdg-run",
            "snap.discord",
            "snap.discord-canary",
        ] {
            roots.push(runtime.join(sandbox));
        }
    }
    let mut paths = Vec::new();
    for root in roots {
        for i in 0..10 {
            let path = root.join(format!("discord-ipc-{i}"));
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}
#[cfg(unix)]
fn connect_ipc() -> Option<IpcStream> {
    ipc_paths().into_iter().find_map(|path| {
        let stream = std::os::unix::net::UnixStream::connect(path).ok()?;
        stream.set_read_timeout(Some(IPC_TIMEOUT)).ok()?;
        stream.set_write_timeout(Some(IPC_TIMEOUT)).ok()?;
        Some(stream)
    })
}
#[cfg(windows)]
fn connect_ipc() -> Option<IpcStream> {
    (0..10).find_map(|i| windows_ipc::Pipe::connect(i, IPC_TIMEOUT).ok())
}
#[cfg(windows)]
mod windows_ipc {
    use std::{
        fs::File,
        io::{self, Read, Write},
        os::windows::io::AsRawHandle,
        time::{Duration, Instant},
    };
    /// Discord's named pipe, with a read deadline so a stalled client cannot hold the worker.
    pub(super) struct Pipe {
        file: File,
        timeout: Duration,
    }
    impl Pipe {
        pub(super) fn connect(index: u8, timeout: Duration) -> io::Result<Self> {
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(format!(r"\\.\pipe\discord-ipc-{index}"))?;
            Ok(Self { file, timeout })
        }
        fn available(&self) -> io::Result<usize> {
            let mut available = 0u32;
            // SAFETY: the handle is owned by `self.file` and outlives the call; null buffers only query the size.
            let ok = unsafe {
                windows_sys::Win32::System::Pipes::PeekNamedPipe(
                    self.file.as_raw_handle() as _,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut available,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(available as usize)
        }
    }
    impl Read for Pipe {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let deadline = Instant::now() + self.timeout;
            loop {
                let available = self.available()?;
                if available > 0 {
                    let size = buf.len().min(available);
                    return self.file.read(&mut buf[..size]);
                }
                if Instant::now() >= deadline {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
    impl Write for Pipe {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.file.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }
}
#[derive(Default)]
struct Discord {
    #[cfg(any(unix, windows))]
    socket: Option<IpcStream>,
    nonce: u64,
}
impl Discord {
    #[cfg(any(unix, windows))]
    fn exchange(&mut self, opcode: u32, value: Value) -> Result<Value> {
        use std::io::{Read, Write};
        let stream = self.socket.as_mut().context("Discord is not connected")?;
        let bytes = serde_json::to_vec(&value)?;
        stream.write_all(&opcode.to_le_bytes())?;
        stream.write_all(&(bytes.len() as u32).to_le_bytes())?;
        stream.write_all(&bytes)?;
        for _ in 0..8 {
            let mut header = [0; 8];
            stream.read_exact(&mut header)?;
            let op = u32::from_le_bytes(header[..4].try_into()?);
            let length = u32::from_le_bytes(header[4..].try_into()?) as usize;
            if length > 65536 {
                bail!("Invalid Discord IPC frame");
            }
            let mut payload = vec![0; length];
            stream.read_exact(&mut payload)?;
            if op == 3 {
                stream.write_all(&4u32.to_le_bytes())?;
                stream.write_all(&(length as u32).to_le_bytes())?;
                stream.write_all(&payload)?;
                continue;
            }
            if op != 1 {
                bail!("Discord closed the connection");
            }
            let response: Value = serde_json::from_slice(&payload)?;
            if response["evt"] == "ERROR" {
                bail!("Discord rejected the activity");
            }
            if opcode == 0 && response["evt"] == "READY" || response["nonce"] == value["nonce"] {
                return Ok(response);
            }
        }
        bail!("Discord did not acknowledge the activity")
    }
    #[cfg(any(unix, windows))]
    fn update(&mut self, id: &str, s: &LocalPlaybackSnapshot, cover: Option<&str>) -> Result<()> {
        if self.socket.is_none() {
            self.socket = connect_ipc();
            if self.socket.is_none() {
                bail!("{DISCORD_MISSING}");
            }
            if let Err(error) = self.exchange(0, json!({"v":1,"client_id":id})) {
                self.socket = None;
                return Err(error);
            }
        }
        let activity = discord_activity(s, cover);
        self.nonce += 1;
        self.exchange(1,json!({"cmd":"SET_ACTIVITY","args":{"pid":std::process::id(),"activity":activity},"nonce":self.nonce.to_string()}))?;
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    fn update(
        &mut self,
        _id: &str,
        _s: &LocalPlaybackSnapshot,
        _cover: Option<&str>,
    ) -> Result<()> {
        bail!("Discord presence is available on macOS, Windows and Linux.")
    }
    fn clear(&mut self) {
        #[cfg(any(unix, windows))]
        if self.socket.is_some() {
            self.nonce += 1;
            let _=self.exchange(1,json!({"cmd":"SET_ACTIVITY","args":{"pid":std::process::id(),"activity":null},"nonce":self.nonce.to_string()}));
            self.socket = None;
        }
    }
}
const DISCORD_MISSING: &str =
    "Open Discord, or Vesktop with Rich Presence via arRPC enabled, and check your Application ID.";
/// Discord rejects activity text outside 2..=128 characters.
fn discord_text(value: &str) -> String {
    let mut text: String = value.trim().chars().take(128).collect();
    while text.chars().count() < 2 {
        text.push('\u{2800}');
    }
    text
}
fn discord_activity(s: &LocalPlaybackSnapshot, cover: Option<&str>) -> Value {
    if !s.is_playing {
        return Value::Null;
    }
    s.track.as_ref().map(|t|{
        let start=now().saturating_sub(s.position as u64);
        let artists=crate::library::split_artist_credits(&t.artist).join(", ");
        // status_display_type 1 shows "Listening to <artist>" in member lists instead of the app name.
        let mut activity=json!({"type":2,"status_display_type":1,"details":discord_text(&t.title),"timestamps":{"start":start,"end":start+t.duration.max(0) as u64}});
        if !artists.trim().is_empty(){activity["state"]=discord_text(&artists).into();}
        let cover=cover.filter(|url|url::Url::parse(url).is_ok_and(|u|u.scheme()=="https"&&u.username().is_empty()&&u.password().is_none()&&u.host_str().is_some_and(|host|host.ends_with(".mzstatic.com"))));
        let album=if t.album.trim().is_empty(){"musicOS".to_owned()}else{discord_text(&t.album)};
        activity["assets"]=if let Some(url)=cover{json!({"large_image":url,"large_text":album})}else{json!({"large_image":"musicos","large_text":album})};
        activity
    }).unwrap_or(Value::Null)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn covers_use_album_artist_and_failed_lookups_expire(){let track=musicos_desktop::models::Track{artist:"Main; Guest".into(),..Default::default()};assert_eq!(discord_artist(&track),"Main");assert_eq!(discord_artist(&musicos_desktop::models::Track{album_artist:Some("Album artist".into()),..track}),"Album artist");assert!(!CoverLookup{url:None,attempts:1,checked:Instant::now(),pending:false,error:None}.due());assert!(CoverLookup{url:None,attempts:1,checked:Instant::now()-Duration::from_secs(61),pending:false,error:None}.due());assert!(CoverLookup{url:None,attempts:1,checked:Instant::now()-Duration::from_secs(46),pending:true,error:None}.due());}
    #[test]
    fn discord_artwork_is_included_and_pause_clears_activity() {
        use musicos_desktop::models::Track;
        let mut snapshot = LocalPlaybackSnapshot {
            is_playing: true,
            track: Some(Track {
                title: "Song".into(),
                album: "Album".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let activity = discord_activity(&snapshot, Some("https://is1-ssl.mzstatic.com/cover.jpg"));
        assert_eq!(activity["assets"]["large_text"], "Album");
        assert!(activity["assets"]["large_image"]
            .as_str()
            .unwrap()
            .starts_with("https://"));
        assert_eq!(discord_activity(&snapshot, Some("file:///cover.png"))["assets"]["large_image"],"musicos");
        snapshot.is_playing = false;
        assert!(discord_activity(&snapshot, None).is_null());
    }
    #[test]
    fn defaults_are_private_and_disabled() {
        let c: Config = serde_json::from_str("{}").unwrap();
        assert!(!c.discord_enabled && !c.lastfm_enabled);
        assert!(c.lastfm_username.is_none());
    }
    #[test]
    fn signature_is_sorted_and_excludes_transport_fields() {
        let p = BTreeMap::from([
            ("method".into(), "auth.getToken".into()),
            ("api_key".into(), "key".into()),
            ("format".into(), "json".into()),
        ]);
        assert_eq!(
            signature(&p, "secret"),
            format!("{:x}", md5::compute("api_keykeymethodauth.getTokensecret"))
        );
    }
    #[test]
    fn scrobble_thresholds() {
        assert_eq!(threshold(60), 30.);
        assert_eq!(threshold(1000), 240.);
    }
    #[test]
    fn atomic_config_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        persist(&p, &Config::default()).unwrap();
        let c: Config = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
        assert!(!c.lastfm_enabled);
        assert!(!d.path().join("settings.pending").exists());
    }
    #[test]
    fn audible_overlap_is_carried_into_the_incoming_occurrence() {
        let mut listen = Listen::default();
        let mut snapshot = LocalPlaybackSnapshot {
            track: Some(musicos_desktop::models::Track {
                id: 1,
                duration: 120,
                ..Default::default()
            }),
            queue_index: Some(0),
            queue_entry_ids: [10, 11].into(),
            is_playing: true,
            listened: Some(25.),
            ..Default::default()
        };
        listen.update(&snapshot, 0.5, 100);
        assert_eq!(listen.listened, 25.);
        snapshot.queue_index = Some(1);
        snapshot.position = 8.;
        snapshot.listened = Some(8.);
        listen.update(&snapshot, 0.5, 101);
        assert_eq!(listen.entry, Some(11));
        assert_eq!(listen.listened, 8.);
        snapshot.is_playing = false;
        listen.update(&snapshot, 100., 201);
        assert_eq!(listen.listened, 8.);
    }
    #[test]
    fn repeat_scrobbles_start_a_new_listen_even_when_the_intro_was_skipped() {
        let mut s = LocalPlaybackSnapshot {
            track: Some(musicos_desktop::models::Track {
                id: 1,
                duration: 60,
                ..Default::default()
            }),
            position: 55.,
            is_playing: true,
            listened: Some(40.),
            ..Default::default()
        };
        let mut l = Listen::default();
        assert!(l.update(&s, 1., 100));
        l.sent = true;
        s.position = 8.;
        assert!(!l.update(&s, 1., 101), "a seek does not start a new listen");
        s.repeat_iteration += 1;
        s.listened = Some(1.);
        assert!(!l.update(&s, 1., 102));
        assert!(!l.sent);
        assert_eq!(l.started, 102);
        s.listened = Some(30.);
        assert!(l.update(&s, 1., 132));
    }
    #[test]
    fn scrobbles_a_repeat_that_qualified_after_the_last_poll_only_once() {
        use musicos_desktop::{local::deck_playback::CompletedRepeat, models::Track};
        let track = Track { id: 1, duration: 60, ..Default::default() };
        let mut s = LocalPlaybackSnapshot {
            track: Some(track.clone()),
            queue_index: Some(0),
            queue_entry_ids: Arc::from([7]),
            position: 59.7,
            is_playing: true,
            listened: Some(29.8),
            ..Default::default()
        };
        let mut l = Listen::default();
        assert!(!l.update(&s, 1., 100));
        s.repeat_iteration = 1;
        s.completed_repeat = Some(Arc::new(CompletedRepeat {
            iteration: 0,
            entry: 7,
            track,
            listened: 30.04,
        }));
        s.listened = Some(0.);
        s.position = 29.;
        assert!(l.pending_repeat(&s).is_some());
        l.sent = true;
        assert!(l.pending_repeat(&s).is_none(), "already queued");
        assert!(!l.update(&s, 1., 101));
        assert!(l.pending_repeat(&s).is_none(), "already processed");
    }
    #[test]
    fn a_journal_write_failure_does_not_flush_the_queue() {
        use musicos_desktop::models::Track;
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("lastfm-journal-v2.pending")).unwrap();
        let service = IntegrationService::open(root.path().to_path_buf()).unwrap();
        let mut worker = service.worker.lock().unwrap();
        worker.config.lastfm_enabled = true;
        worker.credentials = Some(Credentials {
            api_key: String::new(),
            shared_secret: String::new(),
            session_key: String::new(),
            username: "local-test".into(),
        });
        let track = Track { id: 1, duration: 60, ..Default::default() };
        worker.journal.queue.push(Scrobble::new(&track, 1, "different-account"));
        let last_retry = worker.last_retry;
        worker.tick(LocalPlaybackSnapshot {
            track: Some(track),
            listened: Some(30.),
            ..Default::default()
        });
        assert_eq!(worker.last_retry, last_retry);
        assert_eq!(worker.journal.queue.len(), 1);
        assert!(!worker.listen.sent);
        assert!(worker.status.lastfm.starts_with("Could not save listen history"));
    }
    #[test]
    fn a_completed_repeat_is_journaled_once_after_writes_recover() {
        use musicos_desktop::{local::deck_playback::CompletedRepeat, models::Track};
        let root = tempfile::tempdir().unwrap();
        let pending = root.path().join("lastfm-journal-v2.pending");
        std::fs::create_dir(&pending).unwrap();
        let service = IntegrationService::open(root.path().to_path_buf()).unwrap();
        let mut worker = service.worker.lock().unwrap();
        worker.config.lastfm_enabled = true;
        worker.credentials = Some(Credentials {
            username: "local-test".into(),
            ..Default::default()
        });
        worker.retry_delay = RETRY_CEILING;
        let track = Track { id: 1, duration: 60, ..Default::default() };
        let mut snapshot = LocalPlaybackSnapshot {
            track: Some(track.clone()),
            queue_index: Some(0),
            queue_entry_ids: Arc::from([7]),
            listened: Some(29.),
            ..Default::default()
        };
        let started = 100;
        assert!(!worker.listen.update(&snapshot, 1., started));
        snapshot.repeat_iteration = 1;
        snapshot.completed_repeat = Some(Arc::new(CompletedRepeat {
            iteration: 0,
            entry: 7,
            track,
            listened: 30.,
        }));
        snapshot.listened = Some(0.);

        worker.tick(snapshot.clone());
        assert!(worker.journal.queue.is_empty());
        assert_eq!(worker.retry_repeat.as_ref().unwrap().timestamp, started);
        assert_eq!(worker.listen.repeat_iteration, 1);

        std::fs::remove_dir(&pending).unwrap();
        worker.tick(snapshot.clone());
        worker.tick(snapshot);
        let journal = ListenJournal::load(root.path());
        assert_eq!(journal.queue.len(), 1);
        assert_eq!(journal.queue[0].timestamp, started);
    }
    #[test]
    fn failed_repeat_writes_still_service_the_queue_and_track_later_listens() {
        use musicos_desktop::{local::deck_playback::CompletedRepeat, models::Track};
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("lastfm-journal-v2.pending")).unwrap();
        let service = IntegrationService::open(root.path().to_path_buf()).unwrap();
        let mut worker = service.worker.lock().unwrap();
        worker.config.lastfm_enabled = true;
        worker.credentials = Some(Credentials {
            username: "local-test".into(),
            ..Default::default()
        });
        let first = Track { id: 1, duration: 60, ..Default::default() };
        worker.journal.queue.push(Scrobble::new(&first, 1, "different-account"));
        assert!(!worker.listen.update(&LocalPlaybackSnapshot {
            track: Some(first.clone()),
            queue_index: Some(0),
            queue_entry_ids: Arc::from([7]),
            listened: Some(29.),
            ..Default::default()
        }, 1., 100));

        worker.tick(LocalPlaybackSnapshot {
            track: Some(Track { id: 2, duration: 60, ..Default::default() }),
            queue_index: Some(0),
            queue_entry_ids: Arc::from([8]),
            repeat_iteration: 1,
            completed_repeat: Some(Arc::new(CompletedRepeat {
                iteration: 0,
                entry: 7,
                track: first,
                listened: 30.,
            })),
            listened: Some(30.),
            ..Default::default()
        });

        assert_eq!(worker.listen.entry, Some(8));
        assert_eq!(worker.listen.listened, 30.);
        assert!(!worker.listen.sent);
        assert_eq!(worker.retry_repeat.as_ref().unwrap().timestamp, 100);
        assert_eq!(worker.status.queued, 1);
        assert_eq!(worker.status.lastfm, "Queued listens belong to another account. Disconnect to clear them.");
    }
    #[test]
    fn paused_time_is_not_listening() {
        let mut l = Listen {
            playing: false,
            listened: 12.,
            ..Default::default()
        };
        let s = LocalPlaybackSnapshot::default();
        l.update(&s, 100., 0);
        assert_eq!(l.listened, 12.);
    }
    #[test]
    fn listening_excludes_pauses_and_seeks_and_scrobbles_once() {
        use musicos_desktop::models::Track;
        let mut s = LocalPlaybackSnapshot {
            track: Some(Track {
                id: 1,
                duration: 60,
                ..Default::default()
            }),
            is_playing: true,
            ..Default::default()
        };
        let mut l = Listen::default();
        assert!(!l.update(&s, 1., 100));
        for n in 1..16 {
            s.position = n as f32;
            assert!(!l.update(&s, 1., 100 + n));
        }
        s.is_playing = false;
        l.update(&s, 1., 116);
        l.update(&s, 100., 216);
        assert_eq!(l.listened, 15.);
        s.is_playing = true;
        s.position = 50.;
        assert!(!l.update(&s, 1., 217));
        assert_eq!(l.listened, 15.);
        for _ in 0..14 {
            assert!(!l.update(&s, 1., 218));
        }
        assert!(l.update(&s, 1., 219));
        l.sent = true;
        assert!(!l.update(&s, 1., 220));
        s.track.as_mut().unwrap().id = 2;
        s.position = 0.;
        assert!(!l.update(&s, 1., 221));
        assert_eq!(l.listened, 0.);
        assert!(!l.sent);
    }
    #[cfg(unix)]
    #[test]
    fn discord_ipc_handshake_ping_ack_and_frame_limits() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixStream;
        let (client, mut server) = UnixStream::pair().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let peer = std::thread::spawn(move || {
            fn read(s: &mut UnixStream) -> Value {
                let mut h = [0; 8];
                s.read_exact(&mut h).unwrap();
                let size = u32::from_le_bytes(h[4..].try_into().unwrap());
                let mut b = vec![0; size as usize];
                s.read_exact(&mut b).unwrap();
                serde_json::from_slice(&b).unwrap()
            }
            fn send(s: &mut UnixStream, op: u32, v: Value) {
                let b = serde_json::to_vec(&v).unwrap();
                s.write_all(&op.to_le_bytes()).unwrap();
                s.write_all(&(b.len() as u32).to_le_bytes()).unwrap();
                s.write_all(&b).unwrap();
            }
            assert_eq!(read(&mut server)["client_id"], "123456789012345678");
            send(&mut server, 3, json!({"ping":true}));
            assert_eq!(read(&mut server)["ping"], true);
            send(&mut server, 1, json!({"evt":"READY"}));
            let activity = read(&mut server);
            assert_eq!(activity["cmd"], "SET_ACTIVITY");
            send(&mut server, 1, json!({"nonce":activity["nonce"]}));
            read(&mut server);
            server.write_all(&1u32.to_le_bytes()).unwrap();
            server.write_all(&65537u32.to_le_bytes()).unwrap();
        });
        let mut discord = Discord {
            socket: Some(client),
            nonce: 0,
        };
        discord
            .exchange(0, json!({"v":1,"client_id":"123456789012345678"}))
            .unwrap();
        discord
            .exchange(1, json!({"cmd":"SET_ACTIVITY","nonce":"1"}))
            .unwrap();
        assert!(discord.exchange(1, json!({"nonce":"2"})).is_err());
        peer.join().unwrap();
    }
}

#[cfg(test)]
mod listening_delivery_tests {
    use super::*;
    use musicos_desktop::models::Track;
    fn listen(username: &str, album_artist: Option<&str>) -> Scrobble {
        Scrobble::new(
            &Track {
                artist: "Artist".into(),
                title: "Song".into(),
                duration: 200,
                album_artist: album_artist.map(Into::into),
                ..Default::default()
            },
            1_700_000_000,
            username,
        )
    }
    #[test]
    fn backlog_is_sent_in_batches_for_one_account() {
        let mut queue: Vec<_> = (0..60).map(|_| listen("me", None)).collect();
        let (count, params) = scrobble_batch(&queue, SCROBBLE_BATCH);
        assert_eq!(count, SCROBBLE_BATCH);
        assert!(params.contains_key("artist[49]") && !params.contains_key("artist[50]"));
        assert!(!params.contains_key("album[0]"));
        queue[2].username = "other".into();
        assert_eq!(scrobble_batch(&queue, SCROBBLE_BATCH).0, 2);
        assert_eq!(scrobble_batch(&[], SCROBBLE_BATCH).0, 0);
    }
    #[test]
    fn album_artist_is_sent_only_when_it_differs() {
        assert!(listen("me", Some(" Artist ")).album_artist.is_none());
        let compilation = listen("me", Some("Various Artists"));
        let (_, params) = scrobble_batch(&[compilation], SCROBBLE_BATCH);
        assert_eq!(params["albumArtist[0]"], "Various Artists");
        let old: Scrobble = serde_json::from_str(r#"{"artist":"A","track":"T","album":"","duration":1,"timestamp":1,"username":"me"}"#).unwrap();
        assert!(old.album_artist.is_none());
    }
    #[test]
    fn scrobble_counts_accept_numbers_and_strings() {
        assert_eq!(lastfm_count(&json!(3)), 3);
        assert_eq!(lastfm_count(&json!("1")), 1);
        assert_eq!(lastfm_count(&Value::Null), 0);
    }
    #[test]
    fn lastfm_errors_are_read_from_rejected_responses() {
        let expired =
            lastfm_body(403, r#"{"error":9,"message":"Invalid session key"}"#).unwrap_err();
        assert!(session_expired(&expired));
        let rejected =
            lastfm_body(400, r#"{"error":6,"message":"Invalid parameters"}"#).unwrap_err();
        assert!(listen_rejected(&rejected) && !session_expired(&rejected));
        assert!(batch_refused(&rejected) && !batch_refused(&expired));
        let refused = lastfm_body(400, "<html>bad request</html>").unwrap_err();
        assert!(batch_refused(&refused) && !listen_rejected(&refused));
        let limited = lastfm_body(429, r#"{"error":29,"message":"Rate limit"}"#).unwrap_err();
        assert!(!batch_refused(&limited));
        for status in [429, 503] {
            assert!(!batch_refused(&lastfm_body(status, "<html>busy</html>").unwrap_err()));
            let coded = lastfm_body(status, r#"{"error":8,"message":"Operation failed"}"#);
            assert!(!batch_refused(&coded.unwrap_err()));
        }
        assert!(lastfm_body(200, "not json").is_err());
        assert_eq!(lastfm_body(200, r#"{"ok":1}"#).unwrap()["ok"], 1);
    }
    #[test]
    fn single_listen_batches_isolate_a_rejected_listen() {
        let queue = vec![listen("a", None), listen("a", None)];
        assert_eq!(scrobble_batch(&queue, 1).0, 1);
    }
    #[test]
    fn expired_sessions_are_recognised() {
        assert!(session_expired(&LastfmError { code: 9, message: "" }.into()));
        assert!(!session_expired(&LastfmError { code: 29, message: "" }.into()));
        assert!(!session_expired(&anyhow::anyhow!("offline")));
    }
    #[test]
    fn presence_names_the_artist_and_keeps_discord_text_limits() {
        let snapshot = LocalPlaybackSnapshot {
            is_playing: true,
            track: Some(Track { title: "X".into(), artist: "Main; Guest".into(), album: "Album".into(), duration: 100, ..Default::default() }),
            ..Default::default()
        };
        let activity = discord_activity(&snapshot, None);
        assert_eq!(activity["status_display_type"], 1);
        assert_eq!(activity["state"], "Main, Guest");
        assert_eq!(activity["details"].as_str().unwrap().chars().count(), 2);
        assert_eq!(activity["assets"]["large_text"], "Album");
        assert_eq!(discord_text(&"a".repeat(300)).chars().count(), 128);
    }
    #[cfg(unix)]
    #[test]
    fn sandboxed_discord_sockets_are_searched() {
        let paths = ipc_paths();
        let unique: std::collections::BTreeSet<_> = paths.iter().collect();
        assert_eq!(unique.len(), paths.len());
        if std::env::var_os("XDG_RUNTIME_DIR").is_some() {
            assert!(paths.iter().any(|p| p.ends_with("app/com.discordapp.Discord/discord-ipc-0")));
            assert!(paths.iter().any(|p| p.ends_with("snap.discord/discord-ipc-9")));
        }
    }
}

#[cfg(test)]
mod artwork_delivery_tests {
 use super::*;
 #[test]fn stale_cover_results_cannot_replace_a_newer_lookup(){let started=Instant::now();let mut lookup=CoverLookup{url:None,attempts:2,checked:started,pending:true,error:None};assert!(!accept_cover_result(&mut lookup,started-Duration::from_secs(1),Ok(Some("old".into()))));assert!(lookup.url.is_none()&&lookup.pending);assert!(accept_cover_result(&mut lookup,started,Err("offline".into())));assert_eq!(lookup.error.as_deref(),Some("offline"));assert!(!accept_cover_result(&mut lookup,started,Ok(Some("late".into()))));}
 #[test]fn album_artist_credits_use_the_primary_identity_for_public_artwork(){let track=musicos_desktop::models::Track{artist:"Guest; Other".into(),album_artist:Some("Main; Featured".into()),..Default::default()};assert_eq!(discord_artist(&track),"Main");}
 #[test]fn unknown_or_local_images_use_the_music_os_asset(){let snapshot=LocalPlaybackSnapshot{track:Some(musicos_desktop::models::Track{title:"Local song".into(),..Default::default()}),is_playing:true,..Default::default()};for value in [None,Some("file:///private/cover.jpg"),Some("https://127.0.0.1/cover.jpg"),Some("https://example.org/cover.jpg")]{assert_eq!(discord_activity(&snapshot,value)["assets"]["large_image"],"musicos");}assert!(discord_activity(&LocalPlaybackSnapshot{is_playing:false,..snapshot},None).is_null());}
}
