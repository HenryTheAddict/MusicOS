//! Lyric translations: one cache shared by the system translator and extensions.
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::Path, time::Duration};

const MAX_LINES: usize = 2_000;
const MAX_CHARS: usize = 100_000;
const MAX_SAVED: i64 = 3_000;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub action: String,
    #[serde(default)]
    pub lines: Vec<String>,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub provider: String,
    /// Results from an extension, in the order of `lines`.
    #[serde(default)]
    pub translated: Vec<String>,
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct Response {
    pub state: String,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub lines: Vec<String>,
    #[serde(default)]
    pub message: Option<String>,
}
impl Response {
    fn state(state: &str) -> Self {
        Self { state: state.into(), source: None, lines: vec![], message: None }
    }
}

pub fn valid_language(tag: &str) -> bool {
    (2..=16).contains(&tag.len())
        && tag.split('-').all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn store(db: &Path) -> Result<Connection> {
    let connection = Connection::open(db.with_file_name("desktop-translations-v1.sqlite3"))?;
    connection.busy_timeout(Duration::from_secs(10))?;
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS translations(key TEXT PRIMARY KEY, source TEXT, lines TEXT NOT NULL, at INTEGER NOT NULL)",
    )?;
    Ok(connection)
}
fn key(request: &Request) -> Result<String> {
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&(&request.provider, &request.target, &request.lines))?);
    Ok(format!("{:x}", hash.finalize()))
}
fn cached(connection: &Connection, key: &str) -> Result<Option<Response>> {
    let row: Option<(Option<String>, String)> = connection
        .query_row("SELECT source,lines FROM translations WHERE key=?1", [key], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    Ok(row.and_then(|(source, lines)| {
        let lines = serde_json::from_str(&lines).ok()?;
        Some(Response { state: "ready".into(), source, lines, message: None })
    }))
}
fn save(connection: &Connection, key: &str, response: &Response) -> Result<()> {
    connection.execute(
        "INSERT OR REPLACE INTO translations VALUES(?1,?2,?3,unixepoch())",
        params![key, response.source, serde_json::to_string(&response.lines)?],
    )?;
    connection.execute(
        "DELETE FROM translations WHERE key IN (SELECT key FROM translations ORDER BY at DESC LIMIT -1 OFFSET ?1)",
        [MAX_SAVED],
    )?;
    Ok(())
}

fn latin(c: char) -> bool {
    c.is_ascii() || matches!(c, '\u{00c0}'..='\u{024f}' | '\u{1e00}'..='\u{1eff}')
}
/// Songs in one script often borrow English lines. Those need no translation.
fn borrowed(line: &str, mostly_other_script: bool) -> bool {
    mostly_other_script && line.chars().filter(|c| c.is_alphabetic()).all(latin)
}
/// Unique lines worth translating, in order.
fn wanted(lines: &[String]) -> Vec<String> {
    let letters = || lines.iter().flat_map(|line| line.chars()).filter(|c| c.is_alphabetic());
    let other = letters().filter(|c| !latin(*c)).count() * 10 > letters().count() * 3;
    let mut seen = std::collections::HashSet::new();
    lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| line.chars().any(char::is_alphabetic) && !borrowed(line, other) && seen.insert(*line))
        .map(str::to_owned)
        .collect()
}
/// Put results back beside every matching line. Unchanged text is left blank.
fn spread(lines: &[String], unique: &[String], translated: &[String]) -> Vec<String> {
    let map: std::collections::HashMap<_, _> = unique.iter().zip(translated).collect();
    lines
        .iter()
        .map(|line| {
            let line = line.trim().to_owned();
            map.get(&line)
                .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|text| text.to_lowercase() != line.to_lowercase())
                .unwrap_or_default()
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn system(lines: &[String], target: &str) -> Result<Response> {
    use std::ffi::{c_char, c_void, CStr, CString};
    extern "C" {
        fn musicos_translate(json: *const c_char) -> *mut c_char;
        fn free(pointer: *mut c_void);
    }
    let input = CString::new(serde_json::json!({"lines": lines, "target": target}).to_string())?;
    // Swift returns a strdup'd string that this function owns.
    let text = unsafe {
        let pointer = musicos_translate(input.as_ptr());
        anyhow::ensure!(!pointer.is_null(), "The translator did not answer.");
        let text = CStr::from_ptr(pointer).to_string_lossy().into_owned();
        free(pointer.cast());
        text
    };
    serde_json::from_str(&text).context("read the translation")
}
#[cfg(not(target_os = "macos"))]
fn system(_: &[String], _: &str) -> Result<Response> {
    Ok(Response::state("unavailable"))
}

pub fn execute(db: &Path, request: Request) -> Result<Response> {
    #[cfg(target_os = "macos")]
    if request.action == "open_languages" {
        let pane = "x-apple.systempreferences:com.apple.Localization-Settings.extension";
        std::process::Command::new("open").arg(pane).status()?;
        return Ok(Response::state("opened"));
    }
    anyhow::ensure!(valid_language(&request.target), "Choose a language for translations.");
    anyhow::ensure!(
        request.provider == "system" || crate::extensions::valid_id(&request.provider),
        "Choose a translator."
    );
    anyhow::ensure!(
        request.lines.len() <= MAX_LINES && request.lines.iter().map(String::len).sum::<usize>() <= MAX_CHARS,
        "These lyrics are too long to translate."
    );
    let unique = wanted(&request.lines);
    if unique.is_empty() {
        return Ok(Response::state("nothing_to_translate"));
    }
    let connection = store(db)?;
    let key = key(&request)?;
    match request.action.as_str() {
        "translate" => {
            if let Some(found) = cached(&connection, &key)? {
                return Ok(found);
            }
            if request.provider != "system" {
                // The extension runs in the interface, then sends its result to "store".
                return Ok(Response { lines: unique, ..Response::state("ask_extension") });
            }
            drop(connection);
            let mut result = system(&unique, &request.target)?;
            if result.state == "ready" {
                result.lines = spread(&request.lines, &unique, &result.lines);
                save(&store(db)?, &key, &result)?;
            }
            Ok(result)
        }
        "store" => {
            anyhow::ensure!(request.provider != "system", "Only extensions send translations.");
            anyhow::ensure!(
                request.translated.len() == unique.len()
                    && request.translated.iter().map(String::len).sum::<usize>() <= MAX_CHARS * 4,
                "The extension returned an incomplete translation."
            );
            let result = Response {
                lines: spread(&request.lines, &unique, &request.translated),
                ..Response::state("ready")
            };
            save(&connection, &key, &result)?;
            Ok(result)
        }
        _ => anyhow::bail!("Unknown translation request"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lines(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }
    #[test]
    fn repeated_empty_and_borrowed_lines_are_not_sent() {
        assert_eq!(wanted(&lines(&["사랑해", "♪", "", "Oh my love", "사랑해 ", "안녕"])), lines(&["사랑해", "안녕"]));
        assert_eq!(wanted(&lines(&["Te quiero", "Te quiero", "Hola"])), lines(&["Te quiero", "Hola"]));
    }
    #[test]
    fn results_return_to_every_matching_line() {
        let all = lines(&["Hola", "♪", "Hola ", "OK"]);
        assert_eq!(
            spread(&all, &lines(&["Hola", "OK"]), &lines(&["Hello\n there", "ok"])),
            lines(&["Hello there", "", "Hello there", ""])
        );
    }
    #[test]
    fn extension_results_are_checked_and_cached() {
        let folder = tempfile::tempdir().unwrap();
        let db = folder.path().join("library.sqlite3");
        let request = |action: &str, translated: &[&str]| Request {
            action: action.into(),
            lines: lines(&["Hola", "Hola", "Adiós"]),
            target: "en".into(),
            provider: "my-memory".into(),
            translated: lines(translated),
        };
        let asked = execute(&db, request("translate", &[])).unwrap();
        assert_eq!((asked.state.as_str(), asked.lines), ("ask_extension", lines(&["Hola", "Adiós"])));
        assert!(execute(&db, request("store", &["Hello"])).is_err());
        execute(&db, request("store", &["Hello", "Bye"])).unwrap();
        let ready = execute(&db, request("translate", &[])).unwrap();
        assert_eq!((ready.state.as_str(), ready.lines), ("ready", lines(&["Hello", "Hello", "Bye"])));
        let other = Request { target: "fr".into(), ..request("translate", &[]) };
        assert_eq!(execute(&db, other).unwrap().state, "ask_extension");
    }
    #[test]
    fn languages_and_providers_are_validated() {
        assert!(valid_language("en") && valid_language("zh-Hant"));
        assert!(!valid_language("") && !valid_language("en-") && !valid_language("../x"));
        let folder = tempfile::tempdir().unwrap();
        let bad = Request { action: "translate".into(), lines: lines(&["Hola"]), target: "en".into(), provider: "../x".into(), ..Default::default() };
        assert!(execute(&folder.path().join("db"), bad).is_err());
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn the_system_translator_answers_without_crashing() {
        // Real translations need a running app loop, which tests do not have.
        let same = system(&lines(&["Hello there, how are you doing today my friend?"]), "en").unwrap();
        assert_eq!(same.state, "same_language");
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn names_and_ad_libs_do_not_change_a_songs_language() {
        // Read as one text, this was taken for Croatian.
        let song = system(
            &lines(&[
                "Ja ja ja",
                "Dada, baba, Zaza, Jovan",
                "Dragan, Marko, Petra, Luka",
                "Ivana, Milan, Goran, Boris",
                "We ride through the city at night with the windows down",
                "I told them that I was coming home again",
            ]),
            "en",
        )
        .unwrap();
        assert_eq!(song.state, "same_language");
    }
}
