//! Desktop-only, local DSP estimates. These are not Sparklist embeddings.
use anyhow::{ensure, Result};
use rodio::Source;
use rustfft::{num_complex::Complex, FftPlanner};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime},
};
const VERSION: &str = "dsp-8-bounded-excerpt-tempo-11025-4096-512";
const RATE: usize = 11025;
const EXCERPT_SECONDS: usize = 18;
const EXCERPT_SAMPLES: usize = RATE * EXCERPT_SECONDS;

struct Excerpt<'a> {
    mono: &'a [f32],
    key_samples: usize,
    hint_span: Option<std::ops::Range<usize>>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Features {
    pub track_id: i64,
    pub bpm: Option<f32>,
    pub bpm_confidence: f32,
    pub key: Option<String>,
    pub key_index: Option<usize>,
    pub key_confidence: f32,
    #[serde(default)]
    pub structure: Option<crate::structure::Structure>,
}
#[derive(Clone, Default, Serialize)]
pub struct Status {
    pub running: bool,
    pub paused: bool,
    pub processed: usize,
    pub total: usize,
    pub features: Vec<Features>,
    pub errors: Vec<String>,
}
#[derive(Default, Clone)]
pub struct Analysis {
    pub status: Arc<Mutex<Status>>,
    cancel: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    priority: Arc<Mutex<Vec<i64>>>,
    requested: Arc<Mutex<Vec<(i64,String,i64)>>>,
    seed_priority: Arc<Mutex<Vec<i64>>>,
    model_setup: Arc<Mutex<Option<(PathBuf,PathBuf,bool)>>>,
    revisions:Arc<Mutex<std::collections::HashMap<i64,usize>>>,
    stop_once: Arc<AtomicBool>,
    attempted: Arc<Mutex<std::collections::HashSet<(i64,String)>>>,
}
fn identity(path: &Path) -> Result<String> {
    let m = std::fs::metadata(path)?;
    Ok(format!(
        "{}:{}:{}",
        path.display(),
        m.len(),
        m.modified()?
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_nanos()
    ))
}
fn cache(db: &Path) -> Result<musicos_init::database::Connection> {
    let c = musicos_init::database::Connection::open_background(db)?;
    c.busy_timeout(Duration::from_secs(5))?;
    musicos_init::database_access::initialize_schema(db,"audio-analysis-v1",||{c.execute_batch("CREATE TABLE IF NOT EXISTS desktop_dsp_v1(track_id INTEGER PRIMARY KEY,identity TEXT NOT NULL,version TEXT NOT NULL,result TEXT NOT NULL)")?;Ok(())})?;
    Ok(c)
}
pub fn cached(db:&Path,id:i64,path:&str)->Option<Features>{cached_mode(db,id,path,false)}
/// Old valid results remain usable while the worker replaces them incrementally.
pub fn cached_current(db:&Path,id:i64,path:&str)->Option<Features>{cached_mode(db,id,path,true)}
fn cached_mode(db: &Path, id: i64, path: &str,current:bool) -> Option<Features> {
    let signature = identity(Path::new(path)).ok()?;
    cache(db)
        .ok()?
        .query_row(
            "SELECT result FROM desktop_dsp_v1 WHERE track_id=? AND identity=? AND (?=0 OR version=?)",
            rusqlite::params![id, signature, current, VERSION],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}
pub fn cached_many(db:&Path,tracks:&[(i64,&str)])->Vec<Option<Features>>{cached_many_mode(db,tracks,false)}
pub(crate) fn cached_mix_audio(db:&Path,tracks:&[(i64,&str)])->Vec<(i64,Option<f32>,Option<f32>)>{
    let Ok(conn)=cache(db) else{return Vec::new()};
    let Ok(mut query)=conn.prepare(
        "SELECT CASE WHEN json_extract(result,'$.bpm_confidence') >= 0.5 THEN json_extract(result,'$.bpm') END, json_extract(result,'$.structure.energy') FROM desktop_dsp_v1 WHERE track_id=? AND identity=? AND json_valid(result)",
    ) else{return Vec::new()};
    tracks.iter().filter_map(|&(id,path)|{
        let signature=identity(Path::new(path)).ok()?;
        let (bpm,energy):(Option<f32>,Option<f32>)=query.query_row(rusqlite::params![id,signature],|row|Ok((row.get(0)?,row.get(1)?))).ok()?;
        Some((id,bpm.filter(|b|b.is_finite()&&*b>0.),energy.filter(|e|e.is_finite())))
    }).collect()
}
/// Heart motion needs tempo, not each song's full beat/structure payload.
pub fn cached_rhythms(db:&Path,tracks:&[(i64,&str)])->Result<Vec<(i64,f32,Option<f32>)>> {
    let connection=cache(db)?;
    let mut statement=connection.prepare("SELECT track_id,identity,json_extract(result,'$.bpm'),CASE WHEN json_extract(result,'$.structure.beat_confidence')>=0.5 THEN json_extract(result,'$.structure.beats[0]') END FROM desktop_dsp_v1 WHERE json_valid(result)")?;
    let rows=statement.query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,Option<f32>>(2)?,r.get::<_,Option<f32>>(3)?)))?;
    let paths=tracks.iter().copied().collect::<std::collections::HashMap<_,_>>();
    let mut tempos=Vec::new();
    for row in rows {
        let (id,signature,bpm,offset)=row?;
        if let Some(bpm)=bpm.filter(|b|b.is_finite()&&(20.0..=400.0).contains(b)) {
            if paths.get(&id).is_some_and(|path|identity(Path::new(path)).is_ok_and(|current|current==signature)) {tempos.push((id,bpm,offset.filter(|v|v.is_finite()&&*v>=0.)));}
        }
    }
    Ok(tempos)
}
#[cfg(test)]
pub fn cached_tempos(db:&Path,tracks:&[(i64,&str)])->Result<Vec<(i64,f32)>>{Ok(cached_rhythms(db,tracks)?.into_iter().map(|(id,bpm,_)|(id,bpm)).collect())}
pub fn cached_many_current(db:&Path,tracks:&[(i64,&str)])->Vec<Option<Features>>{cached_many_mode(db,tracks,true)}
fn cached_many_mode(db: &Path, tracks: &[(i64, &str)],current:bool) -> Vec<Option<Features>> {
    let lookup = (|| -> Result<Vec<Option<Features>>> {
        let conn = cache(db)?;
        let mut query = conn.prepare(
            "SELECT result FROM desktop_dsp_v1 WHERE track_id=? AND identity=? AND (?=0 OR version=?)",
        )?;
        Ok(tracks.iter().map(|(id, path)| {
            let signature = identity(Path::new(path)).ok()?;
            let row = query.query_row(rusqlite::params![id, signature, current, VERSION], |row| row.get::<_, String>(0)).ok()?;
            serde_json::from_str(&row).ok()
        }).collect())
    })();
    lookup.unwrap_or_else(|_| vec![None; tracks.len()])
}

#[derive(Clone,Copy,Debug,Default)]
pub struct Progress {pub running:bool,pub paused:bool,pub processed:usize,pub total:usize}
impl Analysis {
    pub fn progress(&self)->Progress {let s=self.status.lock().unwrap_or_else(|e|e.into_inner());Progress{running:s.running,paused:s.paused,processed:s.processed,total:s.total}}
    pub fn pair_revision(&self,ids:&[i64])->usize {let revisions=self.revisions.lock().unwrap_or_else(|e|e.into_inner());ids.iter().map(|id|revisions.get(id).copied().unwrap_or(0)).sum()}
    pub fn request_seeds(&self,tracks:Vec<(i64,String,i64)>,model:Option<(PathBuf,PathBuf,bool)>)->bool{
        let status=self.status.lock().unwrap_or_else(|e|e.into_inner());if !status.running{return false;}
        *self.seed_priority.lock().unwrap_or_else(|e|e.into_inner())=tracks.iter().map(|t|t.0).collect();
        self.requested.lock().unwrap_or_else(|e|e.into_inner()).extend(tracks);
        if model.is_some(){*self.model_setup.lock().unwrap_or_else(|e|e.into_inner())=model;}true
    }
    pub fn prioritize_seed(&self,ids:Vec<i64>){*self.seed_priority.lock().unwrap_or_else(|e|e.into_inner())=ids;}
    pub fn prioritize(&self, ids: Vec<i64>) {
        *self.priority.lock().unwrap_or_else(|e| e.into_inner()) = ids;
    }
    pub fn snapshot(&self) -> Status {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    pub fn auto_allowed(&self) -> bool {
        !self.cancel.load(Ordering::Relaxed) && !self.paused.load(Ordering::Relaxed)
    }
    pub fn control(&self, action: &str) -> Result<()> {
        match action {
            "cancel" => {
                self.stop_once.store(false, Ordering::Relaxed);
                self.cancel.store(true, Ordering::Relaxed);
            }
            "pause" => self.paused.store(true, Ordering::Relaxed),
            "resume" => self.paused.store(false, Ordering::Relaxed),
            _ => anyhow::bail!("Unknown analysis action"),
        };
        self.status.lock().unwrap_or_else(|e| e.into_inner()).paused =
            self.paused.load(Ordering::Relaxed);
        Ok(())
    }
    /// Stops the current batch without turning off later automatic analysis, unlike "cancel".
    pub fn stop_batch(&self) {
        let status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        if status.running && !self.cancel.load(Ordering::Relaxed) {
            self.stop_once.store(true, Ordering::Relaxed);
            self.cancel.store(true, Ordering::Relaxed);
        }
    }
    /// Turning Sparklist on, or installing its model, asks for songs to be prepared again.
    pub fn allow_automatic(&self) {
        self.attempted.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        if status.running {
            // Let a cancelled batch finish stopping; automatic work may follow it.
            if self.cancel.load(Ordering::Relaxed) {
                self.stop_once.store(true, Ordering::Relaxed);
            }
        } else {
            self.cancel.store(false, Ordering::Relaxed);
            self.paused.store(false, Ordering::Relaxed);
        }
    }
    /// Expects the status lock to be held, so a new batch cannot start in between.
    fn finish_batch(&self, status: &mut Status) {
        status.running = false;
        status.paused = false;
        if self.stop_once.swap(false, Ordering::Relaxed) {
            self.cancel.store(false, Ordering::Relaxed);
            self.paused.store(false, Ordering::Relaxed);
        }
    }
    /// Prepares songs that arrived without an import. Each version of a file is tried once per
    /// launch, so an unreadable song is not decoded again every minute.
    pub fn catch_up(
        &self,
        db: PathBuf,
        tracks: Vec<(i64, String, i64)>,
        model: (PathBuf, PathBuf, bool),
    ) -> Result<usize> {
        if !self.auto_allowed() || self.progress().running {
            return Ok(0);
        }
        let (keys, fresh): (Vec<_>, Vec<_>) = {
            let attempted = self.attempted.lock().unwrap_or_else(|e| e.into_inner());
            tracks
                .into_iter()
                .filter_map(|track| Some(((track.0, identity(Path::new(&track.1)).ok()?), track)))
                .filter(|(key, _)| !attempted.contains(key))
                .unzip()
        };
        if fresh.is_empty() {
            return Ok(0);
        }
        let count = fresh.len();
        self.start_with_model(db, fresh, Some(model))?;
        self.attempted.lock().unwrap_or_else(|e| e.into_inner()).extend(keys);
        Ok(count)
    }
    pub fn start(&self, db: PathBuf, tracks: Vec<(i64, String, i64)>) -> Result<()> {
        self.start_with_model(db, tracks, None)
    }
    pub fn start_with_model(
        &self,
        db: PathBuf,
        tracks: Vec<(i64, String, i64)>,
        model_setup: Option<(PathBuf, PathBuf, bool)>,
    ) -> Result<()> {
        self.start_options(db,tracks,model_setup,false,false,false)
    }
    pub fn analyze_imports(
        &self,
        db: PathBuf,
        tracks: Vec<(i64, String, i64)>,
        model: Option<(PathBuf, PathBuf, bool)>,
    ) -> Result<()> {
        if tracks.is_empty() {
            return Ok(());
        }
        self.start_options(db, tracks, model, false, false, true)
    }
    pub fn rescan(&self,db:PathBuf,tracks:Vec<(i64,String,i64)>,model:Option<(PathBuf,PathBuf,bool)>,force:bool)->Result<()> {
        self.start_options(db,tracks,model,true,force,false)
    }
    fn start_options(&self,db:PathBuf,tracks:Vec<(i64,String,i64)>,model_setup:Option<(PathBuf,PathBuf,bool)>,refresh_metadata:bool,force:bool,queue_if_running:bool)->Result<()> {
        {
            let mut s = self.status.lock().unwrap_or_else(|e| e.into_inner());
            if s.running && queue_if_running {
                if model_setup.is_some() {
                    *self.model_setup.lock().unwrap_or_else(|e| e.into_inner()) = model_setup;
                }
                self.requested.lock().unwrap_or_else(|e| e.into_inner()).extend(tracks);
                return Ok(());
            }
            ensure!(
                !s.running,
                "Analysis is already running. Pause or cancel it first."
            );
            *s = Status {
                running: true,
                total: tracks.len(),
                ..Default::default()
            };
            self.cancel.store(false, Ordering::Relaxed);
            self.paused.store(false, Ordering::Relaxed);
            self.stop_once.store(false, Ordering::Relaxed);
            *self.model_setup.lock().unwrap_or_else(|e|e.into_inner())=model_setup.clone();
        }
        let worker = self.clone();
        std::thread::Builder::new().name("musicos-audio-analysis".into()).spawn(move||{
   let mut model=model_setup.and_then(|(dir,runtime,evaluation)|match crate::spark_engine::Model::load(&dir,&runtime,evaluation){Ok(model)=>Some(model),Err(error)=>{worker.status.lock().unwrap_or_else(|e|e.into_inner()).errors.push(format!("Audio model: {error:#}"));None}});
   let mut remaining=tracks;
   loop {
    let pending=worker.requested.lock().unwrap_or_else(|e|e.into_inner()).drain(..).collect::<Vec<_>>();
    for track in pending{if !remaining.iter().any(|t|t.0==track.0){remaining.push(track);worker.status.lock().unwrap_or_else(|e|e.into_inner()).total+=1;}}
    if remaining.is_empty(){let mut status=worker.status.lock().unwrap_or_else(|e|e.into_inner());if !worker.requested.lock().unwrap_or_else(|e|e.into_inner()).is_empty(){continue;}worker.finish_batch(&mut status);return;}
    if model.is_none(){let setup=worker.model_setup.lock().unwrap_or_else(|e|e.into_inner()).take();if let Some((dir,runtime,beta))=setup{match crate::spark_engine::Model::load(&dir,&runtime,beta){Ok(value)=>model=Some(value),Err(e)=>worker.status.lock().unwrap_or_else(|e|e.into_inner()).errors.push(format!("Audio model: {e:#}"))}}}
    let mut priority=worker.seed_priority.lock().unwrap_or_else(|e|e.into_inner()).clone();
    priority.extend(worker.priority.lock().unwrap_or_else(|e|e.into_inner()).iter().copied());
    let index=remaining.iter().enumerate().min_by_key(|(_,t)|priority.iter().position(|id|*id==t.0).unwrap_or(usize::MAX)).map(|(i,_)|i).unwrap();
    let (id,path,mut duration)=remaining.remove(index);
    worker.seed_priority.lock().unwrap_or_else(|e|e.into_inner()).retain(|seed|*seed!=id);
    if !worker.checkpoint(){break;}
    if refresh_metadata {
     let probe=(||->Result<()>{let library=musicos_init::database::Db::open(&db.to_string_lossy())?;let track=library.get_track_by_id(id)?.ok_or_else(||anyhow::anyhow!("Song no longer exists"))?;
      let metadata=crate::desktop_metadata::refresh(&db,&musicos_desktop::local::library::track_from_init(track))?;if let Some(seconds)=metadata.duration{duration=seconds as i64;}Ok(())})();
     if let Err(error)=probe {let mut status=worker.status.lock().unwrap_or_else(|e|e.into_inner());if status.errors.len()<20{status.errors.push(format!("Specifications {}: {error:#}",Path::new(&path).file_name().unwrap_or_default().to_string_lossy()));}}
    }
    let mut refreshed=false;let result=(||->Result<Features>{if !force {if let Some(f)=cached_current(&db,id,&path){return Ok(f)}}refreshed=true;let signature=identity(Path::new(&path))?;
     let mut excerpts = Vec::new();
     let length = (duration.max(0) as usize).saturating_mul(RATE);
     let remaining = length.saturating_sub(EXCERPT_SAMPLES);
     let (starts, key_count): (&[usize], usize) = if remaining > EXCERPT_SAMPLES {
         (&[0, remaining / 2, (remaining as f64 * 0.85) as usize], 3)
     } else if remaining > 0 {
         (&[0, remaining], 1)
     } else {
         (&[0], 1)
     };
     // Whole-second metadata can hide a partial second just over the cap.
     let decode_limit = if starts.len() == 1 { EXCERPT_SAMPLES + RATE } else { EXCERPT_SAMPLES };
     for &start in starts {
         ensure!(worker.checkpoint(), "Analysis cancelled");
         let mut decoder = musicos_desktop::local::decoded_audio::open(Path::new(&path))?;
         if start > 0 && decoder.try_seek(Duration::from_secs_f64(start as f64 / RATE as f64)).is_err() {
             break;
         }
         ensure!(decoder.sample_rate() > 0 && decoder.channels() > 0, "Invalid audio format");
         let uniform = crate::structure::MonoResampler::new(decoder, RATE as u32);
         let mut mono = Vec::with_capacity(decode_limit);
         for (i, sample) in uniform.take(decode_limit).enumerate() {
             if i % RATE == 0 { ensure!(worker.checkpoint(), "Analysis cancelled"); }
             mono.push(sample);
         }
         excerpts.push(mono);
     }
     ensure!(identity(Path::new(&path))?==signature,"File changed during analysis; run analysis again");
     let (mut f, hint) = extract_mode(
         id,
         excerpts.iter().enumerate().map(|(index, mono)| Excerpt {
             mono,
             key_samples: if index < key_count { EXCERPT_SAMPLES } else { 0 },
             hint_span: hint_span(starts, excerpts.len(), index, mono.len(), decode_limit),
         }),
         false,
     );
     let structure=crate::structure::scan(Path::new(&path),hint,f.bpm_confidence,||worker.checkpoint())?;
     if structure.beat_confidence>=0.5 {f.bpm=structure.tempo;f.bpm_confidence=structure.beat_confidence;}f.structure=Some(structure);ensure!(identity(Path::new(&path))?==signature,"File changed during analysis; run analysis again");cache(&db)?.execute("INSERT INTO desktop_dsp_v1 VALUES(?,?,?,?) ON CONFLICT(track_id) DO UPDATE SET identity=excluded.identity,version=excluded.version,result=excluded.result",rusqlite::params![id,signature,VERSION,serde_json::to_string(&f)?])?;Ok(f)})();
    if worker.cancel.load(Ordering::Relaxed){break;}
    if result.is_ok() {if let Some(model)=model.as_mut(){if let Err(error)=crate::embeddings::analyze(&db,id,Path::new(&path),duration as f32,model,||worker.checkpoint()){if !worker.cancel.load(Ordering::Relaxed){let mut status=worker.status.lock().unwrap_or_else(|e|e.into_inner());if status.errors.len()<20 {status.errors.push(format!("Audio embedding {}: {error:#}",Path::new(&path).file_name().unwrap_or_default().to_string_lossy()));}}}}}
    if worker.cancel.load(Ordering::Relaxed){break;}
    if refreshed&&result.is_ok(){let mut revisions=worker.revisions.lock().unwrap_or_else(|e|e.into_inner());*revisions.entry(id).or_default()+=1;}
    let mut s=worker.status.lock().unwrap_or_else(|e|e.into_inner());match result {Ok(f)=>s.features.push(f),Err(e)=>{if s.errors.len()<20{s.errors.push(format!("{}: {e:#}",Path::new(&path).file_name().unwrap_or_default().to_string_lossy()));}}}s.processed+=1;
   }
   let mut s=worker.status.lock().unwrap_or_else(|e|e.into_inner());worker.finish_batch(&mut s);
  })?;
        Ok(())
    }
    fn checkpoint(&self) -> bool {
        while self.paused.load(Ordering::Relaxed) && !self.cancel.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(80));
        }
        !self.cancel.load(Ordering::Relaxed)
    }
}
// Keep full excerpts for key and fallback BPM. Only clip their overlap when
// asking two sections to independently corroborate a hint for the full scan.
fn hint_span(
    starts: &[usize],
    decoded: usize,
    i: usize,
    len: usize,
    decode_limit: usize,
) -> Option<std::ops::Range<usize>> {
    if decoded == 1 && len < decode_limit {
        return Some(0..len);
    }
    if decoded != starts.len() || decoded < 2 {
        return None;
    }
    let start = starts[i];
    let lower = if i == 0 {
        0
    } else {
        (EXCERPT_SAMPLES.saturating_sub(start - starts[i - 1])).div_ceil(2)
    };
    let upper = if i + 1 == starts.len() {
        len
    } else {
        (EXCERPT_SAMPLES - EXCERPT_SAMPLES.saturating_sub(starts[i + 1] - start) / 2).min(len)
    };
    (lower < upper).then_some(lower..upper)
}

pub fn extract(id: i64, excerpts: &[Vec<f32>]) -> Features {
    extract_mode(id, excerpts.iter().map(|mono| full_excerpt(mono)), false).0
}

pub fn extract_multiband(id: i64, excerpts: &[Vec<f32>]) -> Features {
    extract_mode(id, excerpts.iter().map(|mono| full_excerpt(mono)), true).0
}

fn full_excerpt(mono: &[f32]) -> Excerpt<'_> {
    Excerpt {
        mono,
        key_samples: mono.len(),
        hint_span: None,
    }
}

fn extract_mode<'a>(
    id: i64,
    excerpts: impl ExactSizeIterator<Item = Excerpt<'a>>,
    multiband: bool,
) -> (Features, Option<f32>) {
    let n = 4096;
    let hop = 512;
    let fft = FftPlanner::<f32>::new().plan_fft_forward(n);
    let mut chroma = [0_f32; 12];
    let mut tempos = Vec::new();
    let mut hints = Vec::new();
    let count = excerpts.len();
    for Excerpt {
        mono,
        key_samples,
        hint_span,
    } in excerpts
    {
        let mut onset = Vec::new();
        let mut whitening=crate::onsets::Multiband::default();
        let mut previous = vec![0_f32; n / 2];
        let mut buf = vec![Complex::new(0., 0.); n];
        for (i, frame) in mono.windows(n).step_by(hop).enumerate() {
            let measure_key = i * hop + n <= key_samples;
            for (i, &s) in frame.iter().enumerate() {
                buf[i] = Complex::new(
                    s * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()),
                    0.,
                );
            }
            fft.process(&mut buf);
            let mut flux = [0.;3];
            for k in 1..n / 2 {
                let frequency = k as f32 * RATE as f32 / n as f32;
                let magnitude = buf[k].norm();
                if frequency < 4000. {
                    flux[if frequency<200.{0}else if frequency<2000.{1}else{2}] += if multiband{((1.+magnitude).ln() - (1.+previous[k]).ln()).max(0.)}else{(magnitude-previous[k]).max(0.)};
                }
                previous[k] = magnitude;
                if measure_key
                    && (65.0..2000.0).contains(&frequency)
                    && magnitude > buf[k - 1].norm()
                    && magnitude >= buf[k + 1].norm()
                {
                    let midi = 69. + 12. * (frequency / 440.).log2();
                    let pitch = midi.round();
                    if (midi - pitch).abs() < 0.35 {
                        chroma[(pitch as i32).rem_euclid(12) as usize] += magnitude;
                    }
                }
            }
            onset.push(if multiband{whitening.combine(flux)}else{flux.iter().sum()});
        }
        let measure_tempo = |flux| crate::beat::excerpt_tempo(flux, hop as f32 / RATE as f32);
        let tempo = measure_tempo(&onset);
        if let Some(tempo) = tempo {
            tempos.push(tempo);
        }
        if let Some(span) = hint_span {
            let hint = if span.start == 0 && span.end == mono.len() {
                tempo
            } else {
                // An onset compares adjacent frames; keep both inside the span.
                let first = if span.start == 0 {
                    0
                } else {
                    span.start.div_ceil(hop) + 1
                };
                let end = span.end.checked_sub(n).map_or(0, |last| last / hop + 1);
                onset.get(first..end).and_then(measure_tempo)
            };
            if let Some(hint) = hint {
                hints.push(hint);
            }
        }
    }
    let (tempo, _) = select_excerpt_tempo(&mut tempos, count);
    let (_, consensus) = select_excerpt_tempo(&mut hints, count);
    let major = [
        6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
    ];
    let minor = [
        6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
    ];
    let mut scores = Vec::new();
    for (mode, profile) in [major, minor].iter().enumerate() {
        for root in 0..12 {
            let rotated = std::array::from_fn::<_, 12, _>(|i| chroma[(root + i) % 12]);
            scores.push((root + 12 * mode, correlation(&rotated, profile)));
        }
    }
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    let best = scores[0];
    let confidence = ((best.1 - scores[1].1) * 4.).clamp(0., 1.);
    let key = if best.1 > 0.45 && confidence > 0.08 {
        Some(best.0)
    } else {
        None
    };
    let names = [
        "C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B",
    ];
    let features = Features {
        track_id: id,
        bpm: tempo.map(|t| (t.0 * 10.).round() / 10.),
        bpm_confidence: tempo.map(|t| t.1.clamp(0., 1.)).unwrap_or(0.),
        key: key.map(|k| {
            format!(
                "{} {}",
                names[k % 12],
                if k < 12 { "major" } else { "minor" }
            )
        }),
        key_index: key,
        key_confidence: confidence,
        structure: None,
    };
    (features, consensus)
}
fn select_excerpt_tempo(tempos: &mut [(f32, f32)], count: usize) -> (Option<(f32, f32)>, Option<f32>) {
    tempos.sort_by(|a, b| a.0.total_cmp(&b.0));
    let consensus = tempos
        .get(tempos.len() / 2)
        .copied()
        .filter(|(bpm, _)| {
            tempos.len() == count
                && tempos.iter().all(|(measured, _)| (measured / bpm - 1.).abs() <= 0.03)
        });
    let tempo = consensus.or_else(|| tempos.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)));
    (tempo, consensus.map(|(bpm, _)| bpm))
}
fn correlation(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let ma = a.iter().sum::<f32>() / 12.;
    let mb = b.iter().sum::<f32>() / 12.;
    let numerator = a
        .iter()
        .zip(b)
        .map(|(x, y)| (x - ma) * (y - mb))
        .sum::<f32>();
    let denominator = (a.iter().map(|x| (x - ma).powi(2)).sum::<f32>()
        * b.iter().map(|y| (y - mb).powi(2)).sum::<f32>())
    .sqrt();
    if denominator > 1e-8 {
        numerator / denominator
    } else {
        0.
    }
}
pub fn compatibility(a: Option<&Features>, b: Option<&Features>) -> f32 {
    let (Some(a), Some(b)) = (a, b) else {
        return 2.;
    };
    let tempo = match (a.bpm, b.bpm) {
        (Some(a), Some(b)) => {
            [b / 2., b, b * 2.]
                .iter()
                .map(|v| ((a / v).ln()).abs())
                .fold(f32::INFINITY, f32::min)
                * 6.
        }
        _ => 1.,
    };
    let key = match (a.key_index, b.key_index) {
        (Some(a), Some(b)) => {
            let same = a == b;
            let relative = a < 12 && b == ((a + 9) % 12 + 12) || b < 12 && a == ((b + 9) % 12 + 12);
            let fifth =
                a / 12 == b / 12 && ((a % 12 + 7) % 12 == b % 12 || (b % 12 + 7) % 12 == a % 12);
            if same || relative {
                0.
            } else if fifth {
                0.2
            } else {
                0.7
            }
        }
        _ => 0.5,
    };
    tempo + key
}
#[cfg(test)]
mod tests {
    use super::*;

    fn drum_pulse(bpm: f32, seconds: usize, odd_beat_level: impl Fn(f32) -> f32) -> Vec<f32> {
        let mut wave = vec![0.; RATE * seconds];
        let mut seed = 19_u32;
        for beat in 0.. {
            let time = 0.3 + beat as f32 * 60. / bpm;
            let start = (time * RATE as f32).round() as usize;
            if start + 700 > wave.len() {
                break;
            }
            let level = if beat % 2 == 0 { 1. } else { odd_beat_level(time) };
            for (i, sample) in wave[start..start + 700].iter_mut().enumerate() {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = (seed >> 8) as f32 / 8388608. - 1.;
                let t = i as f32 / RATE as f32;
                let phase = std::f32::consts::TAU * (55. * t + 1.5 * (1. - (-t * 50.).exp()));
                *sample =
                    level * (0.5 * phase.sin() * (-t * 68.).exp() + 0.04 * noise * (-t * 120.).exp());
            }
        }
        wave
    }

    #[test]
    fn silence_stays_unknown() {
        let f = extract(1, &[vec![0.; RATE * 5]]);
        assert!(f.bpm.is_none());
        assert!(f.key.is_none());
    }
    #[test]
    fn excerpt_estimates_slow_fractional_and_accented_fast_beats() {
        for (bpm, seconds, level) in [
            (60., 12, 1.),
            (117.5, 8, 1.),
            (144., 6, 0.65),
            (174., 5, 1.),
        ] {
            let f = extract(1, &[drum_pulse(bpm, seconds, |_| level)]);
            assert!(
                f.bpm.is_some_and(|v| (v - bpm).abs() < 1.5),
                "expected {bpm}: {f:?}"
            );
        }
    }

    #[test]
    fn full_scan_corrects_an_excerpt_at_half_time() {
        let wave = drum_pulse(144., 32, |time| if time < 18. { 0.3 } else { 1. });
        let excerpt = extract(1, &[wave[..RATE * 18].to_vec()]);
        assert!(excerpt.bpm.is_some_and(|v| (v - 72.).abs() < 1.), "{excerpt:?}");

        let measured = analyze_wave(wave, 32);
        assert!(
            measured.bpm.is_some_and(|v| (v - 144.).abs() < 1.),
            "{:?}",
            measured.bpm
        );
        let structure = measured.structure.unwrap();
        assert_eq!(measured.bpm, structure.tempo);
        assert!(structure.beat_confidence >= 0.5);
    }

    #[test]
    fn overlapping_excerpts_cannot_lock_the_full_scan_to_the_intro() {
        let wave = drum_pulse(144., 19, |time| if time < 14. { 0.3 } else { 1. });
        for excerpt in [&wave[..18 * RATE], &wave[RATE..]] {
            let estimate = extract(1, &[excerpt.to_vec()]);
            assert!(
                estimate.bpm.is_some_and(|v| (v - 72.).abs() < 1.),
                "{estimate:?}"
            );
        }

        let measured = analyze_wave(wave, 19);
        assert!(
            measured.bpm.is_some_and(|v| (v - 144.).abs() < 1.),
            "{:?}",
            measured.bpm
        );
        assert_eq!(measured.bpm, measured.structure.unwrap().tempo);
    }

    #[test]
    fn split_rhythmic_passage_still_has_an_excerpt_fallback() {
        let mut wave = vec![0.; RATE * 20];
        wave[7 * RATE..13 * RATE].copy_from_slice(&drum_pulse(120., 6, |_| 1.));

        let measured = analyze_wave(wave, 20);
        assert!(
            measured.bpm.is_some_and(|v| (v - 120.).abs() < 1.),
            "{:?}",
            measured.bpm
        );
        assert!(measured.structure.unwrap().tempo.is_none());
    }

    #[test]
    fn fallback_prefers_stronger_excerpt_when_tempos_disagree() {
        let mut samples = [(90., 0.85), (180., 0.55)];
        assert_eq!(
            select_excerpt_tempo(&mut samples, 2),
            (Some((90., 0.85)), None)
        );
    }

    #[test]
    fn corroborated_slow_beat_beats_quieter_subdivisions() {
        let measured = analyze_wave(drum_pulse(180., 24, |_| 0.45), 24);
        assert!(
            measured.bpm.is_some_and(|v| (v - 90.).abs() < 1.),
            "{:?}",
            measured.bpm
        );
        let structure = measured.structure.unwrap();
        assert_eq!(measured.bpm, structure.tempo);
        assert!(structure.beat_confidence >= 0.5);
    }

    #[test]
    fn exact_and_fractional_eighteen_second_clips_keep_the_slow_pulse() {
        for samples in [18 * RATE, 18 * RATE + 3 * RATE / 5] {
            let mut wave = drum_pulse(180., 19, |_| 0.45);
            wave.truncate(samples);
            let measured = analyze_wave(wave, 18);
            assert!(
                measured.bpm.is_some_and(|v| (v - 90.).abs() < 1.),
                "expected 90 BPM from {samples} samples, got {:?}",
                measured.bpm
            );
            assert_eq!(measured.bpm, measured.structure.unwrap().tempo);
        }
    }

    #[test]
    fn short_excerpt_reads_the_fractional_last_second() {
        let mut wave = drum_pulse(60., 8, |_| 1.);
        wave.truncate(RATE * 39 / 5);
        assert!(extract(1, &[wave[..RATE * 7].to_vec()]).bpm.is_none());

        let measured = analyze_wave(wave, 7);
        assert!(
            measured.bpm.is_some_and(|v| (v - 60.).abs() < 1.),
            "{:?}",
            measured.bpm
        );
        assert!(measured.structure.unwrap().tempo.is_none());
    }

    fn analyze_wave(wave: Vec<f32>, library_duration: i64) -> Features {
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("pulse.wav");
        let db = dir.path().join("cache.db");
        let data_size = (wave.len() * 2) as u32;
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + data_size).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend((RATE as u32).to_le_bytes());
        wav.extend((RATE as u32 * 2).to_le_bytes());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend(data_size.to_le_bytes());
        for sample in wave {
            wav.extend(((sample * i16::MAX as f32) as i16).to_le_bytes());
        }
        std::fs::write(&audio, wav).unwrap();
        let path = audio.to_str().unwrap();

        let worker = Analysis::default();
        worker
            .start(db.clone(), vec![(1, path.into(), library_duration)])
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        while worker.progress().running {
            assert!(std::time::Instant::now() < deadline, "analysis timed out");
            std::thread::sleep(Duration::from_millis(10));
        }
        let status = worker.snapshot();
        assert!(status.errors.is_empty(), "{:?}", status.errors);
        cached_current(&db, 1, path).unwrap()
    }

    #[test]
    fn estimates_tonal_key() {
        let mut wave = vec![0.; RATE * 12];
        let notes = [
            (60., 6.35),
            (62., 3.48),
            (64., 4.38),
            (65., 4.09),
            (67., 5.19),
            (69., 3.66),
            (71., 2.88),
        ];
        for (midi, weight) in notes {
            let frequency = 440_f32 * 2_f32.powf((midi - 69.) / 12.);
            for (i, v) in wave.iter_mut().enumerate() {
                *v += (std::f32::consts::TAU * frequency * i as f32 / RATE as f32).sin() * weight
                    / 40.;
            }
        }
        let f = extract(1, &[wave]);
        assert_eq!(f.key.as_deref(), Some("C major"), "{f:?}");
    }
    #[test]
    fn cancelled_worker_stops_without_persisting_fake_features() {
        let dir = tempfile::tempdir().unwrap();
        let worker = Analysis::default();
        let tracks = (0..1000)
            .map(|id| {
                (
                    id,
                    dir.path()
                        .join("missing.wav")
                        .to_string_lossy()
                        .into_owned(),
                    30,
                )
            })
            .collect();
        worker.start(dir.path().join("cache.db"), tracks).unwrap();
        worker.control("pause").unwrap();
        worker.control("cancel").unwrap();
        for _ in 0..100 {
            if !worker.snapshot().running {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!worker.snapshot().running);
        assert!(worker.snapshot().features.is_empty());
    }
    #[test]fn old_valid_cache_survives_failed_refresh_but_is_not_current(){
        let dir=tempfile::tempdir().unwrap();let db=dir.path().join("cache.db");let file=dir.path().join("corrupt.wav");std::fs::write(&file,b"not audio").unwrap();let f=extract(7,&[]);
        cache(&db).unwrap().execute("INSERT INTO desktop_dsp_v1 VALUES(?,?,?,?)",rusqlite::params![7,identity(&file).unwrap(),"previous-version",serde_json::to_string(&f).unwrap()]).unwrap();
        assert!(cached(&db,7,file.to_str().unwrap()).is_some());assert!(cached_current(&db,7,file.to_str().unwrap()).is_none());
        let inputs=[(7,file.to_str().unwrap())];assert!(cached_many(&db,&inputs)[0].is_some());assert!(cached_many_current(&db,&inputs)[0].is_none());
        let worker=Analysis::default();worker.start(db.clone(),vec![(7,file.to_string_lossy().into_owned(),30)]).unwrap();
        let end=std::time::Instant::now()+Duration::from_secs(3);while worker.snapshot().running{assert!(std::time::Instant::now()<end);std::thread::sleep(Duration::from_millis(10));}
        assert!(!worker.snapshot().errors.is_empty());assert!(cached(&db,7,file.to_str().unwrap()).is_some());assert!(cached_current(&db,7,file.to_str().unwrap()).is_none());
    }
    #[test]
    fn changed_file_invalidates_cache() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("cache.db");
        let file = dir.path().join("x.wav");
        std::fs::write(&file, b"one").unwrap();
        let f = extract(7, &[]);
        cache(&db)
            .unwrap()
            .execute(
                "INSERT INTO desktop_dsp_v1 VALUES(?,?,?,?)",
                rusqlite::params![
                    7,
                    identity(&file).unwrap(),
                    VERSION,
                    serde_json::to_string(&f).unwrap()
                ],
            )
            .unwrap();
        assert!(cached(&db, 7, file.to_str().unwrap()).is_some());
        std::fs::write(&file, b"changed").unwrap();
        assert!(cached(&db, 7, file.to_str().unwrap()).is_none());
    }
    #[test]
    fn harmonic_and_tempo_compatibility() {
        let mut a = extract(1, &[]);
        a.bpm = Some(120.);
        a.key_index = Some(0);
        let mut b = a.clone();
        b.bpm = Some(60.);
        b.key_index = Some(21);
        assert_eq!(compatibility(Some(&a), Some(&b)), 0.);
        b.bpm = Some(89.);
        b.key_index = Some(6);
        assert!(compatibility(Some(&a), Some(&b)) > 1.);
    }
}

#[cfg(test)]
#[test]
fn imports_join_running_analysis_without_replacing_seed_priority() {
    let worker = Analysis::default();
    worker.status.lock().unwrap().running = true;
    worker.prioritize_seed(vec![1]);
    let imported = vec![(2, "imported.flac".into(), 60)];
    let model = Some(("model".into(), "runtime".into(), true));
    worker.analyze_imports("library.db".into(), imported.clone(), model.clone()).unwrap();
    assert_eq!(*worker.requested.lock().unwrap(), imported);
    assert_eq!(*worker.model_setup.lock().unwrap(), model);
    assert_eq!(*worker.seed_priority.lock().unwrap(), vec![1]);
}

#[cfg(test)]
#[test]
fn catch_up_tries_each_file_once_until_sparklist_is_turned_on_again() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("broken.flac");
    std::fs::write(&file, b"not audio").unwrap();
    let db = dir.path().join("library.db");
    let model = || (dir.path().join("model"), dir.path().join("runtime"), true);
    let tracks = || vec![(1, file.to_string_lossy().into_owned(), 60), (2, "missing.flac".into(), 60)];
    let worker = Analysis::default();
    let wait = || {
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while worker.progress().running {
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    assert_eq!(worker.catch_up(db.clone(), tracks(), model()).unwrap(), 1);
    wait();
    assert_eq!(worker.catch_up(db.clone(), tracks(), model()).unwrap(), 0);
    std::fs::write(&file, b"still not audio").unwrap();
    assert_eq!(worker.catch_up(db.clone(), tracks(), model()).unwrap(), 1);
    wait();
    worker.control("cancel").unwrap();
    std::fs::write(&file, b"changed, but the user cancelled").unwrap();
    assert_eq!(worker.catch_up(db.clone(), tracks(), model()).unwrap(), 0);
    worker.allow_automatic();
    assert_eq!(worker.catch_up(db.clone(), tracks(), model()).unwrap(), 1);
    wait();
}

#[cfg(test)]
#[test]
fn stopping_for_sparklist_keeps_automatic_analysis_but_cancel_does_not() {
    let worker = Analysis::default();
    let finish = |worker: &Analysis| worker.finish_batch(&mut worker.status.lock().unwrap());
    worker.stop_batch();
    assert!(worker.auto_allowed());

    worker.status.lock().unwrap().running = true;
    worker.control("pause").unwrap();
    worker.stop_batch();
    assert!(!worker.checkpoint());
    finish(&worker);
    assert!(worker.auto_allowed());

    worker.status.lock().unwrap().running = true;
    worker.stop_batch();
    worker.control("cancel").unwrap();
    finish(&worker);
    assert!(!worker.auto_allowed());

    worker.status.lock().unwrap().running = true;
    worker.allow_automatic();
    assert!(!worker.checkpoint());
    finish(&worker);
    assert!(worker.auto_allowed());
}

#[cfg(test)]
#[test]
fn full_rescan_replaces_dsp_only_after_success_without_rewriting_audio(){
 let dir=tempfile::tempdir().unwrap();let file=dir.path().join("song.flac");let database=dir.path().join("library.sqlite");
 let generated=std::process::Command::new("ffmpeg").args(["-loglevel","error","-f","lavfi","-i","sine=frequency=440:duration=1","-y"]).arg(&file).status().unwrap();assert!(generated.success());
 let bytes=std::fs::read(&file).unwrap();let db=musicos_init::database::Db::open(database.to_str().unwrap()).unwrap();let id=db.insert_track(file.to_str().unwrap(),"Preserved title","Artist","Album",1,bytes.len() as i64,1).unwrap();drop(db);
 let original=Features{track_id:id,bpm:Some(123.),bpm_confidence:1.,key:None,key_index:None,key_confidence:0.,structure:None};
 cache(&database).unwrap().execute("INSERT INTO desktop_dsp_v1 VALUES(?,?,?,?)",rusqlite::params![id,identity(&file).unwrap(),VERSION,serde_json::to_string(&original).unwrap()]).unwrap();
 let worker=Analysis::default();let tracks=vec![(id,file.to_string_lossy().into_owned(),1)];
 let wait=||{let until=std::time::Instant::now()+Duration::from_secs(15);while worker.progress().running&&std::time::Instant::now()<until{std::thread::sleep(Duration::from_millis(20));}assert!(!worker.progress().running);assert!(worker.snapshot().errors.is_empty(),"{:?}",worker.snapshot().errors);};
 worker.rescan(database.clone(),tracks.clone(),None,false).unwrap();wait();assert_eq!(worker.pair_revision(&[id]),0);assert_eq!(cached(&database,id,file.to_str().unwrap()).unwrap().bpm,Some(123.));
 worker.rescan(database.clone(),tracks,None,true).unwrap();wait();assert_eq!(worker.pair_revision(&[id]),1);assert_ne!(cached(&database,id,file.to_str().unwrap()).unwrap().bpm,Some(123.));
 assert_eq!(std::fs::read(file).unwrap(),bytes);assert_eq!(musicos_init::database::Db::open(database.to_str().unwrap()).unwrap().get_track_by_id(id).unwrap().unwrap().title,"Preserved title");
}

#[cfg(test)]mod tempo_display_tests {
 use super::*;
 #[test]fn cached_mix_audio_projects_scalars_and_skips_stale_or_invalid_rows(){
  let root=tempfile::tempdir().unwrap();let db=root.path().join("library.sqlite3");let file=root.path().join("song.wav");std::fs::write(&file,b"fixture").unwrap();let signature=identity(&file).unwrap();let conn=cache(&db).unwrap();
  for (id,identity,result) in [(1,signature.as_str(),r#"{"bpm":120,"bpm_confidence":0.5,"structure":{"energy":0.25,"envelope":[0,1]}}"#),(2,signature.as_str(),r#"{"bpm":80,"bpm_confidence":0.4,"structure":{"energy":0.75}}"#),(3,"stale",r#"{"bpm":120,"bpm_confidence":1}"#),(4,signature.as_str(),"bad json"),(5,signature.as_str(),r#"{"bpm":100}"#)] {
   conn.execute("INSERT INTO desktop_dsp_v1 VALUES(?,?,?,?)",rusqlite::params![id,identity,VERSION,result]).unwrap();
  }
  let path=file.to_str().unwrap();
  assert_eq!(cached_mix_audio(&db,&[(1,path),(2,path),(3,path),(4,path),(5,path),(6,path)]),vec![(1,Some(120.),Some(0.25)),(2,None,Some(0.75)),(5,None,None)]);
  assert!(cached_mix_audio(&db,&[]).is_empty());
 }
 #[test]fn cached_tempos_require_valid_file_identity_and_bounded_bpm(){
  let root=tempfile::tempdir().unwrap();let db=root.path().join("library.sqlite3");let file=root.path().join("song.wav");std::fs::write(&file,b"fixture").unwrap();let signature=identity(&file).unwrap();let conn=cache(&db).unwrap();
  for (id,bpm,signature) in [(1,123.4,signature.as_str()),(2,0.,signature.as_str()),(3,999.,signature.as_str()),(4,120.,"stale")] {conn.execute("INSERT INTO desktop_dsp_v1 VALUES(?,?,?,?)",rusqlite::params![id,signature,"previous-valid-model",serde_json::json!({"bpm":bpm,"structure":{"beats":[0.1,0.6,1.1]}}).to_string()]).unwrap();}
  let path=file.to_str().unwrap();let tempos=cached_tempos(&db,&[(1,path),(2,path),(3,path),(4,path)]).unwrap();assert_eq!(tempos,vec![(1,123.4)]);
 }
}
