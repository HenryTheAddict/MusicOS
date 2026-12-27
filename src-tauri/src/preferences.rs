use musicos_desktop::storage::{atomic_write_json, desktop_data_dir};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(default)]
pub struct LibraryFilters {pub sort:String,pub genre:String,pub quality:String,pub favorites:bool,pub availability:String,pub separate_singles:bool}
impl Default for LibraryFilters {fn default()->Self{Self{sort:"recent".into(),genre:String::new(),quality:"all".into(),favorites:false,availability:"all".into(),separate_singles:false}}}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(default)]
pub struct Appearance {pub mode:String,pub source:String,pub accent:String,pub saturation:u16,pub tint:u16}
impl Default for Appearance{fn default()->Self{Self{mode:crate::product::config().defaults.appearance.mode.clone(),source:crate::product::config().defaults.appearance.source.clone(),accent:crate::product::config().defaults.appearance.accent.clone(),saturation:crate::product::config().defaults.appearance.saturation,tint:crate::product::config().defaults.appearance.tint}}}
impl Appearance{fn normalize(mut self)->Self{if !["system","light","dark"].contains(&self.mode.as_str()){self.mode="system".into();}if !["artwork","blue","custom"].contains(&self.source.as_str()){self.source="blue".into();}if self.accent.len()!=7||!self.accent.starts_with('#')||!self.accent[1..].bytes().all(|c|c.is_ascii_hexdigit()){self.accent="#0064df".into();}self.saturation=self.saturation.min(150);self.tint=self.tint.min(40);self}}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    pub accent: String,
    pub saturation: u16,
    pub tint: u16,
}
impl CustomTheme {
    fn appearance(&self, mode: String) -> Appearance {
        Appearance {
            mode,
            source: "custom".into(),
            accent: self.accent.clone(),
            saturation: self.saturation,
            tint: self.tint,
        }
        .normalize()
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TrackpadFeedback {pub enabled:bool,pub beat_hover:bool,pub interactions:bool}
impl Default for TrackpadFeedback{fn default()->Self{Self{enabled:cfg!(target_os="macos"),beat_hover:true,interactions:true}}}
/// Translations shown under each lyric line. `provider` is "system" or an extension id.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LyricTranslation {
    pub enabled: bool,
    /// Empty follows the computer's language.
    pub language: String,
    pub provider: String,
}
impl Default for LyricTranslation {
    fn default() -> Self {
        Self { enabled: false, language: String::new(), provider: "system".into() }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub version: u32,
    pub trackpad_feedback:TrackpadFeedback,
    pub controller:crate::controller::Preferences,
    pub visualizer:musicos_visualizer::control::Preferences,
    pub onboarding_version: u32,
    pub mini_player_view: String,
    pub mini_player_density: String,
    pub mini_player_cover_colors: bool,
    pub now_playing_artwork_action: String,
    pub player_background: String,
    pub lyric_translation: LyricTranslation,
    pub display_name: String,
    pub interface_percent: u16,
    pub coverflow_colors: bool,
    pub appearance:Appearance,
    pub custom_themes: Vec<CustomTheme>,
    pub active_custom_theme: Option<String>,
    pub artists_album_only:bool,
    pub audio_presentation: String,
    pub artwork_parallax:bool,
    pub artwork_depth:bool,
    pub artwork_depth_model:crate::depth::Variant,
    pub stem_model: musicos_desktop::local::ai_stems::Variant,
    pub show_song_durations: bool,
    pub show_now_playing_time: bool,
    pub skip_silence: bool,
    pub sparklist_beta: bool,
    pub copy_only_non_library_drops: bool,
    pub library_filters: LibraryFilters,
    pub listening:musicos_desktop::local::listening::Listening,
    pub song_listening:std::collections::BTreeMap<i64,musicos_desktop::local::listening::Listening>,
    pub dj_config: crate::dj_plan::Config,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            version: 1,
            trackpad_feedback:Default::default(),
            controller:Default::default(),
            visualizer:Default::default(),
            onboarding_version: 0,
            mini_player_view: "artwork".into(),
            mini_player_density: crate::product::config().defaults.mini_player_density.clone(),
            mini_player_cover_colors: true,
            now_playing_artwork_action: "album".into(),
            player_background: "flowing".into(),
            lyric_translation: Default::default(),
            display_name: String::new(),
            interface_percent: crate::product::config().defaults.interface_percent,
            coverflow_colors: false,
            appearance:Default::default(),
            custom_themes: Vec::new(),
            active_custom_theme: None,
            artists_album_only:false,
            audio_presentation: "sidebar".into(),
            artwork_parallax:true,
            artwork_depth:false,
            artwork_depth_model:Default::default(),
            stem_model:Default::default(),
            show_song_durations: true,
            show_now_playing_time: true,
            skip_silence: false,
            sparklist_beta: false,
            copy_only_non_library_drops: false,
            library_filters: Default::default(),
            dj_config: Default::default(),
            listening:Default::default(),
            song_listening:Default::default(),
        }
    }
}
impl Preferences {
    pub fn resolved_appearance(&self) -> Appearance {
        self.active_custom_theme
            .as_ref()
            .and_then(|id| self.custom_themes.iter().find(|theme| &theme.id == id))
            .map(|theme| theme.appearance(self.appearance.mode.clone()))
            .unwrap_or_else(|| self.appearance.clone())
    }
    /// Listening for a song: its own settings when it has them, otherwise the all-songs settings.
    pub fn listening_for(&self,track:Option<i64>)->musicos_desktop::local::listening::Listening{track.and_then(|id|self.song_listening.get(&id)).unwrap_or(&self.listening).clone()}
    pub fn normalize(mut self) -> Self {
        self.version = 1;
        if !["solid","flowing"].contains(&self.player_background.as_str()){self.player_background="flowing".into();}
        if !self.lyric_translation.language.is_empty() && !crate::translation::valid_language(&self.lyric_translation.language) {
            self.lyric_translation.language.clear();
        }
        if self.lyric_translation.provider != "system" && !crate::extensions::valid_id(&self.lyric_translation.provider) {
            self.lyric_translation.provider = "system".into();
        }
        self.visualizer=self.visualizer.normalize();
        if self.mini_player_density != "compact" && self.mini_player_density != "wide" {self.mini_player_density="standard".into();}
        if self.mini_player_view != "queue" {self.mini_player_view="artwork".into();}
        if !["album","mini_player","artwork"].contains(&self.now_playing_artwork_action.as_str()){self.now_playing_artwork_action="album".into();}
        self.listening=self.listening.normalize();
        let bands=self.listening.bands;
        self.song_listening=std::mem::take(&mut self.song_listening).into_iter().map(|(id,l)|(id,musicos_desktop::local::listening::Listening{bands,..l}.normalize())).collect();
        self.dj_config.mode = crate::dj_plan::Mode::SmartTransition;
        self.dj_config.preserve_energy = true;
        self.appearance=self.appearance.normalize();
        let mut theme_ids = std::collections::HashSet::new();
        self.custom_themes.retain_mut(|theme| {
            theme.name = theme.name.trim().to_owned();
            if theme.id.is_empty() || theme.name.is_empty() || !theme_ids.insert(theme.id.clone()) {
                return false;
            }
            let normalized = theme.appearance(self.appearance.mode.clone());
            theme.accent = normalized.accent;
            theme.saturation = normalized.saturation;
            theme.tint = normalized.tint;
            true
        });
        if self
            .active_custom_theme
            .as_ref()
            .is_some_and(|id| !theme_ids.contains(id))
        {
            self.active_custom_theme = None;
        }
        self.coverflow_colors = self.resolved_appearance().source == "artwork";
        if !["recent","title","artist","year_desc","year_asc"].contains(&self.library_filters.sort.as_str()){self.library_filters.sort="recent".into();}
        if !["all","lossless","lossy","mixed"].contains(&self.library_filters.quality.as_str()){self.library_filters.quality="all".into();}
        if !["all","available","unavailable"].contains(&self.library_filters.availability.as_str()){self.library_filters.availability="all".into();}
        if !["sidebar", "floating"].contains(&self.audio_presentation.as_str()) {
            self.audio_presentation = "sidebar".into();
        }
        self.display_name = self.display_name.trim().to_owned();
        if self.display_name.chars().count() > 48
            || self.display_name.contains(['\n', '\r', '\t'])
        {
            self.display_name.clear();
        }
        if ![80, 100, 125, 150].contains(&self.interface_percent) {
            self.interface_percent = 100;
        }
        self
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.display_name.is_empty() || !self.display_name.trim().is_empty(),
            "Enter a name before saving."
        );
        anyhow::ensure!(
            self.display_name.trim().chars().count() <= 48
                && !self.display_name.contains(['\n', '\r', '\t']),
            "Use a name of up to 48 characters on one line."
        );
        anyhow::ensure!(
            [80, 100, 125, 150].contains(&self.interface_percent),
            "Choose 80%, 100%, 125%, or 150%."
        );
        Ok(())
    }
}
pub fn load_from(path: &Path, legacy: Option<&Path>) -> Preferences {
    if let Ok(bytes) = std::fs::read(path) {
        // Parse fields independently: one invalid field must not discard valid siblings.
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            let mut p = Preferences::default();
            if let Some(v)=v.get("visualizer"){if let Ok(value)=serde_json::from_value(v.clone()){p.visualizer=value;}}
            if let Some(v)=v.get("controller"){if let Ok(value)=serde_json::from_value(v.clone()){p.controller=value;}}
            if let Some(v)=v.get("trackpad_feedback"){if let Ok(value)=serde_json::from_value(v.clone()){p.trackpad_feedback=value;}}
            if let Some(value) = v.get("stem_model") {
                if let Ok(variant) = serde_json::from_value(value.clone()) {
                    p.stem_model = variant;
                }
            } else if path.parent().is_some_and(crate::stem_models::legacy_htdemucs_installed) {
                p.stem_model = musicos_desktop::local::ai_stems::Variant::Htdemucs;
            }
            p.onboarding_version=v.get("onboarding_version").and_then(|n|n.as_u64()).unwrap_or(crate::product::config().onboarding.version as u64).min(crate::product::config().onboarding.version as u64) as u32;
            if let Some(s)=v["mini_player_density"].as_str(){p.mini_player_density=s.into();}
            if let Some(b)=v["mini_player_cover_colors"].as_bool(){p.mini_player_cover_colors=b;}
            if let Some(s)=v["mini_player_view"].as_str(){p.mini_player_view=s.into();}
            if let Some(s)=v["now_playing_artwork_action"].as_str(){p.now_playing_artwork_action=s.into();}
            if let Some(s) = v["display_name"].as_str() {
                p.display_name = s.into()
            }
            if let Some(n) = v["interface_percent"]
                .as_u64()
                .and_then(|n| u16::try_from(n).ok())
            {
                p.interface_percent = n
            }
            if let Some(b) = v["coverflow_colors"].as_bool() {
                p.coverflow_colors = b
            }
            if let Some(value) = v.get("lyric_translation") {
                if let Ok(value) = serde_json::from_value(value.clone()) { p.lyric_translation = value; }
            }
            if let Some(value)=v["artwork_parallax"].as_bool(){p.artwork_parallax=value;}
            if let Some(value)=v["artwork_depth"].as_bool(){p.artwork_depth=value;}
            if let Some(value)=v.get("artwork_depth_model"){p.artwork_depth_model=serde_json::from_value(value.clone()).unwrap_or_default();}
            if let Some(value) = v["show_song_durations"].as_bool() { p.show_song_durations=value; }
            if let Some(value) = v["show_now_playing_time"].as_bool() { p.show_now_playing_time=value; }
            if let Some(value) = v.get("skip_silence").and_then(|value| value.as_bool()) {
                p.skip_silence = value;
            }
            if let Some(value) = v["copy_only_non_library_drops"].as_bool() {
                p.copy_only_non_library_drops = value;
            }
            if let Some(value)=v.get("library_filters"){if let Ok(filters)=serde_json::from_value(value.clone()){p.library_filters=filters;}}
            if let Some(value) = v["sparklist_beta"].as_bool() { p.sparklist_beta=value; }
            if let Some(value) = v["audio_presentation"].as_str() {
                p.audio_presentation = value.into();
            }
            if let Some(value)=v.get("listening"){if let Ok(value)=serde_json::from_value(value.clone()){p.listening=value;}}
            if let Some(value)=v.get("song_listening"){if let Ok(value)=serde_json::from_value(value.clone()){p.song_listening=value;}}
            if let Some(value) = v.get("dj_config") {
                if let Ok(config) = serde_json::from_value(value.clone()) {
                    p.dj_config = config;
                }
            }
            p.appearance=v.get("appearance").and_then(|value|serde_json::from_value(value.clone()).ok()).unwrap_or_else(||Appearance{mode:"light".into(),source:if p.coverflow_colors{"artwork"}else{"blue"}.into(),..Default::default()});
            if let Some(themes) = v["custom_themes"].as_array() {
                p.custom_themes = themes
                    .iter()
                    .filter_map(|theme| serde_json::from_value(theme.clone()).ok())
                    .collect();
            }
            p.active_custom_theme = v["active_custom_theme"].as_str().map(str::to_owned);
            return p.normalize();
        }
        return Preferences::default();
    }
    let mut p = Preferences::default();
    if let Some(text) = legacy.and_then(|p| std::fs::read_to_string(p).ok()) {
        for line in text.lines() {
            if let Some(v) = line
                .strip_prefix("name ")
                .and_then(|v| serde_json::from_str::<String>(v).ok())
            {
                p.display_name = v
            }
            if let Some(v) = line.strip_prefix("scale ").and_then(|v| v.parse().ok()) {
                p.interface_percent = v
            }
            if let Some(v) = line.strip_prefix("colors ") {
                p.coverflow_colors = v.trim() == "1"
            }
        }
    }
    if legacy.is_some_and(|p|p.exists()){p.onboarding_version=crate::product::config().onboarding.version;p.appearance.mode="light".into();p.appearance.source=if p.coverflow_colors{"artwork"}else{"blue"}.into();}
    p.normalize()
}
pub fn path() -> std::path::PathBuf {
    desktop_data_dir().join("interface-v1.json")
}
pub fn load() -> Preferences {
    #[cfg(target_os = "macos")]
    let legacy = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .map(|h| h.join("Library/Application Support/MusicOS/MusicOSDesktop/preferences.txt"));
    #[cfg(target_os = "windows")]
    let legacy = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .map(|p| p.join("MusicOS/MusicOSDesktop/preferences.txt"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let legacy = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .map(|h| h.join(".local/share"))
        })
        .map(|p| p.join("MusicOS/MusicOSDesktop/preferences.txt"));
    load_from(&path(), legacy.as_deref())
}
pub fn save(p: &Preferences) -> anyhow::Result<Preferences> {
    p.validate()?;
    let p = p.clone().normalize();
    atomic_write_json(&path(), &p)?;
    Ok(p)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn artwork_depth_model_preserves_legacy_default_and_round_trips(){
        use crate::depth::Variant;
        let dir=tempfile::tempdir().unwrap();let path=dir.path().join("prefs.json");
        std::fs::write(&path,r#"{"artwork_depth":true}"#).unwrap();
        let mut prefs=load_from(&path,None);assert_eq!(prefs.artwork_depth_model,Variant::F32);assert!(prefs.artwork_depth);
        prefs.artwork_depth_model=Variant::F16;atomic_write_json(&path,&prefs).unwrap();
        assert_eq!(load_from(&path,None).artwork_depth_model,Variant::F16);
        std::fs::write(&path,r#"{"artwork_depth_model":"unknown"}"#).unwrap();
        assert_eq!(load_from(&path,None).artwork_depth_model,Variant::F32);
    }
    #[test] fn song_listening_overrides_one_song_and_follows_global_bands(){
        let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("prefs.json");
        let mut prefs=Preferences::default();prefs.listening.bands=8;prefs.song_listening.insert(7,musicos_desktop::local::listening::Listening{reverb:0.45,..Default::default()});
        atomic_write_json(&path,&prefs).unwrap();let loaded=load_from(&path,None);
        assert_eq!(loaded.listening_for(Some(7)).reverb,0.45);assert_eq!(loaded.listening_for(Some(7)).bands,8);
        assert_eq!(loaded.listening_for(Some(8)),loaded.listening);assert_eq!(loaded.listening_for(None),loaded.listening);
    }
    #[test] fn artwork_action_defaults_and_round_trips(){
        let dir=tempfile::tempdir().unwrap();let path=dir.path().join("prefs.json");
        std::fs::write(&path,r#"{"display_name":"Listener","mini_player_view":"queue"}"#).unwrap();
        let mut value=load_from(&path,None);assert_eq!(value.now_playing_artwork_action,"album");
        for action in ["album","mini_player","artwork"]{value.now_playing_artwork_action=action.into();atomic_write_json(&path,&value).unwrap();assert_eq!(load_from(&path,None).now_playing_artwork_action,action);}
        value.now_playing_artwork_action="unknown".into();atomic_write_json(&path,&value).unwrap();let loaded=load_from(&path,None);assert_eq!(loaded.now_playing_artwork_action,"album");assert_eq!(loaded.display_name,"Listener");assert_eq!(loaded.mini_player_view,"queue");
    }
    #[test] fn library_filters_persist_and_invalid_enums_fall_back(){
        let dir=tempfile::tempdir().unwrap();let path=dir.path().join("prefs.json");
        let mut p=Preferences::default();p.library_filters.sort="title".into();p.library_filters.separate_singles=true;p.library_filters.genre="Electronic".into();p.library_filters.favorites=true;
        atomic_write_json(&path,&p).unwrap();assert_eq!(load_from(&path,None),p);
        for sort in ["artist","year_desc","year_asc"]{p.library_filters.sort=sort.into();atomic_write_json(&path,&p).unwrap();assert_eq!(load_from(&path,None).library_filters.sort,sort);}
        p.library_filters.sort="invalid".into();assert_eq!(p.clone().normalize().library_filters.sort,"recent");
        p.library_filters.quality="invalid".into();assert_eq!(p.normalize().library_filters.quality,"all");
    }
    #[test]
    fn drop_copy_preference_defaults_off_and_persists() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, "{}").unwrap();
        let mut prefs = load_from(&path, None);
        assert!(!prefs.copy_only_non_library_drops);
        prefs.copy_only_non_library_drops = true;
        atomic_write_json(&path, &prefs).unwrap();
        assert!(load_from(&path, None).copy_only_non_library_drops);
    }
    #[test]
    fn custom_theme_round_trip_resolves_for_launch_without_overwriting_artwork() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, r##"{
            "appearance":{"mode":"dark","source":"artwork","saturation":120,"tint":20},
            "custom_themes":[null,{"id":"orchard","name":" Orchard ","accent":"#a63853","saturation":90,"tint":12}],
            "active_custom_theme":"orchard"
        }"##).unwrap();
        let loaded = load_from(&path, None);
        assert_eq!(loaded.custom_themes.len(), 1);
        assert_eq!(loaded.custom_themes[0].name, "Orchard");
        assert_eq!(
            loaded.resolved_appearance(),
            Appearance {
                mode: "dark".into(),
                source: "custom".into(),
                accent: "#a63853".into(),
                saturation: 90,
                tint: 12,
            }
        );
        assert!(!loaded.coverflow_colors);
        atomic_write_json(&path, &loaded).unwrap();
        let mut reloaded = load_from(&path, None);
        assert_eq!(reloaded, loaded);
        reloaded.custom_themes.clear();
        let reloaded = reloaded.normalize();
        assert_eq!(reloaded.active_custom_theme, None);
        assert_eq!(reloaded.resolved_appearance(), loaded.appearance);
        assert!(reloaded.coverflow_colors);
    }
    #[test]
    fn round_trip_and_independent_fallback() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("prefs.json");
        let prefs = Preferences {
            display_name: "  Zoë  ".into(),
            interface_percent: 125,
            coverflow_colors: true,
            ..Default::default()
        };
        atomic_write_json(&p, &prefs).unwrap();
        assert_eq!(load_from(&p, None).display_name, "Zoë");
        assert_eq!(load_from(&p, None).interface_percent, 125);
        std::fs::write(
            &p,
            r#"{"display_name":"Ada","interface_percent":42,"coverflow_colors":true}"#,
        )
        .unwrap();
        let loaded = load_from(&p, None);
        assert_eq!(loaded.display_name, "Ada");
        assert_eq!(loaded.interface_percent, 100);
        assert!(loaded.coverflow_colors);
    }
    #[test]
    fn stem_model_selection_survives_reload() {
        use musicos_desktop::local::ai_stems::Variant;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        let mut prefs = load_from(&path, None);
        assert_eq!(prefs.stem_model, Variant::MelBandRoformer);
        prefs.stem_model = Variant::Htdemucs6s;
        atomic_write_json(&path, &prefs).unwrap();
        assert_eq!(load_from(&path, None).stem_model, Variant::Htdemucs6s);
        std::fs::write(&path, r#"{"stem_model":"kim_vocal2"}"#).unwrap();
        assert_eq!(load_from(&path, None).stem_model, Variant::MelBandRoformer);
    }
    #[test]
    fn missing_stem_model_preserves_a_legacy_htdemucs_installation() {
        use musicos_desktop::local::ai_stems::Variant;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("interface-v1.json");
        std::fs::write(&path, "{}").unwrap();
        assert_eq!(load_from(&path, None).stem_model, Variant::MelBandRoformer);

        let models = dir.path().join("stems-v1");
        std::fs::create_dir(&models).unwrap();
        let model = std::fs::File::create(models.join("htdemucs.onnx")).unwrap();
        assert_eq!(load_from(&path, None).stem_model, Variant::MelBandRoformer);

        model.set_len(Variant::Htdemucs.artifact().bytes).unwrap();
        assert_eq!(load_from(&path, None).stem_model, Variant::Htdemucs);
        std::fs::write(&path, r#"{"stem_model":"mel_band_roformer"}"#).unwrap();
        assert_eq!(load_from(&path, None).stem_model, Variant::MelBandRoformer);
    }
    #[test]
    fn time_and_beta_preferences_default_safely_and_persist() {
        let dir=tempfile::tempdir().unwrap();let path=dir.path().join("prefs.json");
        let defaults=load_from(&path,None);
        assert!(defaults.artwork_parallax&&defaults.show_song_durations&&defaults.show_now_playing_time&&!defaults.sparklist_beta);
        let edited=Preferences{artwork_parallax:false,show_song_durations:false,show_now_playing_time:false,sparklist_beta:true,..defaults};
        atomic_write_json(&path,&edited).unwrap();let loaded=load_from(&path,None);
        assert!(!loaded.artwork_parallax&&!loaded.show_song_durations&&!loaded.show_now_playing_time&&loaded.sparklist_beta);
        std::fs::write(&path,r#"{"show_song_durations":"bad","sparklist_beta":"true"}"#).unwrap();
        let loaded=load_from(&path,None);assert!(loaded.show_song_durations&&!loaded.sparklist_beta);
    }
    #[test]
    fn skip_silence_is_opt_in_and_persists() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, r#"{"display_name":"Listener"}"#).unwrap();
        let mut preferences = load_from(&path, None);
        assert!(!preferences.skip_silence);
        preferences.skip_silence = true;
        atomic_write_json(&path, &preferences).unwrap();
        assert!(load_from(&path, None).skip_silence);
    }
    #[test]fn theme_migration_preserves_light_artwork_and_new_defaults_follow_system(){let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("prefs.json");assert_eq!(load_from(&path,None).appearance.mode,"system");std::fs::write(&path,r#"{"coverflow_colors":true}"#).unwrap();let migrated=load_from(&path,None);assert_eq!(migrated.appearance.mode,"light");assert_eq!(migrated.appearance.source,"artwork");let custom=Preferences{appearance:Appearance{mode:"dark".into(),source:"custom".into(),accent:"#ff6688".into(),saturation:125,tint:8},..migrated};atomic_write_json(&path,&custom).unwrap();assert_eq!(load_from(&path,None).appearance,custom.appearance);}
    #[test]
    fn migration_and_blank_validation() {
        let t = tempfile::tempdir().unwrap();
        let old = t.path().join("old");
        std::fs::write(&old, "version 1\nname \"Henry Two\"\nscale 150\ncolors 1\n").unwrap();
        let loaded = load_from(&t.path().join("new"), Some(&old));
        assert_eq!(loaded.display_name, "Henry Two");
        assert_eq!(loaded.interface_percent, 150);
        assert!(loaded.coverflow_colors);
        assert!(Preferences {
            display_name: " ".into(),
            ..Default::default()
        }
        .validate()
        .is_err());
    }
    #[test]fn mini_view_defaults_migrates_and_survives_restart(){
      let dir=tempfile::tempdir().unwrap();let path=dir.path().join("prefs.json");
      assert_eq!(load_from(&path,None).mini_player_view,"artwork");
      std::fs::write(&path,r#"{"mini_player_view":"slim","display_name":"Listener"}"#).unwrap();
      let mut value=load_from(&path,None);assert_eq!(value.mini_player_view,"artwork");assert_eq!(value.display_name,"Listener");
      value.mini_player_view="queue".into();atomic_write_json(&path,&value).unwrap();assert_eq!(load_from(&path,None).mini_player_view,"queue");
    }

}

#[cfg(test)]
mod density_tests {
 use super::*;
 #[test]fn mini_player_cover_colors_start_on_and_stay_off_once_turned_off(){let root=tempfile::tempdir().unwrap();let path=root.path().join("prefs.json");std::fs::write(&path,r#"{"display_name":"Listener"}"#).unwrap();let mut value=load_from(&path,None);assert!(value.mini_player_cover_colors);value.mini_player_cover_colors=false;atomic_write_json(&path,&value).unwrap();assert!(!load_from(&path,None).mini_player_cover_colors);}
 #[test]fn compact_density_round_trips_without_inventing_a_name(){let root=tempfile::tempdir().unwrap();let path=root.path().join("prefs.json");let initial=load_from(&path,None);assert!(initial.display_name.is_empty());assert_eq!(initial.mini_player_density,"standard");std::fs::write(&path,r#"{"mini_player_density":"compact","display_name":"Zoë","mini_player_view":"queue"}"#).unwrap();let value=load_from(&path,None);assert_eq!(value.mini_player_density,"compact");assert_eq!(value.display_name,"Zoë");assert_eq!(value.mini_player_view,"queue");atomic_write_json(&path,&value).unwrap();assert_eq!(load_from(&path,None),value);std::fs::write(&path,r#"{"mini_player_density":"slim"}"#).unwrap();assert_eq!(load_from(&path,None).mini_player_density,"standard");}
}

#[cfg(test)]mod onboarding_tests {use super::*;#[test]fn only_genuinely_new_profiles_need_setup(){let root=tempfile::tempdir().unwrap();let path=root.path().join("interface.json");assert_eq!(load_from(&path,None).onboarding_version,0);std::fs::write(&path,r#"{"display_name":"Zoë","appearance":{"mode":"dark"}}"#).unwrap();let existing=load_from(&path,None);assert_eq!(existing.onboarding_version,crate::product::config().onboarding.version);assert_eq!(existing.display_name,"Zoë");std::fs::write(&path,r#"{"onboarding_version":0,"display_name":""}"#).unwrap();let mut pending=load_from(&path,None);assert_eq!(pending.onboarding_version,0);pending.onboarding_version=crate::product::config().onboarding.version;atomic_write_json(&path,&pending).unwrap();assert_eq!(load_from(&path,None).onboarding_version,pending.onboarding_version);}}

#[cfg(test)]mod feedback_tests{use super::*;#[test]fn feedback_defaults_and_toggles_persist(){let dir=tempfile::tempdir().unwrap();let path=dir.path().join("prefs.json");let mut p=load_from(&path,None);assert_eq!(p.trackpad_feedback.enabled,cfg!(target_os="macos"));assert!(p.trackpad_feedback.beat_hover&&p.trackpad_feedback.interactions);p.trackpad_feedback.enabled=false;p.trackpad_feedback.beat_hover=false;atomic_write_json(&path,&p).unwrap();assert_eq!(load_from(&path,None).trackpad_feedback,p.trackpad_feedback);}}

#[cfg(test)] mod visualizer_tests {
 use super::*;
 #[test] fn visualizer_defaults_and_rotation_survive_restart() {
  let root=tempfile::tempdir().unwrap();let path=root.path().join("prefs.json");
  let mut prefs=load_from(&path,None);assert_eq!(prefs.visualizer,musicos_visualizer::control::Preferences::default());
  prefs.visualizer.preset="bazinga".into();prefs.visualizer.rotation=musicos_visualizer::control::Rotation::Beats;prefs.visualizer.beat_interval=64;prefs.visualizer.lyrics=true;
  atomic_write_json(&path,&prefs).unwrap();assert_eq!(load_from(&path,None).visualizer,prefs.visualizer);
  std::fs::write(&path,r#"{"display_name":"Listener","visualizer":{"preset":"missing","timed_seconds":1,"beat_interval":7}}"#).unwrap();
  let loaded=load_from(&path,None);assert_eq!(loaded.display_name,"Listener");assert_eq!(loaded.visualizer.preset,"boxes");assert_eq!(loaded.visualizer.timed_seconds,30);assert_eq!(loaded.visualizer.beat_interval,32);
 }
}

#[cfg(test)]
mod player_background_tests {
    #[test]
    fn old_profiles_and_unknown_backgrounds_keep_the_existing_flowing_scene() {
        let old:super::Preferences=serde_json::from_str("{}").unwrap();
        assert_eq!(old.player_background,"flowing");
        let mut p=old;p.player_background="unknown".into();assert_eq!(p.normalize().player_background,"flowing");
        let p:super::Preferences=serde_json::from_str(r#"{"player_background":"solid"}"#).unwrap();
        assert_eq!(p.normalize().player_background,"solid");
    }
}

#[cfg(test)]mod controller_tests{use super::*;#[test]fn controller_defaults_and_independent_feedback_persist(){let dir=tempfile::tempdir().unwrap();let path=dir.path().join("prefs.json");let mut p=load_from(&path,None);assert_eq!(p.controller,crate::controller::Preferences::default());p.controller.vibration=false;p.controller.beat_focus=false;let original=p.trackpad_feedback.clone();atomic_write_json(&path,&p).unwrap();let restored=load_from(&path,None);assert_eq!(restored.controller,p.controller);assert_eq!(restored.trackpad_feedback,original);}}
