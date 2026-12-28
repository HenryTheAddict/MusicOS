//! The mergeable part of a shared library: favorites, song details, lyrics, playlists and smart
//! playlists.
//!
//! Every value carries the time it was last changed. Merging keeps the newest one, and equal times
//! fall back to comparing the values, so devices that have seen the same changes always agree no
//! matter which order the changes arrived in. A removal is a change like any other, which is what
//! lets an unfavorite or a removed playlist song reach the other devices.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The time given to state that existed before syncing began. Any real edit is newer.
pub const FIRST: i64 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamped<T> {
    pub v: T,
    pub at: i64,
}
impl<T: Ord + Clone> Stamped<T> {
    pub fn new(v: T, at: i64) -> Self {
        Self { v, at }
    }
    fn merge(&mut self, other: &Self) {
        if (other.at, &other.v) > (self.at, &self.v) {
            *self = other.clone();
        }
    }
    /// Records a local edit. It always supersedes what this device had already seen, even when
    /// another device's clock runs ahead.
    fn edit(&mut self, v: T, now: i64) {
        if self.v != v {
            *self = Self::new(v, now.max(self.at + 1));
        }
    }
}
fn merge_map<T: Ord + Clone>(into: &mut BTreeMap<String, Stamped<T>>, from: &BTreeMap<String, Stamped<T>>) {
    for (key, value) in from {
        into.entry(key.clone()).and_modify(|old| old.merge(value)).or_insert_with(|| value.clone());
    }
}

/// Song details the listener edited by hand. Values from tags or online providers are not included.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(default)]
pub struct Tags {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_number: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc_number: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
}

/// Lyrics the listener chose or edited, stored beside the songs by hash.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LyricsRef {
    pub sha256: String,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CoverRef {
    pub choice: Option<String>,
    /// Set for a custom picture.
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistRecord {
    pub name: Stamped<String>,
    pub description: Stamped<String>,
    pub cover: Stamped<CoverRef>,
    pub order: Stamped<Vec<String>>,
    pub songs: BTreeMap<String, Stamped<bool>>,
    pub deleted: Stamped<bool>,
}
impl PlaylistRecord {
    fn merge(&mut self, other: &Self) {
        self.name.merge(&other.name);
        self.description.merge(&other.description);
        self.cover.merge(&other.cover);
        self.order.merge(&other.order);
        merge_map(&mut self.songs, &other.songs);
        self.deleted.merge(&other.deleted);
    }
    /// A playlist edited after another device deleted it is kept.
    pub fn live(&self) -> bool {
        let edited = [self.name.at, self.description.at, self.cover.at, self.order.at]
            .into_iter()
            .chain(self.songs.values().map(|s| s.at))
            .max()
            .unwrap_or(0);
        !self.deleted.v || edited > self.deleted.at
    }
    /// The songs in playing order. Songs added on two devices at once are all kept: the newest
    /// arrangement comes first, then the rest in the order they were added.
    pub fn order(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let present = |id: &String| self.songs.get(id).is_some_and(|s| s.v);
        let mut out: Vec<String> =
            self.order.v.iter().filter(|id| present(id) && seen.insert((*id).clone())).cloned().collect();
        let mut rest: Vec<_> = self.songs.iter().filter(|(id, s)| s.v && !seen.contains(*id)).collect();
        rest.sort_by(|a, b| (a.1.at, a.0).cmp(&(b.1.at, b.0)));
        out.extend(rest.into_iter().map(|(id, _)| id.clone()));
        out
    }
}

/// A sparklist. `settings` is how it was made, as JSON, with songs named by shared identity.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(default)]
pub struct Mix {
    pub name: String,
    pub description: String,
    pub cover: String,
    pub songs: Vec<String>,
    pub settings: String,
    pub version: String,
    pub updated_at: i64,
}
impl Mix {
    fn rekey(&self, ledger: &Ledger) -> Self {
        let mut mix = self.clone();
        let mut seen = BTreeSet::new();
        mix.songs = self.songs.iter().map(|id| ledger.resolve(id)).filter(|id| seen.insert(id.clone())).collect();
        for old in ledger.aliases.keys().filter(|old| self.settings.contains(&format!("\"{old}\""))) {
            mix.settings = mix.settings.replace(&format!("\"{old}\""), &format!("\"{}\"", ledger.resolve(old)));
        }
        mix
    }
}

/// What every device publishes and merges.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ledger {
    pub favorites: BTreeMap<String, Stamped<bool>>,
    pub tags: BTreeMap<String, Stamped<Tags>>,
    pub lyrics: BTreeMap<String, Stamped<Option<LyricsRef>>>,
    pub playlists: BTreeMap<String, PlaylistRecord>,
    /// Smart playlist rules as JSON. `None` marks a deleted one.
    pub smart: BTreeMap<String, Stamped<Option<String>>>,
    /// Song details found online. An edit made by hand always takes their place.
    pub found: BTreeMap<String, Stamped<Tags>>,
    /// The cover chosen for a song, by hash. Empty once the choice is undone.
    pub art: BTreeMap<String, Stamped<String>>,
    /// Sparklists. `None` marks a deleted one.
    pub mixes: BTreeMap<String, Stamped<Option<Mix>>>,
    /// Identities found to be the same song or playlist, each pointing at a smaller one.
    pub aliases: BTreeMap<String, String>,
}

/// This device's library at one moment, keyed the same way as the ledger.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    /// Every song here, with its favorite state.
    pub favorites: BTreeMap<String, bool>,
    /// Hand-edited details and when they were edited.
    pub tags: BTreeMap<String, (Tags, i64)>,
    pub lyrics: BTreeMap<String, LyricsRef>,
    pub playlists: BTreeMap<String, PlaylistView>,
    pub smart: BTreeMap<String, String>,
    pub found: BTreeMap<String, (Tags, i64)>,
    pub art: BTreeMap<String, (String, i64)>,
    pub mixes: BTreeMap<String, Mix>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistView {
    pub name: String,
    pub description: String,
    pub cover: CoverRef,
    pub songs: Vec<String>,
}

/// Deletions are only shared when the app recorded one, so a reset or damaged database is
/// refilled from the other devices instead of emptying them.
#[derive(Clone, Debug, Default)]
pub struct Deleted {
    pub playlists: BTreeSet<String>,
    pub smart: BTreeSet<String>,
    pub mixes: BTreeSet<String>,
}

/// Notes details that carry the time they were edited, and those that were undone since `seen`.
fn observe_details<T: Ord + Clone + Default>(
    ledger: &mut BTreeMap<String, Stamped<T>>,
    seen: &BTreeMap<String, (T, i64)>,
    now_view: &BTreeMap<String, (T, i64)>,
    undone: impl Fn(&String) -> bool,
    now: i64,
) {
    for (id, (value, edited)) in now_view {
        match (seen.get(id), ledger.get_mut(id)) {
            (Some((before, _)), _) if before == value => {}
            (Some(_), Some(entry)) => entry.edit(value.clone(), now),
            (_, entry) => {
                let own = Stamped::new(value.clone(), (*edited).max(FIRST));
                match entry {
                    Some(entry) => entry.merge(&own),
                    None => {
                        ledger.insert(id.clone(), own);
                    }
                }
            }
        }
    }
    for id in seen.keys().filter(|id| !now_view.contains_key(*id) && undone(id)) {
        if let Some(entry) = ledger.get_mut(id) {
            entry.edit(T::default(), now);
        }
    }
}

impl Ledger {
    pub fn resolve(&self, id: &str) -> String {
        let mut id = id;
        while let Some(next) = self.aliases.get(id) {
            id = next;
        }
        id.to_owned()
    }
    /// Records that two identities are the same thing. The smaller one always wins, so every
    /// device settles on the same identity and links can never form a loop.
    pub fn link(&mut self, a: &str, b: &str) {
        let (a, b) = (self.resolve(a), self.resolve(b));
        if a != b {
            let (keep, retire) = if a < b { (a, b) } else { (b, a) };
            self.aliases.insert(retire, keep);
        }
    }
    /// Moves every record to its current identity.
    pub fn canonical(&mut self) {
        if self.aliases.is_empty() {
            return;
        }
        let old = std::mem::take(self);
        self.aliases = old.aliases.keys().map(|id| (id.clone(), old.resolve(id))).collect();
        fn rekey<T: Ord + Clone>(old: &Ledger, map: &BTreeMap<String, Stamped<T>>) -> BTreeMap<String, Stamped<T>> {
            let mut out = BTreeMap::<String, Stamped<T>>::new();
            for (id, value) in map {
                out.entry(old.resolve(id)).and_modify(|v| v.merge(value)).or_insert_with(|| value.clone());
            }
            out
        }
        self.favorites = rekey(&old, &old.favorites);
        self.tags = rekey(&old, &old.tags);
        self.lyrics = rekey(&old, &old.lyrics);
        self.smart = rekey(&old, &old.smart);
        self.found = rekey(&old, &old.found);
        self.art = rekey(&old, &old.art);
        self.mixes = rekey(&old, &old.mixes);
        for mix in self.mixes.values_mut().filter_map(|entry| entry.v.as_mut()) {
            *mix = mix.rekey(&old);
        }
        for (id, record) in &old.playlists {
            let mut record = record.clone();
            record.songs = rekey(&old, &record.songs);
            let mut seen = BTreeSet::new();
            record.order.v = record.order.v.iter().map(|id| old.resolve(id)).filter(|id| seen.insert(id.clone())).collect();
            self.playlists.entry(old.resolve(id)).and_modify(|r| r.merge(&record)).or_insert(record);
        }
    }
    /// Playlist names are unique in musicOS, so live playlists sharing a name are one playlist.
    /// Smart playlists with exactly the same rules are one too, so built-in ones do not double.
    fn join_names(&mut self) {
        let mut names = BTreeMap::<String, String>::new();
        let mut same = vec![];
        for (id, record) in self.playlists.iter().filter(|(_, r)| r.live()) {
            match names.get(&record.name.v) {
                Some(first) => same.push((first.clone(), id.clone())),
                None => {
                    names.insert(record.name.v.clone(), id.clone());
                }
            }
        }
        let mut rules = BTreeMap::<&String, &String>::new();
        for (id, entry) in &self.smart {
            if let Some(value) = &entry.v {
                match rules.get(value) {
                    Some(first) => same.push(((*first).clone(), id.clone())),
                    None => {
                        rules.insert(value, id);
                    }
                }
            }
        }
        for (a, b) in &same {
            self.link(a, b);
        }
        if !same.is_empty() {
            self.canonical();
        }
    }
    pub fn merge(&mut self, other: &Ledger) {
        for (from, to) in &other.aliases {
            self.link(from, to);
        }
        merge_map(&mut self.favorites, &other.favorites);
        merge_map(&mut self.tags, &other.tags);
        merge_map(&mut self.lyrics, &other.lyrics);
        merge_map(&mut self.smart, &other.smart);
        merge_map(&mut self.found, &other.found);
        merge_map(&mut self.art, &other.art);
        merge_map(&mut self.mixes, &other.mixes);
        for (id, record) in &other.playlists {
            self.playlists.entry(id.clone()).and_modify(|r| r.merge(record)).or_insert_with(|| record.clone());
        }
        self.canonical();
        self.join_names();
    }
    /// Notes what changed on this device since `seen`, the library as the last sync left it.
    pub fn observe(&mut self, seen: &View, now_view: &View, deleted: &Deleted, now: i64) {
        for (id, value) in &now_view.favorites {
            match seen.favorites.get(id) {
                Some(before) if before == value => {}
                Some(_) => match self.favorites.get_mut(id) {
                    Some(entry) => entry.edit(*value, now),
                    None => {
                        self.favorites.insert(id.clone(), Stamped::new(*value, now));
                    }
                },
                // A song new to this device: only a favorite says anything.
                None if *value => {
                    self.favorites.entry(id.clone()).or_insert(Stamped::new(true, FIRST));
                }
                None => {}
            }
        }
        // Undoing an edit clears it on the other devices too.
        let here = |id: &String| now_view.favorites.contains_key(id);
        observe_details(&mut self.tags, &seen.tags, &now_view.tags, here, now);
        observe_details(&mut self.art, &seen.art, &now_view.art, here, now);
        // Found details also disappear when the song is edited by hand, which undoes nothing.
        observe_details(&mut self.found, &seen.found, &now_view.found, |_| false, now);
        for (id, lyrics) in &now_view.lyrics {
            if seen.lyrics.get(id) == Some(lyrics) {
                continue;
            }
            let at = if seen.favorites.contains_key(id) { now } else { FIRST };
            match self.lyrics.get_mut(id) {
                Some(entry) if at == now => entry.edit(Some(lyrics.clone()), now),
                Some(entry) => entry.merge(&Stamped::new(Some(lyrics.clone()), FIRST)),
                None => {
                    self.lyrics.insert(id.clone(), Stamped::new(Some(lyrics.clone()), at));
                }
            }
        }
        for id in seen.lyrics.keys().filter(|id| now_view.favorites.contains_key(*id) && !now_view.lyrics.contains_key(*id)) {
            if let Some(entry) = self.lyrics.get_mut(id) {
                entry.edit(None, now);
            }
        }
        for (id, list) in &now_view.playlists {
            let Some(before) = seen.playlists.get(id) else {
                let own = PlaylistRecord {
                    name: Stamped::new(list.name.clone(), FIRST),
                    description: Stamped::new(list.description.clone(), if list.description.is_empty() { 0 } else { FIRST }),
                    cover: Stamped::new(list.cover.clone(), FIRST),
                    order: Stamped::new(list.songs.clone(), FIRST),
                    songs: list.songs.iter().map(|s| (s.clone(), Stamped::new(true, FIRST))).collect(),
                    deleted: Stamped::default(),
                };
                self.playlists.entry(id.clone()).and_modify(|r| r.merge(&own)).or_insert(own);
                continue;
            };
            if before == list {
                continue;
            }
            let entry = self.playlists.entry(id.clone()).or_default();
            if before.name != list.name {
                entry.name.edit(list.name.clone(), now);
            }
            if before.description != list.description {
                entry.description.edit(list.description.clone(), now);
            }
            if before.cover != list.cover {
                entry.cover.edit(list.cover.clone(), now);
            }
            if before.songs == list.songs {
                continue;
            }
            let (was, is): (BTreeSet<_>, BTreeSet<_>) = (before.songs.iter().collect(), list.songs.iter().collect());
            for song in list.songs.iter().filter(|s| !was.contains(s)) {
                entry.songs.entry(song.clone()).and_modify(|s| s.edit(true, now)).or_insert(Stamped::new(true, now));
            }
            // A song that left the whole library was not taken out of the playlist.
            for song in before.songs.iter().filter(|s| !is.contains(s) && now_view.favorites.contains_key(*s)) {
                entry.songs.entry(song.clone()).and_modify(|s| s.edit(false, now)).or_insert(Stamped::new(false, now));
            }
            let kept = |list: &[String], other: &BTreeSet<&String>| -> Vec<String> {
                list.iter().filter(|s| other.contains(s)).cloned().collect()
            };
            if list.songs.iter().any(|s| !was.contains(s)) || kept(&before.songs, &is) != kept(&list.songs, &was) {
                entry.order.edit(arrange(&entry.order(), &list.songs), now);
            }
        }
        for id in seen.playlists.keys().filter(|id| !now_view.playlists.contains_key(*id) && deleted.playlists.contains(*id)) {
            if let Some(entry) = self.playlists.get_mut(id).filter(|r| r.live()) {
                let newest = entry.songs.values().map(|s| s.at).chain([entry.name.at, entry.order.at, entry.cover.at, entry.description.at]).max().unwrap_or(0);
                entry.deleted = Stamped::new(true, now.max(newest + 1).max(entry.deleted.at + 1));
            }
        }
        for (id, rules) in &now_view.smart {
            match (seen.smart.get(id), self.smart.get_mut(id)) {
                (Some(before), _) if before == rules => {}
                (Some(_), Some(entry)) => entry.edit(Some(rules.clone()), now),
                (_, Some(entry)) => entry.merge(&Stamped::new(Some(rules.clone()), FIRST)),
                (_, None) => {
                    self.smart.insert(id.clone(), Stamped::new(Some(rules.clone()), FIRST));
                }
            }
        }
        for id in seen.smart.keys().filter(|id| !now_view.smart.contains_key(*id) && deleted.smart.contains(*id)) {
            if let Some(entry) = self.smart.get_mut(id) {
                entry.edit(None, now);
            }
        }
        for (id, mix) in &now_view.mixes {
            let before = seen.mixes.get(id);
            if before == Some(mix) {
                continue;
            }
            let Some(entry) = self.mixes.get_mut(id) else {
                self.mixes.insert(id.clone(), Stamped::new(Some(mix.clone()), if before.is_some() { now } else { FIRST }));
                continue;
            };
            let Some(before) = before else {
                entry.merge(&Stamped::new(Some(mix.clone()), FIRST));
                continue;
            };
            let mut mix = mix.clone();
            if let Some(shared) = &entry.v {
                // Songs this device does not have yet keep their place.
                let full: Vec<_> = shared.songs.iter().filter(|s| mix.songs.contains(s) || !before.songs.contains(s)).cloned().collect();
                mix.songs = arrange(&full, &mix.songs);
            }
            entry.edit(Some(mix), now);
        }
        for id in seen.mixes.keys().filter(|id| !now_view.mixes.contains_key(*id) && deleted.mixes.contains(*id)) {
            if let Some(entry) = self.mixes.get_mut(id) {
                entry.edit(None, now);
            }
        }
        self.join_names();
    }
}

/// Applies this device's arrangement while leaving songs it does not have after the same neighbor.
fn arrange(full: &[String], local: &[String]) -> Vec<String> {
    let here: BTreeSet<_> = local.iter().collect();
    let mut after = BTreeMap::<Option<&String>, Vec<&String>>::new();
    let mut anchor = None;
    for id in full {
        if here.contains(id) {
            anchor = Some(id);
        } else {
            after.entry(anchor).or_default().push(id);
        }
    }
    let mut out: Vec<String> = after.get(&None).into_iter().flatten().map(|id| (*id).clone()).collect();
    for id in local {
        out.push(id.clone());
        out.extend(after.get(&Some(id)).into_iter().flatten().map(|id| (*id).clone()));
    }
    out
}

impl View {
    /// Re-keys the view after identities were linked.
    pub fn canonical(self, ledger: &Ledger) -> Self {
        if ledger.aliases.is_empty() {
            return self;
        }
        let key = |id: String| ledger.resolve(&id);
        let mut favorites = BTreeMap::new();
        for (id, value) in self.favorites {
            *favorites.entry(key(id)).or_insert(false) |= value;
        }
        let mut playlists = BTreeMap::<String, PlaylistView>::new();
        for (id, mut list) in self.playlists {
            let mut seen = BTreeSet::new();
            list.songs = list.songs.into_iter().map(key).filter(|id| seen.insert(id.clone())).collect();
            playlists.entry(key(id)).or_insert(list);
        }
        Self {
            favorites,
            tags: self.tags.into_iter().map(|(id, v)| (key(id), v)).collect(),
            lyrics: self.lyrics.into_iter().map(|(id, v)| (key(id), v)).collect(),
            playlists,
            smart: self.smart.into_iter().map(|(id, v)| (key(id), v)).collect(),
            found: self.found.into_iter().map(|(id, v)| (key(id), v)).collect(),
            art: self.art.into_iter().map(|(id, v)| (key(id), v)).collect(),
            mixes: self.mixes.iter().map(|(id, mix)| (key(id.clone()), mix.rekey(ledger))).collect(),
        }
    }
}

/// One playlist as an iPhone, or a computer on an older version, published it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerPlaylist {
    pub name: String,
    pub songs: Vec<String>,
}
/// The last index applied from a device that does not publish a ledger.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PeerView {
    pub favorites: BTreeMap<String, bool>,
    pub playlists: BTreeMap<String, PeerPlaylist>,
}

impl PeerView {
    pub fn canonical(self, ledger: &Ledger) -> Self {
        let mut favorites = BTreeMap::new();
        for (id, value) in self.favorites {
            *favorites.entry(ledger.resolve(&id)).or_insert(false) |= value;
        }
        let mut playlists = self.playlists;
        for list in playlists.values_mut() {
            let mut seen = BTreeSet::new();
            list.songs = std::mem::take(&mut list.songs).into_iter().map(|id| ledger.resolve(&id)).filter(|id| seen.insert(id.clone())).collect();
        }
        Self { favorites, playlists }
    }
}

/// Works out what such a device changed by comparing its index with the previous one. State seen
/// for the first time only fills gaps, so a phone holding an old copy cannot undo newer edits.
pub fn peer_changes(ledger: &Ledger, device: &str, before: Option<&PeerView>, after: &PeerView, at: i64) -> Ledger {
    let empty = PeerView::default();
    let old = before.unwrap_or(&empty);
    let mut out = Ledger::default();
    for (id, value) in &after.favorites {
        match old.favorites.get(id) {
            Some(was) if was != value => {
                out.favorites.insert(id.clone(), Stamped::new(*value, at));
            }
            None if *value => {
                out.favorites.insert(id.clone(), Stamped::new(true, FIRST));
            }
            _ => {}
        }
    }
    let known = |name: &str| ledger.playlists.iter().find(|(_, r)| r.live() && r.name.v == name).map(|(id, _)| id.clone());
    for (id, list) in &after.playlists {
        let previous = old.playlists.get(id);
        if previous == Some(list) {
            continue;
        }
        let key = previous
            .and_then(|p| known(&p.name))
            .or_else(|| known(&list.name))
            .unwrap_or_else(|| format!("peer/{device}/{id}"));
        let entry = out.playlists.entry(key.clone()).or_default();
        let Some(previous) = previous else {
            if !ledger.playlists.contains_key(&key) {
                entry.name = Stamped::new(list.name.clone(), FIRST);
                entry.order = Stamped::new(list.songs.clone(), FIRST);
            }
            for song in &list.songs {
                entry.songs.entry(song.clone()).or_insert(Stamped::new(true, FIRST));
            }
            continue;
        };
        if previous.name != list.name {
            entry.name = Stamped::new(list.name.clone(), at);
        }
        let (was, is): (BTreeSet<_>, BTreeSet<_>) = (previous.songs.iter().collect(), list.songs.iter().collect());
        for song in is.difference(&was) {
            entry.songs.insert((*song).clone(), Stamped::new(true, at));
        }
        for song in was.difference(&is).filter(|s| after.favorites.contains_key(**s)) {
            entry.songs.insert((*song).clone(), Stamped::new(false, at));
        }
        if previous.songs != list.songs {
            let full = ledger.playlists.get(&key).map(PlaylistRecord::order).unwrap_or_default();
            entry.order = Stamped::new(arrange(&full, &list.songs), at);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device that can edit, publish and apply without a database.
    #[derive(Clone, Default)]
    struct Device {
        ledger: Ledger,
        seen: View,
        view: View,
        deleted: Deleted,
    }
    impl Device {
        fn with(songs: &[&str]) -> Self {
            let mut d = Self::default();
            d.view.favorites = songs.iter().map(|s| (s.to_string(), false)).collect();
            d
        }
        fn playlist(&mut self, id: &str, name: &str, songs: &[&str]) {
            self.view.playlists.insert(
                id.into(),
                PlaylistView { name: name.into(), songs: songs.iter().map(|s| s.to_string()).collect(), ..Default::default() },
            );
        }
        fn sync(&mut self, now: i64, others: &[&Ledger]) {
            self.ledger.observe(&self.seen, &self.view, &self.deleted, now);
            for other in others {
                self.ledger.merge(other);
            }
            self.view = std::mem::take(&mut self.view).canonical(&self.ledger);
            for (id, value) in &mut self.view.favorites {
                *value = self.ledger.favorites.get(id).is_some_and(|f| f.v);
            }
            let here = self.view.favorites.clone();
            self.view.playlists = self
                .ledger
                .playlists
                .iter()
                .filter(|(_, r)| r.live())
                .map(|(id, r)| {
                    let songs = r.order().into_iter().filter(|s| here.contains_key(s)).collect();
                    (id.clone(), PlaylistView { name: r.name.v.clone(), description: r.description.v.clone(), cover: r.cover.v.clone(), songs })
                })
                .collect();
            self.seen = self.view.clone();
        }
        fn songs(&self, name: &str) -> Vec<String> {
            self.view.playlists.values().find(|p| p.name == name).map(|p| p.songs.clone()).unwrap_or_default()
        }
        fn only(&mut self) -> &mut PlaylistView {
            self.view.playlists.values_mut().next().unwrap()
        }
    }
    fn settle(a: &mut Device, b: &mut Device, now: i64) {
        for step in 0..3 {
            let (la, lb) = (a.ledger.clone(), b.ledger.clone());
            a.sync(now + step * 2, &[&lb]);
            b.sync(now + step * 2 + 1, &[&la]);
        }
        assert_eq!(a.ledger, b.ledger, "devices settle on one state");
    }

    #[test]
    fn first_sync_keeps_everything_from_both_devices() {
        let (mut a, mut b) = (Device::with(&["1", "2", "3"]), Device::with(&["1", "2", "3"]));
        a.view.favorites.insert("1".into(), true);
        b.view.favorites.insert("2".into(), true);
        a.playlist("pa", "Night", &["1", "2"]);
        b.playlist("pb", "Night", &["3"]);
        b.playlist("pc", "Run", &["1"]);
        settle(&mut a, &mut b, 100);
        assert!(a.view.favorites["1"] && a.view.favorites["2"] && b.view.favorites["1"]);
        assert_eq!(a.view.playlists.len(), 2, "one playlist per name");
        assert_eq!(a.songs("Night"), b.songs("Night"));
        assert_eq!(a.songs("Night").len(), 3);
        assert_eq!(a.songs("Run"), ["1"]);
    }

    #[test]
    fn removals_renames_reorders_and_deletions_reach_the_other_device() {
        let (mut a, mut b) = (Device::with(&["1", "2", "3"]), Device::with(&["1", "2", "3"]));
        a.view.favorites.insert("1".into(), true);
        a.playlist("p", "Night", &["1", "2", "3"]);
        settle(&mut a, &mut b, 100);
        b.view.favorites.insert("1".into(), false);
        b.only().songs = vec!["3".into(), "1".into()];
        b.only().name = "Late".into();
        settle(&mut a, &mut b, 200);
        assert!(!a.view.favorites["1"]);
        assert_eq!(a.songs("Late"), ["3", "1"]);
        assert_eq!(a.view.playlists.len(), 1);
        a.view.playlists.clear();
        a.deleted.playlists.insert("p".into());
        settle(&mut a, &mut b, 300);
        assert!(b.view.playlists.is_empty());
    }

    #[test]
    fn simultaneous_edits_combine_and_an_edit_beats_an_older_deletion() {
        let (mut a, mut b) = (Device::with(&["1", "2", "3", "4"]), Device::with(&["1", "2", "3", "4"]));
        a.playlist("p", "Night", &["1", "2"]);
        settle(&mut a, &mut b, 100);
        a.only().songs.push("3".into());
        b.only().songs = vec!["2".into(), "4".into()];
        settle(&mut a, &mut b, 200);
        let mut songs = a.songs("Night");
        songs.sort();
        assert_eq!(songs, ["2", "3", "4"], "both additions stay and the removal holds");
        a.view.playlists.clear();
        a.deleted.playlists.insert("p".into());
        a.sync(300, &[]);
        b.only().songs.push("1".into());
        settle(&mut a, &mut b, 400);
        assert!(a.songs("Night").contains(&"1".to_string()), "a later edit keeps the playlist");
    }

    #[test]
    fn a_reset_library_is_refilled_and_a_missing_song_is_not_a_removal() {
        let (mut a, mut b) = (Device::with(&["1", "2"]), Device::with(&["1", "2"]));
        a.playlist("p", "Night", &["1", "2"]);
        settle(&mut a, &mut b, 100);
        b.view.playlists.clear();
        settle(&mut a, &mut b, 200);
        assert_eq!(b.songs("Night"), ["1", "2"], "nothing recorded a deletion");
        b.view.favorites.remove("2");
        b.only().songs = vec!["1".into()];
        settle(&mut a, &mut b, 300);
        assert_eq!(a.songs("Night"), ["1", "2"]);
        b.only().songs = vec![];
        settle(&mut a, &mut b, 400);
        assert_eq!(a.songs("Night"), ["2"]);
    }

    #[test]
    fn merge_order_does_not_matter_and_repeats_change_nothing() {
        let mut devices = [Device::with(&["1", "2", "3"]), Device::with(&["1", "2", "3"]), Device::with(&["1", "2", "3"])];
        for (i, d) in devices.iter_mut().enumerate() {
            d.playlist(&format!("p{i}"), "Night", &[["1", "2", "3"][i]]);
            d.sync(10, &[]);
            d.only().songs.push(["2", "3", "1"][i].into());
            d.view.favorites.insert("1".into(), i % 2 == 0);
            d.sync(20, &[]);
        }
        let [a, b, c] = devices.map(|d| d.ledger);
        let mut left = a.clone();
        left.merge(&b);
        left.merge(&c);
        let mut right = c.clone();
        right.merge(&a);
        right.merge(&b);
        assert_eq!(left, right);
        let again = left.clone();
        left.merge(&b);
        left.merge(&again);
        assert_eq!(left, again);
        assert_eq!(serde_json::from_str::<Ledger>(&serde_json::to_string(&left).unwrap()).unwrap(), left);
    }

    #[test]
    fn a_clock_running_ahead_cannot_block_later_edits() {
        let (mut a, mut b) = (Device::with(&["1"]), Device::with(&["1"]));
        settle(&mut a, &mut b, 100);
        a.view.favorites.insert("1".into(), true);
        a.sync(9_000_000, &[]);
        b.sync(200, &[&a.ledger.clone()]);
        b.view.favorites.insert("1".into(), false);
        settle(&mut a, &mut b, 300);
        assert!(!a.view.favorites["1"]);
    }

    #[test]
    fn an_iphone_with_an_old_copy_adds_changes_without_undoing_newer_ones() {
        let mut mac = Device::with(&["1", "2", "3"]);
        mac.view.favorites.insert("1".into(), true);
        mac.playlist("p", "Night", &["1", "2"]);
        mac.sync(100, &[]);
        mac.view.favorites.insert("1".into(), false);
        mac.only().songs = vec!["2".into()];
        mac.sync(200, &[]);
        let list = |songs: &[&str]| PeerPlaylist { name: "Night".into(), songs: songs.iter().map(|s| s.to_string()).collect() };
        let mut phone = PeerView::default();
        phone.favorites = [("1".to_string(), true), ("2".to_string(), false), ("3".to_string(), false)].into();
        phone.playlists.insert("x".into(), list(&["1", "2"]));
        let first = peer_changes(&mac.ledger, "phone", None, &phone, 300);
        mac.sync(301, &[&first]);
        assert!(!mac.view.favorites["1"], "a stale favorite does not return");
        assert_eq!(mac.songs("Night"), ["2"], "a stale playlist song does not return");
        let before = phone.clone();
        phone.favorites.insert("2".into(), true);
        phone.playlists.insert("x".into(), list(&["1", "2", "3"]));
        let second = peer_changes(&mac.ledger, "phone", Some(&before), &phone, 400);
        mac.sync(401, &[&second]);
        assert!(mac.view.favorites["2"]);
        assert_eq!(mac.songs("Night"), ["2", "3"]);
    }

    #[test]
    fn edited_details_and_lyrics_follow_the_newest_edit_and_clear_when_undone() {
        let (mut a, mut b) = (Device::with(&["1"]), Device::with(&["1"]));
        let tags = |t: &str| Tags { title: Some(t.into()), ..Default::default() };
        a.view.tags.insert("1".into(), (tags("Old"), 50));
        b.view.tags.insert("1".into(), (tags("New"), 60));
        a.sync(100, &[]);
        b.sync(101, &[&a.ledger.clone()]);
        assert_eq!(b.ledger.tags["1"].v, tags("New"));
        b.view.tags.clear();
        b.sync(200, &[]);
        assert_eq!(b.ledger.tags["1"].v, Tags::default());
        a.ledger.merge(&b.ledger);
        assert_eq!(a.ledger.tags["1"].v, Tags::default());
    }
}
