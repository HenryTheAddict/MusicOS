use std::path::PathBuf;
use std::sync::{mpsc, Arc, Condvar, Mutex, RwLock, OnceLock, Weak};
use std::thread;
use std::time::Duration;

use super::deck_playback::{CompletedRepeat, DesktopPlayer as AudioPlayer, Transition};
use anyhow::{Context, Result};
use musicos_init::audio::LoopMode;
use musicos_init::database::Db;

use crate::models::{PlaybackPreferences, Track};

use super::library::track_from_init;

#[derive(Debug, Clone)]
pub enum LocalPlaybackCommand {
    PlayTrack(i64),
    PlayTracks { ids: Vec<i64>, start_index: usize },
    Audition(i64),
    /// A preview played with its own song's effects. The mixer's effects are shared by both decks,
    /// and a separate `SetListening` would end a running preview without resuming the main song.
    AuditionWith(i64, super::listening::Listening),
    EndAudition,
    PlayPause,
    Pause,
    Previous,
    Next,
    SeekAbsolute(f32),
    SeekRelative(f32),
    SetVolume(f32),
    SetListening(super::listening::Listening),
    SetStemCaches(Arc<[Arc<super::ai_stems::progressive::Cache>]>),
    SetSongMods(super::song_mods::Plans),
    SetSkipSilence(bool),
    SetDjMode(bool),
    PlanTransition(Transition),
    ArrangeUpcoming { ids: Vec<u64>, revision: u64 },
    ToggleShuffle,
    SetShuffle(bool),
    CycleRepeat,
    SelectQueueIndex(usize),
    RemoveQueueIndex(usize),
    MoveQueueItem { from: usize, to: usize },
    PlayNext(i64),
    AddToQueue(i64),
    InsertQueue {id:i64,index:usize},
    ClearUpcoming,
    ClearQueue,
    RefreshPaths,
    Remote { action: RemotePlayback, reply: mpsc::SyncSender<Result<()>> },
    HoldAudioForUpdate { pause: bool, hold: Weak<()>, reply: mpsc::SyncSender<Result<()>> },
    Shutdown,
}

#[derive(Debug,Clone,serde::Deserialize)]
#[serde(tag="kind",rename_all="snake_case",deny_unknown_fields)]
pub enum RemotePlayback {
    Play { ids:Vec<i64>, start:usize },
    Toggle,
    Previous,
    Next,
    Seek { position:f32, entry:u64 },
    Add { id:i64, next:bool, revision:u64 },
    Remove { entry:u64, revision:u64 },
    Move { entry:u64, target:u64, revision:u64 },
}

impl RemotePlayback {
    fn command(self,player:&AudioPlayer,revision:u64)->Result<LocalPlaybackCommand>{
        use LocalPlaybackCommand as Command;
        let entries=player.entry_ids();
        let current=player.get_status().queue_index;
        let upcoming=|entry:u64| entries.iter().position(|id|*id==entry)
            .filter(|index|current.is_none_or(|playing|*index>playing)).context("This queue entry is no longer upcoming");
        let check=|expected|->Result<()>{anyhow::ensure!(revision==expected,"The queue changed. Refresh and try again.");Ok(())};
        Ok(match self{
            Self::Play{ids,start}=>{
                anyhow::ensure!(!ids.is_empty()&&ids.len()<=1000&&start<ids.len(),"Invalid song selection");
                Command::PlayTracks{ids,start_index:start}
            }
            Self::Toggle=>Command::PlayPause,
            Self::Previous=>Command::Previous,
            Self::Next=>Command::Next,
            Self::Seek{position,entry}=>{
                anyhow::ensure!(position.is_finite()&&position>=0.,"Invalid playback position");
                anyhow::ensure!(current.and_then(|i|entries.get(i))==Some(&entry),"The playing song changed");
                Command::SeekAbsolute(position)
            }
            Self::Add{id,next,revision}=>{check(revision)?;if next{Command::PlayNext(id)}else{Command::AddToQueue(id)}}
            Self::Remove{entry,revision}=>{check(revision)?;Command::RemoveQueueIndex(upcoming(entry)?)}
            Self::Move{entry,target,revision}=>{check(revision)?;Command::MoveQueueItem{from:upcoming(entry)?,to:upcoming(target)?}}
        })
    }
}

impl LocalPlaybackCommand {
    fn mutates_queue(&self) -> bool {
        matches!(
            self,
            Self::PlayTrack(_)
                | Self::PlayTracks { .. }
                | Self::RemoveQueueIndex(_)
                | Self::MoveQueueItem { .. }
                | Self::PlayNext(_)
                | Self::AddToQueue(_)
                | Self::InsertQueue {..}
                | Self::ClearUpcoming
                | Self::ClearQueue
                | Self::RefreshPaths
        )
    }
}

#[derive(Debug, Clone)]
pub struct LocalPlaybackSnapshot {
    pub audition:Option<super::deck_playback::AuditionStatus>,
    pub revision: u64,
    pub track: Option<Track>,
    pub queue: Arc<[Track]>,
    pub queue_revision: u64,
    pub queue_entry_ids: Arc<[u64]>,
    pub pinned_entries: Vec<u64>,
    pub arranged_entries: Vec<u64>,
    pub plan_revision: u64,
    pub last_seek: (u64, f32),
    pub listened: Option<f32>,
    pub repeat_iteration: u64,
    pub completed_repeat: Option<Arc<CompletedRepeat>>,
    pub listening: super::listening::Listening,
    pub listening_applied: bool,
    pub ai_stems_active: bool,
    pub applied_listening_revision:u64,
    pub requested_listening_revision:u64,
    pub applied_reverb:f32,
    pub applied_reverb_depth:f32,
    pub reverb_processed_frames:u64,
    pub transition_outcome:Option<super::deck_playback::TransitionOutcome>,
    pub failed_entries:Vec<u64>,
    pub audio_levels: [f32; 3],
    pub dj_transition: Option<super::deck_playback::TransitionStatus>,
    pub queue_index: Option<usize>,
    pub is_playing: bool,
    pub position: f32,
    pub volume: f32,
    pub dj_mode: bool,
    pub shuffle: bool,
    pub repeat: String,
    pub backend: String,
    pub error: Option<String>,
}

impl Default for LocalPlaybackSnapshot {
    fn default() -> Self {
        Self {
            revision: 0,
            audition:None,
            track: None,
            queue: Arc::from([]),
            queue_revision: 0,
            queue_entry_ids: Arc::from([]),
            pinned_entries: vec![],
            arranged_entries: vec![],
            plan_revision: 0,
            last_seek: (0, 0.),
            listened: None,
            repeat_iteration: 0,
            completed_repeat: None,
            audio_levels: [0.; 3],
            listening:Default::default(),
            listening_applied:true,applied_listening_revision:0,requested_listening_revision:0,applied_reverb:0.,applied_reverb_depth:0.5,reverb_processed_frames:0,transition_outcome:None,failed_entries:vec![],
            ai_stems_active: false,
            dj_transition: None,
            queue_index: None,
            is_playing: false,
            position: 0.0,
            volume: 1.0,
            dj_mode: false,
            shuffle: false,
            repeat: "none".to_string(),
            backend: "starting".to_string(),
            error: None,
        }
    }
}

#[derive(Default)]
struct SnapshotUpdates {
    revision: Mutex<u64>,
    changed: Condvar,
}

impl SnapshotUpdates {
    fn publish(&self, revision: u64) {
        *self.revision.lock().unwrap_or_else(|error|error.into_inner()) = revision;
        self.changed.notify_all();
    }
    fn wait(&self, last: Option<u64>, timeout: Duration) -> bool {
        let revision=self.revision.lock().unwrap_or_else(|error|error.into_inner());
        let (revision, _)=self.changed.wait_timeout_while(revision, timeout, |revision|Some(*revision)==last)
            .unwrap_or_else(|error|error.into_inner());
        Some(*revision)!=last
    }
}

pub struct LocalPlaybackService {
    sender: mpsc::Sender<LocalPlaybackCommand>,
    snapshot: Arc<RwLock<LocalPlaybackSnapshot>>,
    updates: Arc<SnapshotUpdates>,
    worker: Option<thread::JoinHandle<()>>,
    visualizer: Arc<OnceLock<Arc<super::visualizer_audio::Tap>>>,
}

/// A lightweight handle for secondary windows and other UI entities.
///
/// The service itself remains owned by the main application entity, while this
/// handle lets independent GPUI windows issue commands and observe the same
/// authoritative playback snapshot without creating another audio backend.
#[derive(Clone)]
pub struct LocalPlaybackClient {
    sender: mpsc::Sender<LocalPlaybackCommand>,
    snapshot: Arc<RwLock<LocalPlaybackSnapshot>>,
    updates: Arc<SnapshotUpdates>,
    visualizer: Arc<OnceLock<Arc<super::visualizer_audio::Tap>>>,
}

#[derive(Clone,Copy,Default)]
pub struct VisualizerClock{pub revision:u64,pub track_id:Option<i64>,pub entry:Option<u64>,pub playing:bool,pub position:f64,pub speed:f64}
impl LocalPlaybackClient {
    pub fn visualizer_clock(&self)->VisualizerClock{
        let Ok(s)=self.snapshot.read()else{return VisualizerClock::default()};
        let entry=s.queue_index.and_then(|i|s.queue_entry_ids.get(i).copied());
        let tempo=s.dj_transition.as_ref().filter(|t|t.active&&entry==Some(t.incoming_entry)).map(|t|t.tempo as f64).unwrap_or(1.);
        VisualizerClock{revision:s.revision,track_id:s.track.as_ref().map(|t|t.id),entry,playing:s.is_playing,position:s.position as f64,speed:s.listening.speed as f64*tempo}
    }

    pub fn visualizer_audio(&self)->Option<Arc<super::visualizer_audio::Tap>>{self.visualizer.get().cloned()}
    pub fn send(&self, command: LocalPlaybackCommand) -> Result<()> {
        self.sender
            .send(command)
            .context("local playback worker stopped")
    }

    pub fn snapshot(&self) -> LocalPlaybackSnapshot {
        self.snapshot
            .read()
            .map(|snapshot| snapshot.clone())
            .unwrap_or_default()
    }

    pub fn wait_for_snapshot(&self, last: Option<u64>, timeout: Duration) -> Option<LocalPlaybackSnapshot> {
        self.updates.wait(last,timeout).then(||self.snapshot())
    }

    pub fn remote(&self,action:RemotePlayback)->Result<LocalPlaybackSnapshot>{
        let (send,receive)=mpsc::sync_channel(1);
        self.send(LocalPlaybackCommand::Remote{action,reply:send})?;
        receive.recv_timeout(Duration::from_secs(8)).context("Mac playback did not respond")??;
        Ok(self.snapshot())
    }

    pub fn hold_audio_for_update(&self, pause: bool) -> Result<Arc<()>> {
        let hold = Arc::new(());
        let (reply, receive) = mpsc::sync_channel(1);
        self.send(LocalPlaybackCommand::HoldAudioForUpdate { pause, hold: Arc::downgrade(&hold), reply })?;
        receive.recv_timeout(Duration::from_secs(8)).context("Playback did not respond. Try again.")??;
        Ok(hold)
    }
}

impl LocalPlaybackService {
    pub fn start(db_path: PathBuf) -> Result<Self> {
        Self::start_with_preferences(db_path, PlaybackPreferences::default())
    }

    pub fn start_with_preferences(
        db_path: PathBuf,
        preferences: PlaybackPreferences,
    ) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Validate the database before starting the long-lived audio worker.
        let _ = Db::open(
            db_path
                .to_str()
                .context("library database path is not valid UTF-8")?,
        )?;
        let (sender, receiver) = mpsc::channel();
        let snapshot = Arc::new(RwLock::new(LocalPlaybackSnapshot::default()));
        let worker_snapshot = snapshot.clone();
        let updates=Arc::new(SnapshotUpdates::default());
        let worker_updates=updates.clone();
        let visualizer=Arc::new(OnceLock::new());let worker_visualizer=visualizer.clone();
        let worker = thread::Builder::new()
            .name("musicos-local-playback".to_string())
            .spawn(move || playback_loop(db_path, preferences, receiver, worker_snapshot, worker_updates, worker_visualizer))
            .context("starting local playback worker")?;
        Ok(Self {
            sender,
            snapshot,
            updates,
            worker: Some(worker),
            visualizer,
        })
    }

    pub fn send(&self, command: LocalPlaybackCommand) -> Result<()> {
        self.sender
            .send(command)
            .context("local playback worker stopped")
    }

    pub fn snapshot(&self) -> LocalPlaybackSnapshot {
        self.snapshot
            .read()
            .map(|snapshot| snapshot.clone())
            .unwrap_or_default()
    }

    pub fn client(&self) -> LocalPlaybackClient {
        LocalPlaybackClient {
            sender: self.sender.clone(),
            snapshot: self.snapshot.clone(),
            updates:self.updates.clone(),
            visualizer: self.visualizer.clone(),
        }
    }
}

impl Drop for LocalPlaybackService {
    fn drop(&mut self) {
        let _ = self.sender.send(LocalPlaybackCommand::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn playback_loop(
    db_path: PathBuf,
    preferences: PlaybackPreferences,
    receiver: mpsc::Receiver<LocalPlaybackCommand>,
    snapshot: Arc<RwLock<LocalPlaybackSnapshot>>,
    updates: Arc<SnapshotUpdates>,
    visualizer: Arc<OnceLock<Arc<super::visualizer_audio::Tap>>>,
) {
    let db_path = match db_path.to_str() {
        Some(path) => path.to_string(),
        None => {
            set_error(&snapshot, "library database path is not valid UTF-8");
            updates.publish(1);
            return;
        }
    };
    let db = match Db::open(&db_path) {
        Ok(db) => db,
        Err(error) => {
            set_error(&snapshot, format!("opening playback library: {error:#}"));
            updates.publish(1);
            return;
        }
    };
    let mut player = AudioPlayer::new();
    let _=visualizer.set(player.visualizer_audio());
    player.set_volume(preferences.volume);
    player.set_shuffle(preferences.shuffle);
    player.set_loop_mode(match preferences.repeat.as_str() {
        "all" => LoopMode::All,
        "one" => LoopMode::One,
        _ => LoopMode::None,
    });
    if !preferences.queue_track_ids.is_empty() {
        let tracks = preferences
            .queue_track_ids
            .iter()
            .filter_map(|id| db.get_track_by_id(*id).ok().flatten())
            .filter(|track| std::path::Path::new(&track.path).is_file())
            .collect::<Vec<_>>();
        if !tracks.is_empty() {
            player.restore_queue_paused(
                tracks,
                preferences.queue_index,
                preferences.position.max(0.0),
            );
        }
    }
    let mut dj_mode = false;

    let mut revision = 0_u64;
    let mut queue_revision = 0_u64;
    let mut command_error = None;
    let mut queue = queue_snapshot(&player);
    publish(
        &snapshot,
        &player,
        dj_mode,
        queue.clone(),
        queue_revision,
        revision,
        None,
    );

    let mut audio_hold = Weak::new();
    loop {
        let mut remote_reply=None;
        let mut update_reply = None;
        let timeout = if player.is_playing() || player.audition_status().is_some() {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(1)
        };
        let received = receiver.recv_timeout(timeout);
        let received_command = received.is_ok();
        match received {
            Ok(LocalPlaybackCommand::Shutdown) => break,
            Ok(LocalPlaybackCommand::HoldAudioForUpdate { pause, hold, reply }) => {
                let result = (|| {
                    anyhow::ensure!(hold.strong_count() > 0, "The update request expired.");
                    anyhow::ensure!(audio_hold.strong_count() == 0, "musicOS is updating.");
                    if pause {
                        player.pause_for_update()?;
                    } else {
                        anyhow::ensure!(!player.is_playing() && player.audition_status().is_none()
                            && !player.transition_status().is_some_and(|transition| transition.active),
                            "Music is playing. Choose Pause and restart to update.");
                    }
                    Ok(())
                })();
                if result.is_ok() {
                    audio_hold = hold;
                }
                update_reply = Some((reply, result));
            }
            Ok(command) if audio_hold.strong_count() > 0 => {
                if let LocalPlaybackCommand::Remote { reply, .. } = command {
                    let _ = reply.send(Err(anyhow::anyhow!("musicOS is updating.")));
                }
                continue;
            }
            Ok(LocalPlaybackCommand::Remote{action,reply})=>{
                let result=action.command(&player,queue_revision).and_then(|command|{
                    let mutates_queue=command.mutates_queue();
                    apply_command(&db,&mut player,command)?;
                    if mutates_queue{
                        queue=queue_snapshot(&player);
                        queue_revision=queue_revision.wrapping_add(1);
                    }
                    Ok(())
                });
                if result.is_ok(){command_error=None;}
                remote_reply=Some((reply,result));
            }
            // The queue may have moved while the planner was thinking.
            // Only apply its order to the revision it actually saw.
            Ok(LocalPlaybackCommand::ArrangeUpcoming { revision, .. }) if revision != queue_revision || !dj_mode => {}
            Ok(LocalPlaybackCommand::PlanTransition(_)) if !dj_mode => {}
            Ok(command) => {
                if let LocalPlaybackCommand::SetDjMode(enabled) = &command {
                    dj_mode = *enabled;
                }
                let mutates_queue = command.mutates_queue();
                match apply_command(&db, &mut player, command) {
                    Ok(()) => {
                        command_error = None;
                        if mutates_queue {
                            queue = queue_snapshot(&player);
                            queue_revision = queue_revision.wrapping_add(1);
                        }
                    }
                    Err(error) => command_error = Some(format!("{error:#}")),
                }
                revision = revision.wrapping_add(1);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if update_reply.is_none() && audio_hold.strong_count() > 0 {
            continue;
        }
        if audio_hold.strong_count() == 0 {
            player.tick();
        }
        // Deck ticks may advance the current entry but do not reorder the queue.
        if received_command && !player.has_entry_order(
            &snapshot.read().unwrap_or_else(|e| e.into_inner()).queue_entry_ids,
        ) {
            queue = queue_snapshot(&player);
            queue_revision = queue_revision.wrapping_add(1);
        }

        revision = revision.wrapping_add(1);
        publish(
            &snapshot,
            &player,
            dj_mode,
            queue.clone(),
            queue_revision,
            revision,
            command_error.as_deref(),
        );
        updates.publish(revision);
        if let Some((reply,result))=remote_reply{let _=reply.send(result);}
        if let Some((reply, result)) = update_reply { let _ = reply.send(result); }
    }
}

fn apply_command(db: &Db, player: &mut AudioPlayer, command: LocalPlaybackCommand) -> Result<()> {
    if matches!(&command,LocalPlaybackCommand::Previous|LocalPlaybackCommand::Next|LocalPlaybackCommand::SeekAbsolute(_)|LocalPlaybackCommand::SeekRelative(_)|LocalPlaybackCommand::SetDjMode(false)|LocalPlaybackCommand::SelectQueueIndex(_)|LocalPlaybackCommand::RemoveQueueIndex(_)|LocalPlaybackCommand::MoveQueueItem{..}|LocalPlaybackCommand::PlayNext(_)|LocalPlaybackCommand::AddToQueue(_)|LocalPlaybackCommand::InsertQueue{..}|LocalPlaybackCommand::ClearUpcoming|LocalPlaybackCommand::ClearQueue)
        || matches!(&command,LocalPlaybackCommand::SetListening(v) if v.speed!=player.listening.speed||v.transpose()!=player.listening.transpose()) {player.settle_audible()?;}
    if matches!(&command,LocalPlaybackCommand::SetDjMode(_)|LocalPlaybackCommand::SetShuffle(_)|LocalPlaybackCommand::ToggleShuffle|LocalPlaybackCommand::CycleRepeat){player.end_audition(true);}
    if command.mutates_queue()&&!matches!(&command,LocalPlaybackCommand::PlayTrack(_)|LocalPlaybackCommand::PlayTracks{..}) {player.end_audition(true);}
    if matches!(&command,LocalPlaybackCommand::PlayTrack(_)|LocalPlaybackCommand::PlayTracks{..}|LocalPlaybackCommand::PlayPause|LocalPlaybackCommand::Pause|LocalPlaybackCommand::Previous|LocalPlaybackCommand::Next|LocalPlaybackCommand::SeekAbsolute(_)|LocalPlaybackCommand::SeekRelative(_)|LocalPlaybackCommand::SelectQueueIndex(_)|LocalPlaybackCommand::SetListening(_)|LocalPlaybackCommand::ClearQueue|LocalPlaybackCommand::RefreshPaths) {player.end_audition(false);}
    match command {
        LocalPlaybackCommand::Audition(id)=>{let track=db.get_track_by_id(id)?.context("Song not found")?;anyhow::ensure!(std::path::Path::new(&track.path).is_file(),"This song is unavailable");player.audition(track)?;}
        LocalPlaybackCommand::AuditionWith(id,listening)=>{let track=db.get_track_by_id(id)?.context("Song not found")?;anyhow::ensure!(std::path::Path::new(&track.path).is_file(),"This song is unavailable");player.end_audition(true);if listening.clone().normalize()!=player.listening{player.set_listening(listening)?;}player.audition(track)?;}
        LocalPlaybackCommand::EndAudition=>player.end_audition(true),
        LocalPlaybackCommand::PlayTrack(id) => {
            let track = db
                .get_track_by_id(id)?
                .with_context(|| format!("track {id} was not found"))?;
            anyhow::ensure!(
                std::path::Path::new(&track.path).is_file(),
                "track file is unavailable: {}",
                track.path
            );
            db.increment_play_count(id)?;
            player.set_queue(vec![track], 0);
        }
        LocalPlaybackCommand::PlayTracks { ids, start_index } => {
            let requested_start_id = ids.get(start_index).copied();
            let mut tracks = Vec::with_capacity(ids.len());
            for id in ids {
                if let Some(track) = db.get_track_by_id(id)? {
                    if std::path::Path::new(&track.path).is_file() {
                        tracks.push(track);
                    }
                }
            }
            anyhow::ensure!(!tracks.is_empty(), "no playable tracks were selected");
            let start_index = requested_start_id
                .and_then(|id| tracks.iter().position(|track| track.id == id))
                .unwrap_or_else(|| start_index.min(tracks.len().saturating_sub(1)));
            if let Some(track) = tracks.get(start_index) {
                db.increment_play_count(track.id)?;
            }
            player.set_queue(tracks, start_index);
        }
        LocalPlaybackCommand::PlayPause => player.play_pause(),
        LocalPlaybackCommand::Pause => player.pause(),
        LocalPlaybackCommand::Previous => player.prev(),
        LocalPlaybackCommand::Next => player.next(),
        LocalPlaybackCommand::SeekAbsolute(value) => player.seek(value),
        LocalPlaybackCommand::SeekRelative(delta) => {
            player.seek(player.get_position() + delta);
        }
        LocalPlaybackCommand::SetVolume(value) => player.set_volume(value),
        LocalPlaybackCommand::SetListening(value) => player.set_listening(value)?,
        LocalPlaybackCommand::SetStemCaches(caches) => player.set_stem_caches(caches),
        LocalPlaybackCommand::SetSongMods(mods) => player.set_song_mods(mods),
        LocalPlaybackCommand::SetSkipSilence(enabled) => player.set_skip_silence(enabled),
        LocalPlaybackCommand::SetDjMode(enabled) => {
            player.set_dj_mode(enabled);
            if enabled {
                player.set_shuffle(false);
            }
        }
        LocalPlaybackCommand::PlanTransition(plan) => {
            if player.audition_status().is_some(){return Ok(());}
            if let Err(error)=player.prepare(plan){player.plan_revision=player.plan_revision.wrapping_add(1);
                super::dj_diagnostics::record("rejected",None,None,error.to_string());return Err(error);}
        }
        LocalPlaybackCommand::ArrangeUpcoming { ids, .. } => {
            if player.audition_status().is_none(){player.arrange(ids)?;}
        }
        LocalPlaybackCommand::ToggleShuffle => player.toggle_shuffle(),
        LocalPlaybackCommand::SetShuffle(enabled) => player.set_shuffle(enabled),
        LocalPlaybackCommand::CycleRepeat => player.toggle_loop_mode(),
        LocalPlaybackCommand::SelectQueueIndex(index) => {
            anyhow::ensure!(player.queue_select(index), "queue index is out of bounds");
        }
        LocalPlaybackCommand::RemoveQueueIndex(index) => {
            anyhow::ensure!(
                player.queue_remove(index).is_some(),
                "queue index is out of bounds"
            );
        }
        LocalPlaybackCommand::MoveQueueItem { from, to } => {
            anyhow::ensure!(player.queue_move(from, to), "queue move is out of bounds");
        }
        LocalPlaybackCommand::PlayNext(id) => {
            let track = db
                .get_track_by_id(id)?
                .with_context(|| format!("track {id} was not found"))?;
            anyhow::ensure!(
                std::path::Path::new(&track.path).is_file(),
                "track file is unavailable: {}",
                track.path
            );
            player.queue_add_next(track);
        }
        LocalPlaybackCommand::AddToQueue(id) => {
            let track = db
                .get_track_by_id(id)?
                .with_context(|| format!("track {id} was not found"))?;
            anyhow::ensure!(
                std::path::Path::new(&track.path).is_file(),
                "track file is unavailable: {}",
                track.path
            );
            player.queue_add_later(track);
        }
        LocalPlaybackCommand::InsertQueue {id,index} => {
            let track=db.get_track_by_id(id)?.with_context(||format!("track {id} was not found"))?;
            anyhow::ensure!(std::path::Path::new(&track.path).is_file(),"Track file is unavailable");
            player.queue_insert(track,index);
        }
        LocalPlaybackCommand::ClearUpcoming => player.queue_clear_upcoming(),
        LocalPlaybackCommand::ClearQueue => player.queue_clear(),
        LocalPlaybackCommand::RefreshPaths => {let tracks=player.queue_tracks().into_iter().filter_map(|t|db.get_track_by_id(t.id).ok().flatten()).collect::<Vec<_>>();player.refresh_paths(&tracks);}
        LocalPlaybackCommand::Remote{..}|LocalPlaybackCommand::HoldAudioForUpdate{..}|LocalPlaybackCommand::Shutdown => {}
    }
    Ok(())
}

fn publish(
    target: &Arc<RwLock<LocalPlaybackSnapshot>>,
    player: &AudioPlayer,
    dj_mode: bool,
    queue: Arc<[Track]>,
    queue_revision: u64,
    revision: u64,
    command_error: Option<&str>,
) {
    let status = player.get_status();
    let repeat = match status.loop_mode {
        LoopMode::None => "none",
        LoopMode::All => "all",
        LoopMode::One => "one",
    };
    if let Ok(mut snapshot) = target.write() {
        let queue_entry_ids = if revision == 0 || snapshot.queue_revision != queue_revision {
            player.entry_ids().into()
        } else {
            Arc::clone(&snapshot.queue_entry_ids)
        };
        *snapshot = LocalPlaybackSnapshot {
            revision,
            track: status.track.map(track_from_init),
            queue,
            queue_revision,
            queue_entry_ids,
            pinned_entries: player.pins.iter().copied().collect(),
            arranged_entries: player.arranged.iter().copied().collect(),
            plan_revision: player.plan_revision,
            last_seek: player.last_seek,
            listened: Some(player.listened()),
            repeat_iteration: player.repeat_iteration,
            completed_repeat: player.completed_repeat.clone(),
                audio_levels: player.audio_levels(),
            listening:player.listening.clone(),
            listening_applied:player.listening_applied(),
            ai_stems_active: player.ai_stems_active(),
            applied_listening_revision:player.applied_listening_revision(),requested_listening_revision:player.listening_revision,applied_reverb:player.applied_reverb(),applied_reverb_depth:player.applied_reverb_depth(),reverb_processed_frames:player.reverb_processed_frames(),transition_outcome:player.transition_outcome.clone(),failed_entries:player.failed_entries.iter().copied().collect(),
            audition:player.audition_status(),
            dj_transition: player.transition_status(),
            queue_index: status.queue_index,
            is_playing: status.is_playing,
            position: status.position,
            volume: status.volume,
            dj_mode,
            shuffle: status.shuffle,
            repeat: repeat.to_string(),
            backend: status.backend,
            error: command_error.map(str::to_string).or(status.last_error),
        };
    }
}

#[cfg(test)]
fn crossfade_gains(progress: f32) -> (f32, f32) {
    let angle = progress.clamp(0., 1.) * std::f32::consts::FRAC_PI_2;
    (angle.sin(), angle.cos())
}

fn queue_snapshot(player: &AudioPlayer) -> Arc<[Track]> {
    Arc::from(
        player
            .queue_tracks()
            .into_iter()
            .map(track_from_init)
            .collect::<Vec<_>>(),
    )
}

fn set_error(target: &Arc<RwLock<LocalPlaybackSnapshot>>, error: impl Into<String>) {
    if let Ok(mut snapshot) = target.write() {
        snapshot.error = Some(error.into());
        snapshot.backend = "error".to_string();
        snapshot.revision = snapshot.revision.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossfade_is_equal_power_and_has_correct_endpoints() {
        assert_eq!(crossfade_gains(0.), (0., 1.));
        let (a, b) = crossfade_gains(0.5);
        assert!((a * a + b * b - 1.).abs() < 1e-6);
        let (a, b) = crossfade_gains(1.);
        assert!((a - 1.).abs() < 1e-6 && b.abs() < 1e-6);
    }
    #[test]
    fn djmode_crossfades_real_decoders_and_keeps_queue_identity() {
        // Zero master volume: verify the real output path without audible test tones.
        let temp = tempfile::tempdir().unwrap();
        let db_path = temp.path().join("dj.sqlite");
        let db = Db::open(db_path.to_str().unwrap()).unwrap();
        let mut ids = Vec::new();
        for i in 0..2 {
            let path = temp.path().join(format!("{i}.wav"));
            let rate = 8000u32;
            let length = rate * 14 * 2;
            let mut wav = Vec::new();
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&(36 + length).to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt ");
            wav.extend_from_slice(&16u32.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&rate.to_le_bytes());
            wav.extend_from_slice(&(rate * 2).to_le_bytes());
            wav.extend_from_slice(&2u16.to_le_bytes());
            wav.extend_from_slice(&16u16.to_le_bytes());
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&length.to_le_bytes());
            wav.resize(44 + length as usize, 0);
            std::fs::write(&path, wav).unwrap();
            ids.push(
                db.insert_track(
                    path.to_str().unwrap(),
                    "DJ test",
                    "Artist",
                    "Album",
                    14,
                    length as i64,
                    i,
                )
                .unwrap(),
            );
        }
        drop(db);
        let mut preferences = PlaybackPreferences::default();
        preferences.volume = 0.;
        let service = LocalPlaybackService::start_with_preferences(db_path, preferences).unwrap();
        service
            .send(LocalPlaybackCommand::PlayTracks {
                ids: ids.clone(),
                start_index: 0,
            })
            .unwrap();
        for _ in 0..100 {
            if service.snapshot().track.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if cfg!(target_os = "macos") {
            assert_eq!(
                service.snapshot().backend,
                "MusicOS two-deck",
                "Native audio backend unavailable"
            );
        }
        if service.snapshot().backend != "MusicOS two-deck" {
            return;
        } // Headless hosts cannot establish native audio acceptance.
        service.send(LocalPlaybackCommand::SetDjMode(true)).unwrap();
        service
            .send(LocalPlaybackCommand::SeekAbsolute(11.))
            .unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let entries = service.snapshot().queue_entry_ids;
        service
            .send(LocalPlaybackCommand::PlanTransition(Transition {
                request_id:0,
                outgoing: entries[0],
                incoming: entries[1],
                outgoing_cue: 12.0,
                incoming_cue: 0.,
                duration: 1.,
                tempo: 1.,
                effect: "clean_blend".into(),
            }))
            .unwrap();
        for _ in 0..200 {
            if service.snapshot().queue_index == Some(1) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let s = service.snapshot();
        assert_eq!(
            s.queue_index,
            Some(1),
            "position={} error={:?} entries={:?}",
            s.position,
            s.error,
            s.queue_entry_ids
        );
        assert!(s.dj_mode && s.is_playing);
        assert_eq!(s.queue.iter().map(|t| t.id).collect::<Vec<_>>(), ids);
        assert!(s.position < 4.);
        service.send(LocalPlaybackCommand::Pause).unwrap();
        for _ in 0..100 {
            if !service.snapshot().is_playing {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!service.snapshot().is_playing);
        service
            .send(LocalPlaybackCommand::SetDjMode(false))
            .unwrap();
        service
            .send(LocalPlaybackCommand::SelectQueueIndex(0))
            .unwrap();
        for _ in 0..100 {
            if service.snapshot().queue_index == Some(0) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(service.snapshot().queue_index, Some(0));
    }
    #[test]
    fn snapshot_clones_share_large_queue_storage() {
        let queue = Arc::<[Track]>::from(
            (0..10_000)
                .map(|id| Track {
                    id,
                    title: format!("Track {id}"),
                    ..Default::default()
                })
                .collect::<Vec<_>>(),
        );
        let snapshot = LocalPlaybackSnapshot {
            queue: queue.clone(),
            queue_entry_ids: (0..10_000).collect(),
            ..Default::default()
        };
        let clone = snapshot.clone();
        assert!(Arc::ptr_eq(&snapshot.queue, &clone.queue));
        assert!(Arc::ptr_eq(&snapshot.queue_entry_ids, &clone.queue_entry_ids));
        assert_eq!(clone.queue.len(), 10_000);
        assert_eq!(clone.queue_entry_ids.len(), 10_000);
    }

    #[test]
    fn playback_worker_accepts_commands_without_a_companion_server() {
        let temp = tempfile::tempdir().unwrap();
        let db_path = temp.path().join("playback.sqlite3");
        let service = LocalPlaybackService::start(db_path).unwrap();
        service.send(LocalPlaybackCommand::SetVolume(0.42)).unwrap();
        let mut snapshot = service.snapshot();
        for _ in 0..100 {
            if (snapshot.volume - 0.42).abs() < 0.01 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
            snapshot = service.snapshot();
        }
        assert!((snapshot.volume - 0.42).abs() < 0.01);
        assert!(snapshot.revision > 0);
    }

    #[test]
    fn playback_worker_accepts_queue_insert_commands() {
        let temp = tempfile::tempdir().unwrap();
        let db_path = temp.path().join("playback-queue.sqlite3");
        let first_path = temp.path().join("first.ogg");
        let second_path = temp.path().join("second.ogg");
        let mut wav = Vec::new();
        let length = 16000u32;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + length).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&8000u32.to_le_bytes());
        wav.extend_from_slice(&16000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&length.to_le_bytes());
        wav.resize(44 + length as usize, 0);
        std::fs::write(&first_path, &wav).unwrap();
        std::fs::write(&second_path, &wav).unwrap();
        let db = Db::open(db_path.to_str().unwrap()).unwrap();
        let first = db
            .insert_track(
                first_path.to_str().unwrap(),
                "First",
                "Artist",
                "Album",
                120,
                4,
                1,
            )
            .unwrap();
        let second = db
            .insert_track(
                second_path.to_str().unwrap(),
                "Second",
                "Artist",
                "Album",
                120,
                4,
                1,
            )
            .unwrap();
        drop(db);
        let service = LocalPlaybackService::start(db_path).unwrap();
        service
            .send(LocalPlaybackCommand::AddToQueue(first))
            .unwrap();
        service
            .send(LocalPlaybackCommand::PlayNext(second))
            .unwrap();
        service.send(LocalPlaybackCommand::InsertQueue{id:first,index:1}).unwrap();
        service.send(LocalPlaybackCommand::SetVolume(0.5)).unwrap();
        let mut snapshot = service.snapshot();
        for _ in 0..100 {
            if (snapshot.volume - 0.5).abs() < 0.01 && snapshot.queue.len() == 3 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
            snapshot = service.snapshot();
        }
        assert!((snapshot.volume - 0.5).abs() < 0.01);
        assert_eq!(
            snapshot
                .queue
                .iter()
                .map(|track| track.id)
                .collect::<Vec<_>>(),
            vec![first, first, second]
        );
        assert_eq!(snapshot.queue_index, Some(0));
        assert_eq!(snapshot.queue_entry_ids.iter().collect::<std::collections::HashSet<_>>().len(),3);
        assert!(snapshot.error.is_none(), "{:?}", snapshot.error);
        assert!(snapshot.revision > 0);
    }

    #[test]
    fn collection_playback_preserves_visible_order_and_selected_start() {
        let temp = tempfile::tempdir().unwrap();
        let db_path = temp.path().join("collection.sqlite3");
        let db = Db::open(db_path.to_str().unwrap()).unwrap();
        let mut ids = Vec::new();
        for index in 0..3 {
            let path = temp.path().join(format!("{index}.ogg"));
            std::fs::write(&path, b"test").unwrap();
            ids.push(
                db.insert_track(
                    path.to_str().unwrap(),
                    &format!("Track {index}"),
                    "Artist",
                    "Album",
                    120,
                    4,
                    index,
                )
                .unwrap(),
            );
        }

        drop(db);
        let service = LocalPlaybackService::start(db_path).unwrap();
        service
            .send(LocalPlaybackCommand::PlayTracks {
                ids: ids.clone(),
                start_index: 1,
            })
            .unwrap();
        let mut snapshot = service.snapshot();
        for _ in 0..100 {
            if snapshot.queue.len() == 3 && snapshot.queue_index == Some(1) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
            snapshot = service.snapshot();
        }
        assert_eq!(
            snapshot
                .queue
                .iter()
                .map(|track| track.id)
                .collect::<Vec<_>>(),
            ids
        );
        assert_eq!(snapshot.queue_index, Some(1));

        service.send(LocalPlaybackCommand::Next).unwrap();
        for _ in 0..100 {
            snapshot = service.snapshot();
            if snapshot.queue_index == Some(2) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(snapshot.queue_index, Some(2));
    }
}

#[cfg(test)]mod repair_tests {
 use super::*;
 fn wave(path:&PathBuf,seconds:u32){let rate=8000u32;let length=rate*seconds*2;let mut w=Vec::new();w.extend(b"RIFF");w.extend((36+length).to_le_bytes());w.extend(b"WAVEfmt ");w.extend(16u32.to_le_bytes());w.extend(1u16.to_le_bytes());w.extend(1u16.to_le_bytes());w.extend(rate.to_le_bytes());w.extend((rate*2).to_le_bytes());w.extend(2u16.to_le_bytes());w.extend(16u16.to_le_bytes());w.extend(b"data");w.extend(length.to_le_bytes());w.resize(44+length as usize,0);std::fs::write(path,w).unwrap();}
 fn wait_for(service:&LocalPlaybackService,condition:impl Fn(&LocalPlaybackSnapshot)->bool)->LocalPlaybackSnapshot{let end=std::time::Instant::now()+Duration::from_secs(15);loop{let s=service.snapshot();if condition(&s){return s;}assert!(std::time::Instant::now()<end,"Timed out: {s:?}");std::thread::sleep(Duration::from_millis(20));}}
 #[test]
 fn audio_hold_blocks_playback_until_released() {
     let temp = tempfile::tempdir().unwrap();
     let path = temp.path().join("update.sqlite");
     let song = temp.path().join("song.wav");
     wave(&song, 12);
     let db = Db::open(path.to_str().unwrap()).unwrap();
     let id = db.insert_track(song.to_str().unwrap(), "Song", "Artist", "Album", 12, 100, 0).unwrap();
     drop(db);
     let service = LocalPlaybackService::start_with_preferences(path, PlaybackPreferences { volume: 0., ..Default::default() }).unwrap();
     let client = service.client();
     let play = || RemotePlayback::Play { ids: vec![id], start: 0 };
     let hold = client.hold_audio_for_update(false).unwrap();
     assert!(client.remote(play()).is_err());
     drop(hold);
     client.remote(play()).unwrap();
     wait_for(&service, |snapshot| snapshot.is_playing);
     assert!(client.hold_audio_for_update(false).is_err());
     client.send(LocalPlaybackCommand::Audition(id)).unwrap();
     wait_for(&service, |snapshot| snapshot.audition.is_some());
     assert!(client.hold_audio_for_update(false).is_err());
     let hold = client.hold_audio_for_update(true).unwrap();
     let saved = service.snapshot();
     assert!(!saved.is_playing && saved.audition.is_none());
     assert!(client.remote(play()).is_err());
     drop(hold);
 }
 #[test]fn auditions_restore_duplicate_queue_identity_position_and_pause_state(){
  let temp=tempfile::tempdir().unwrap();let path=temp.path().join("audition.sqlite");let db=Db::open(path.to_str().unwrap()).unwrap();let main=temp.path().join("main.wav");let excerpt=temp.path().join("excerpt.wav");wave(&main,12);wave(&excerpt,2);
  let id=db.insert_track(main.to_str().unwrap(),"Main","Artist","Album",12,100,0).unwrap();let preview=db.insert_track(excerpt.to_str().unwrap(),"Preview","Artist","Other",2,100,1).unwrap();drop(db);
  let service=LocalPlaybackService::start_with_preferences(path,PlaybackPreferences{volume:0.,..Default::default()}).unwrap();service.send(LocalPlaybackCommand::PlayTracks{ids:vec![id,id],start_index:0}).unwrap();let before=wait_for(&service,|s|s.position>0.25&&s.is_playing);let entries=before.queue_entry_ids.clone();
  service.send(LocalPlaybackCommand::Audition(preview)).unwrap();let during=wait_for(&service,|s|s.audition.as_ref().is_some_and(|a|a.position>0.2));assert!(!during.is_playing);assert_eq!(during.track.as_ref().unwrap().id,id);assert_eq!(during.queue_entry_ids,entries);let frozen=during.position;
  service.send(LocalPlaybackCommand::PlanTransition(Transition{request_id:700,outgoing:entries[0],incoming:entries[1],outgoing_cue:10.,incoming_cue:0.,duration:2.,tempo:1.,effect:String::new()})).unwrap();let still=wait_for(&service,|s|s.audition.as_ref().is_some_and(|a|a.position>0.5));assert!(still.error.is_none());
  let restored=wait_for(&service,|s|s.audition.is_none()&&s.is_playing);assert_eq!(restored.queue_entry_ids,entries);assert!((restored.position-frozen).abs()<0.35);
  service.send(LocalPlaybackCommand::Pause).unwrap();wait_for(&service,|s|!s.is_playing);service.send(LocalPlaybackCommand::Audition(preview)).unwrap();wait_for(&service,|s|s.audition.is_some());service.send(LocalPlaybackCommand::EndAudition).unwrap();let stopped=wait_for(&service,|s|s.audition.is_none());assert!(!stopped.is_playing);assert_eq!(stopped.queue_entry_ids,entries);assert_eq!(stopped.queue_index,Some(0));
 }
 #[test]fn previews_play_with_their_own_effects_and_keep_the_main_song_resuming(){
  use super::super::listening::Listening;
  let temp=tempfile::tempdir().unwrap();let path=temp.path().join("audition.sqlite");let db=Db::open(path.to_str().unwrap()).unwrap();let main=temp.path().join("main.wav");let excerpt=temp.path().join("excerpt.wav");wave(&main,12);wave(&excerpt,3);
  let id=db.insert_track(main.to_str().unwrap(),"Main","Artist","Album",12,100,0).unwrap();let preview=db.insert_track(excerpt.to_str().unwrap(),"Preview","Artist","Other",3,100,1).unwrap();drop(db);
  let service=LocalPlaybackService::start_with_preferences(path,PlaybackPreferences{volume:0.,..Default::default()}).unwrap();let song=Listening{reverb:0.45,..Default::default()};
  service.send(LocalPlaybackCommand::SetListening(song.clone())).unwrap();service.send(LocalPlaybackCommand::PlayTrack(id)).unwrap();wait_for(&service,|s|s.position>0.25&&s.is_playing&&s.listening==song);
  service.send(LocalPlaybackCommand::AuditionWith(preview,song.clone())).unwrap();wait_for(&service,|s|s.audition.as_ref().is_some_and(|a|a.position>0.1));
  service.send(LocalPlaybackCommand::AuditionWith(preview,Listening::default())).unwrap();let during=wait_for(&service,|s|s.audition.as_ref().is_some_and(|a|a.position>0.1)&&s.listening==Listening::default());assert!(during.error.is_none());
  let restored=wait_for(&service,|s|s.audition.is_none()&&s.is_playing);assert_eq!(restored.track.as_ref().unwrap().id,id);
 }
 #[test]fn automatic_promotions_skip_corrupt_incoming_without_mutating_queue(){
  let temp=tempfile::tempdir().unwrap();let path=temp.path().join("test.sqlite");let db=Db::open(path.to_str().unwrap()).unwrap();let mut ids=Vec::new();
  for i in 0..4 {let audio=temp.path().join(format!("{i}.wav"));if i==1 {std::fs::write(&audio,b"corrupt audio").unwrap();}else{wave(&audio,3);}ids.push(db.insert_track(audio.to_str().unwrap(),"Automatic test","Artist","Same album",3,100,i).unwrap());}drop(db);
  let service=LocalPlaybackService::start_with_preferences(path,PlaybackPreferences{volume:0.,..Default::default()}).unwrap();service.send(LocalPlaybackCommand::SetDjMode(true)).unwrap();service.send(LocalPlaybackCommand::PlayTracks{ids:ids.clone(),start_index:0}).unwrap();
  let end=std::time::Instant::now()+Duration::from_secs(15);let mut active=false;let mut promoted=false;let mut entries:Arc<[u64]>=Arc::from([]);
  while std::time::Instant::now()<end {let s=service.snapshot();if entries.is_empty()&&!s.queue_entry_ids.is_empty(){entries=s.queue_entry_ids.clone();}active|=s.dj_transition.as_ref().is_some_and(|p|p.active);promoted|=s.queue_index==Some(2);if s.queue_index==Some(3){assert!(active&&promoted,"Missing automatic overlap or intermediate promotion");assert_eq!(s.queue_entry_ids,entries);assert_eq!(s.queue.iter().map(|t|t.id).collect::<Vec<_>>(),ids);assert!(s.failed_entries.contains(&entries[1]));service.send(LocalPlaybackCommand::Pause).unwrap();return;}std::thread::sleep(Duration::from_millis(20));}
  panic!("Automatic playback stuck: {:?}",service.snapshot());
 }
 #[test]fn reverb_changes_are_applied_without_a_decoder_revision(){
  let temp=tempfile::tempdir().unwrap();let path=temp.path().join("test.sqlite");let db=Db::open(path.to_str().unwrap()).unwrap();let audio=temp.path().join("song.wav");wave(&audio,4);let id=db.insert_track(audio.to_str().unwrap(),"Reverb","Artist","Album",4,64000,0).unwrap();drop(db);
  let service=LocalPlaybackService::start_with_preferences(path,PlaybackPreferences{volume:0.,..Default::default()}).unwrap();service.send(LocalPlaybackCommand::PlayTracks{ids:vec![id],start_index:0}).unwrap();
  for amount in [0.45,1.,0.2,0.] {let settings=super::super::listening::Listening{reverb:amount,reverb_depth:amount,..Default::default()};service.send(LocalPlaybackCommand::SetListening(settings)).unwrap();let end=std::time::Instant::now()+Duration::from_secs(3);loop {let s=service.snapshot();if s.listening_applied&&s.applied_reverb==amount&&s.applied_reverb_depth==amount&&s.requested_listening_revision==s.applied_listening_revision{break;}assert!(std::time::Instant::now()<end,"Mixer did not apply reverb: {s:?}");std::thread::sleep(Duration::from_millis(20));}}
  service.send(LocalPlaybackCommand::Pause).unwrap();
 }
}
