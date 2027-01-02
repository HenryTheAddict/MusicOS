//! Per-song edits: stems muted for part of a song, and parts skipped entirely.
//! Muting subtracts the separated stem from the original, so untouched audio stays exact.
use super::{
    ai_stems::progressive::{Block, Cache, PlayableCaches, BLOCK_FRAMES, OVERLAP_FRAMES},
    ai_stems::SAMPLE_RATE,
    dj_audio::RATE,
    stems::Stems,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stem {
    Vocals,
    Instrumental,
    Drums,
    Bass,
    Other,
    Guitar,
    Piano,
}

impl Stem {
    pub const ALL: [Self; 7] = [
        Self::Vocals,
        Self::Instrumental,
        Self::Drums,
        Self::Bass,
        Self::Other,
        Self::Guitar,
        Self::Piano,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Vocals => "vocals",
            Self::Instrumental => "instrumental",
            Self::Drums => "drums",
            Self::Bass => "bass",
            Self::Other => "other",
            Self::Guitar => "guitar",
            Self::Piano => "piano",
        }
    }
}

/// Without a stem, the part is skipped. Times are seconds in the original song.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Edit {
    pub start: f32,
    pub end: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stem: Option<Stem>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    skips: Vec<(f64, f64)>,
    mutes: Vec<Edit>,
}

pub type Plans = Arc<HashMap<i64, Arc<Plan>>>;

impl Plan {
    pub fn new(edits: &[Edit]) -> Self {
        let valid = |edit: &&Edit| {
            edit.start.is_finite() && edit.end.is_finite() && edit.start >= 0. && edit.end > edit.start
        };
        let mut ranges: Vec<_> = edits
            .iter()
            .filter(valid)
            .filter(|edit| edit.stem.is_none())
            .map(|edit| {
                let frame = |seconds: f32| (f64::from(seconds) * f64::from(RATE)).round();
                (frame(edit.start), frame(edit.end))
            })
            .collect();
        ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut skips: Vec<(f64, f64)> = Vec::new();
        for (start, end) in ranges {
            match skips.last_mut() {
                // A sliver between two skips would only be heard as a click.
                Some(last) if start <= last.1 + FADE as f64 * 4. => last.1 = last.1.max(end),
                _ => skips.push((start, end)),
            }
        }
        Self {
            skips,
            mutes: edits.iter().filter(valid).filter(|edit| edit.stem.is_some()).copied().collect(),
        }
    }
    pub fn needs_stems(&self) -> bool {
        !self.mutes.is_empty()
    }
    pub(super) fn skip_at(&self, frame: f64) -> Option<f64> {
        self.skips.iter().find(|(start, end)| (*start..*end).contains(&frame)).map(|skip| skip.1)
    }
    pub(super) fn frames_before_skip(&self, frame: f64) -> usize {
        self.skips
            .iter()
            .find(|(start, _)| *start > frame)
            .map_or(usize::MAX, |(start, _)| (start - frame).ceil() as usize)
    }
}

/// Every level change takes 10 ms, which is short enough to feel immediate without clicking.
pub(super) const FADE: usize = RATE as usize / 100;

/// Applies a song's mutes to audio that is already on its way to the speakers.
pub struct Muter {
    caches: PlayableCaches,
    path: PathBuf,
    cache: Option<Arc<Cache>>,
    levels: [f32; 7],
    ready: f32,
    blocks: Vec<(usize, Block)>,
    block: Option<usize>,
    wait: usize,
}

impl Muter {
    pub fn new(caches: PlayableCaches, path: PathBuf) -> Self {
        Self {
            caches,
            path,
            cache: None,
            levels: [0.; 7],
            ready: 0.,
            blocks: Vec::new(),
            block: None,
            wait: 0,
        }
    }

    fn block(&self, index: usize) -> Option<&Block> {
        self.blocks.iter().find(|(at, _)| *at == index).map(|(_, block)| block)
    }

    fn load(&mut self, index: usize) {
        if let Some(cache) = self.caches.find(&self.path) {
            if !self.cache.as_ref().is_some_and(|old| Arc::ptr_eq(old, &cache)) {
                self.blocks.clear();
                self.cache = Some(cache);
            }
        }
        self.blocks.retain(|(at, _)| *at == index || *at + 1 == index);
        let Some(cache) = &self.cache else { return };
        for wanted in [index.checked_sub(1), Some(index)].into_iter().flatten() {
            if !self.blocks.iter().any(|(at, _)| *at == wanted) {
                if let Some(block) = cache.block(wanted) {
                    self.blocks.push((wanted, block));
                }
            }
        }
    }

    /// One stem at a model frame, blended across chunk edges like normal stem playback.
    fn sample(&self, frame: usize, stem: Stem) -> Option<[f32; 2]> {
        let (index, offset) = (frame / BLOCK_FRAMES, frame % BLOCK_FRAMES);
        let current = self.block(index).and_then(|block| block.sample(offset, stem));
        let previous = (offset < OVERLAP_FRAMES)
            .then(|| self.block(index.checked_sub(1)?)?.sample(BLOCK_FRAMES + offset, stem))
            .flatten();
        match (current, previous) {
            (Some(new), Some(old)) => {
                let weight = 0.5 - 0.5 * (std::f32::consts::PI * offset as f32 / OVERLAP_FRAMES as f32).cos();
                Some(std::array::from_fn(|i| old[i] + (new[i] - old[i]) * weight))
            }
            (new, old) => new.or(old),
        }
    }

    pub fn process(&mut self, plan: &Plan, mode: Stems, frame: f64, mut output: [f32; 2]) -> [f32; 2] {
        if plan.mutes.is_empty() && self.levels == [0.; 7] {
            return output;
        }
        let seconds = frame / f64::from(RATE);
        let mut targets = [0_f32; 7];
        for edit in &plan.mutes {
            if (f64::from(edit.start)..f64::from(edit.end)).contains(&seconds) {
                targets[edit.stem.unwrap() as usize] = 1.;
            }
        }
        let step = 1. / FADE as f32;
        for (level, target) in self.levels.iter_mut().zip(targets) {
            *level += (target - *level).clamp(-step, step);
        }
        if self.levels == [0.; 7] {
            self.block = None;
            self.ready = 0.;
            return output;
        }
        let at = seconds * f64::from(SAMPLE_RATE);
        let model_frame = at as usize;
        let (index, offset) = (model_frame / BLOCK_FRAMES, model_frame % BLOCK_FRAMES);
        self.wait = self.wait.saturating_sub(1);
        let missing = self.block(index).is_none();
        // A late chunk may only join while the edit is silent, so it fades in instead of popping.
        if self.block != Some(index) || missing && self.ready == 0. && self.wait == 0 {
            self.block = Some(index);
            self.load(index);
            self.wait = RATE as usize / 8;
        }
        let remaining = if self.block(index).is_some() {
            usize::MAX
        } else if self.block(index.wrapping_sub(1)).is_some() {
            OVERLAP_FRAMES.saturating_sub(offset)
        } else {
            0
        };
        let goal = if remaining > FADE { 1. } else { 0. };
        self.ready += (goal - self.ready).clamp(-step, step);
        if self.ready == 0. {
            return output;
        }
        let fraction = (at - model_frame as f64) as f32;
        let instrumental = self.levels[Stem::Instrumental as usize];
        for stem in Stem::ALL {
            let audible = match mode {
                Stems::Mix => true,
                Stems::Vocals => stem == Stem::Vocals,
                Stems::Instrumental => stem != Stem::Vocals,
            };
            let mut level = self.levels[stem as usize];
            if !matches!(stem, Stem::Vocals | Stem::Instrumental) {
                // The instrumental already holds these, so they must not come out twice.
                level = (level - instrumental).max(0.);
            }
            if !audible || level == 0. {
                continue;
            }
            let Some(a) = self.sample(model_frame, stem) else { continue };
            let b = self.sample(model_frame + 1, stem).unwrap_or(a);
            for channel in 0..2 {
                output[channel] -= (a[channel] + (b[channel] - a[channel]) * fraction) * level * self.ready;
            }
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::ai_stems::Variant;

    fn edit(start: f32, end: f32, stem: Option<Stem>) -> Edit {
        Edit { start, end, stem }
    }

    #[test]
    fn skips_merge_and_invalid_edits_are_ignored() {
        let plan = Plan::new(&[
            edit(5., 7., None),
            edit(6., 9., None),
            edit(3., 3., None),
            edit(f32::NAN, 4., None),
            edit(1., 2., Some(Stem::Drums)),
        ]);
        let rate = f64::from(RATE);
        assert_eq!(plan.skips, [(5. * rate, 9. * rate)]);
        assert_eq!(plan.skip_at(4.9 * rate), None);
        assert_eq!(plan.skip_at(5. * rate), Some(9. * rate));
        assert_eq!(plan.skip_at(9. * rate), None);
        assert_eq!(plan.frames_before_skip(4. * rate), RATE as usize);
        assert!(plan.needs_stems());
        assert!(!Plan::new(&[edit(5., 7., None)]).needs_stems());
    }

    #[test]
    fn muting_removes_only_the_chosen_stem_and_leaves_the_rest_exact() {
        let root = tempfile::tempdir().unwrap();
        let song = root.path().join("song");
        std::fs::write(&song, b"audio").unwrap();
        let cache = Arc::new(Cache::open(root.path(), &song, Variant::Htdemucs, || true).unwrap());
        // vocals .1, drums .2, bass .05, other .15
        for block in 0..2 {
            cache
                .store_for_test(block, BLOCK_FRAMES + OVERLAP_FRAMES, [0.1, 0.4], &[0.2, 0.05])
                .unwrap();
        }
        let caches = PlayableCaches::default();
        let plan = Plan::new(&[edit(1., 8., Some(Stem::Drums)), edit(3., 4., Some(Stem::Instrumental)), edit(5., 7., Some(Stem::Other))]);
        let mut muter = Muter::new(caches.clone(), song.clone());
        let original = [0.5; 2];
        // Without separated audio the song plays unchanged.
        assert_eq!(muter.process(&plan, Stems::Mix, 2. * f64::from(RATE), original), original);
        caches.replace(Arc::new([cache]));
        let mut muter = Muter::new(caches, song);
        let output: Vec<_> = (0..9 * RATE as usize)
            .map(|frame| muter.process(&plan, Stems::Mix, frame as f64, original)[0])
            .collect();
        let at = |seconds: f32| output[(seconds * RATE as f32) as usize];
        assert!(output[..RATE as usize].iter().all(|sample| *sample == 0.5));
        assert!((at(2.) - 0.3).abs() < 0.001);
        assert!((at(3.5) - 0.1).abs() < 0.001);
        assert!((at(6.05) - 0.15).abs() < 0.001);
        assert_eq!(at(8.5), 0.5);
        assert!(output.windows(2).all(|pair| (pair[0] - pair[1]).abs() < 0.002));
    }
}
