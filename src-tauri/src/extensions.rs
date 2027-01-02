//! Extensions: folders with a manifest and one JavaScript or TypeScript file.
//! Each runs in its own sandboxed frame, served here with a strict policy, and
//! reaches the app only through the messages `ui-desktop/src/extensions` answers.
use anyhow::{Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
    time::Duration,
};

pub const SCHEME: &str = "extension";
const MARKETPLACE: &str = "https://raw.githubusercontent.com/HenryTheAddict/musicOS-Extentions/main";
const COMPILED: &str = ".compiled.js";
const MAX_FILES: usize = 60;
const MAX_FILE: u64 = 2 * 1024 * 1024;
const MAX_TOTAL: u64 = 8 * 1024 * 1024;
const MAX_ICON: u64 = 128 * 1024;
const MAX_INDEX: u64 = 4 * 1024 * 1024;
const MAX_STORAGE: usize = 1024 * 1024;
const PERMISSIONS: [&str; 5] = ["playback", "playback-control", "library", "lyrics", crate::song_mods::PERMISSION];
const FILE_TYPES: [&str; 14] =
    ["js", "ts", "json", "css", "png", "jpg", "jpeg", "webp", "gif", "svg", "woff2", "md", "txt", "ttf"];

/// Files on disk are shared by the interface, the installer and the frame.
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Icon {
    /// An image inside the extension.
    Image(String),
    /// One of the app's own icons on a color.
    Named { name: String, color: String },
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Panel {
    Shown(bool),
    Sized { #[serde(default)] width: Option<u16>, #[serde(default)] height: Option<u16> },
}
impl Default for Panel {
    fn default() -> Self {
        Self::Shown(false)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub icon: Icon,
    #[serde(default = "default_main")]
    pub main: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Websites the extension may contact.
    #[serde(default)]
    pub hosts: Vec<String>,
    #[serde(default)]
    pub panel: Panel,
    #[serde(default)]
    pub translator: bool,
    /// Keep running after its panel closes.
    #[serde(default)]
    pub background: bool,
    /// "app" styles everything automatically. "none" leaves styling to the author.
    #[serde(default = "default_theme")]
    pub theme: String,
}
fn default_main() -> String {
    "main.js".into()
}
fn default_theme() -> String {
    "app".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Installed {
    enabled: bool,
    /// The developer's folder, for Reload. Marketplace installs have none.
    #[serde(default)]
    folder: Option<PathBuf>,
}
#[derive(Debug, Serialize)]
pub struct Entry {
    #[serde(flatten)]
    manifest: Manifest,
    enabled: bool,
    local: bool,
    icon_image: Option<String>,
    /// TypeScript waiting for the interface to strip its types.
    needs_compile: bool,
    /// Changes with every install, so an open frame reloads.
    revision: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
struct RemoteFile {
    path: String,
    sha256: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Listing {
    #[serde(flatten)]
    manifest: Manifest,
    #[serde(default)]
    icon_image: Option<String>,
    files: Vec<RemoteFile>,
}
#[derive(Deserialize)]
struct Index {
    version: u32,
    extensions: Vec<serde_json::Value>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub action: String,
    pub id: Option<String>,
    pub version: Option<String>,
    pub path: Option<PathBuf>,
    pub enabled: Option<bool>,
    pub code: Option<String>,
    pub values: Option<serde_json::Map<String, serde_json::Value>>,
}

pub fn valid_id(id: &str) -> bool {
    (3..=40).contains(&id.len())
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && !id.ends_with('-')
        && !id.contains("--")
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}
/// A public website name. Local names, addresses and wildcards stay closed.
fn valid_host(host: &str) -> bool {
    let labels: Vec<_> = host.split('.').collect();
    let top = labels.last().copied().unwrap_or_default();
    host.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
        && top.starts_with(|c: char| c.is_ascii_lowercase())
        && !["localhost", "local", "internal", "lan", "home", "test", "arpa"].contains(&top)
}
fn valid_file(path: &str) -> bool {
    path.len() <= 120
        && path.split('/').count() <= 4
        && path.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))
        })
        && Path::new(path).components().all(|part| matches!(part, Component::Normal(_)))
        && Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| FILE_TYPES.contains(&e.to_ascii_lowercase().as_str()))
}
fn image_type(path: &str) -> Option<&'static str> {
    Some(match Path::new(path).extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}
fn text(value: &str, limit: usize) -> bool {
    !value.trim().is_empty() && value.chars().count() <= limit && !value.contains(char::is_control)
}

impl Manifest {
    pub fn check(&self) -> Result<()> {
        anyhow::ensure!(valid_id(&self.id), "The extension id must be 3 to 40 lowercase letters, numbers or single dashes.");
        anyhow::ensure!(text(&self.name, 40), "The extension needs a name of up to 40 characters.");
        anyhow::ensure!(text(&self.author, 60), "The extension needs an author.");
        anyhow::ensure!(text(&self.description, 200), "The extension needs a description of up to 200 characters.");
        let version: Vec<_> = self.version.split('.').collect();
        anyhow::ensure!(
            version.len() == 3 && version.iter().all(|n| n.len() <= 6 && n.parse::<u32>().is_ok()),
            "The extension version must look like 1.0.0."
        );
        anyhow::ensure!(
            valid_file(&self.main) && (self.main.ends_with(".js") || self.main.ends_with(".ts")),
            "“main” must name a .js or .ts file."
        );
        match &self.icon {
            Icon::Image(path) => anyhow::ensure!(
                valid_file(path) && image_type(path).is_some(),
                "“icon” must name a PNG, JPEG, WebP, GIF or SVG image."
            ),
            Icon::Named { name, color } => anyhow::ensure!(
                text(name, 40) && color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|c| c.is_ascii_hexdigit()),
                "A built-in icon needs a name and a color like #e8467c."
            ),
        }
        for permission in &self.permissions {
            anyhow::ensure!(PERMISSIONS.contains(&permission.as_str()), "Unknown permission “{permission}”.");
        }
        anyhow::ensure!(self.hosts.len() <= 8, "An extension can use up to 8 websites.");
        for host in &self.hosts {
            anyhow::ensure!(valid_host(host), "“{host}” is not a website name like api.example.com.");
        }
        anyhow::ensure!(["app", "none"].contains(&self.theme.as_str()), "“theme” must be app or none.");
        Ok(())
    }
}

fn root() -> PathBuf {
    musicos_desktop::storage::desktop_data_dir().join("extensions")
}
type State = BTreeMap<String, Installed>;
fn read_state(root: &Path) -> State {
    fs::read(root.join("state.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}
fn write_state(root: &Path, state: &State) -> Result<()> {
    fs::create_dir_all(root)?;
    musicos_desktop::storage::atomic_write_json(&root.join("state.json"), state)
}
fn read_manifest(folder: &Path) -> Result<Manifest> {
    let path = folder.join("manifest.json");
    let size = fs::metadata(&path).context("This folder has no manifest.json.")?.len();
    anyhow::ensure!(size <= 64 * 1024, "manifest.json is too large.");
    let manifest: Manifest = serde_json::from_slice(&fs::read(path)?)
        .map_err(|error| anyhow::anyhow!("manifest.json is not valid: {error}"))?;
    manifest.check()?;
    Ok(manifest)
}
fn data_uri(folder: &Path, icon: &Icon) -> Result<Option<String>> {
    let Icon::Image(path) = icon else { return Ok(None) };
    let file = folder.join(path);
    anyhow::ensure!(fs::metadata(&file).context("The icon image is missing.")?.len() <= MAX_ICON, "The icon image must be under 128 KB.");
    let bytes = base64::engine::general_purpose::STANDARD.encode(fs::read(file)?);
    Ok(Some(format!("data:{};base64,{bytes}", image_type(path).unwrap_or("image/png"))))
}
fn entry(root: &Path, id: &str, installed: &Installed) -> Result<Entry> {
    let folder = root.join(id);
    let manifest = read_manifest(&folder)?;
    anyhow::ensure!(manifest.id == id, "The extension folder was changed.");
    let main = fs::metadata(folder.join(&manifest.main))?;
    let revision = main.modified()?.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    Ok(Entry {
        icon_image: data_uri(&folder, &manifest.icon).unwrap_or_default(),
        needs_compile: manifest.main.ends_with(".ts") && !folder.join(COMPILED).is_file(),
        revision: format!("{}-{revision}", manifest.version),
        enabled: installed.enabled,
        local: installed.folder.is_some(),
        manifest,
    })
}
fn list(root: &Path) -> Vec<Entry> {
    let mut entries: Vec<_> = read_state(root).iter().filter_map(|(id, installed)| entry(root, id, installed).ok()).collect();
    entries.sort_by_key(|entry| entry.manifest.name.to_lowercase());
    entries
}

/// Swap a complete, checked folder in. A failed install leaves the old one working.
fn place(root: &Path, staged: tempfile::TempDir, origin: Option<PathBuf>) -> Result<String> {
    let manifest = read_manifest(staged.path())?;
    anyhow::ensure!(staged.path().join(&manifest.main).is_file(), "{} is missing.", manifest.main);
    data_uri(staged.path(), &manifest.icon)?;
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let target = root.join(&manifest.id);
    let old = tempfile::Builder::new().prefix(".old-").tempdir_in(root)?;
    let had = target.is_dir();
    if had {
        fs::rename(&target, old.path().join("previous"))?;
    }
    if let Err(error) = fs::rename(staged.path(), &target) {
        if had {
            let _ = fs::rename(old.path().join("previous"), &target);
        }
        return Err(error.into());
    }
    let mut state = read_state(root);
    let enabled = state.get(&manifest.id).map_or(true, |old| old.enabled);
    state.insert(manifest.id.clone(), Installed { enabled, folder: origin });
    write_state(root, &state)?;
    Ok(manifest.id)
}
fn staging(root: &Path) -> Result<tempfile::TempDir> {
    fs::create_dir_all(root)?;
    Ok(tempfile::Builder::new().prefix(".new-").tempdir_in(root)?)
}
fn install_folder(root: &Path, source: &Path) -> Result<String> {
    let source = source.canonicalize().context("Choose the extension’s folder.")?;
    read_manifest(&source)?;
    let staged = staging(root)?;
    let (mut files, mut total) = (0, 0);
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        for item in fs::read_dir(source.join(&folder))? {
            let item = item?;
            let relative = folder.join(item.file_name());
            let kind = item.file_type()?;
            let name = relative.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            // Links could point outside the folder. Tooling folders are not part of it.
            if kind.is_symlink() || name.starts_with('.') || name.contains("/.") || name.contains("node_modules") {
                continue;
            }
            if kind.is_dir() {
                folders.push(relative);
                continue;
            }
            if !valid_file(&name) {
                continue;
            }
            let size = item.metadata()?.len();
            files += 1;
            total += size;
            anyhow::ensure!(files <= MAX_FILES, "An extension can have up to {MAX_FILES} files.");
            anyhow::ensure!(size <= MAX_FILE && total <= MAX_TOTAL, "The extension is too large.");
            let target = staged.path().join(&relative);
            fs::create_dir_all(target.parent().context("extension folder")?)?;
            fs::write(target, fs::read(item.path())?)?;
        }
    }
    place(root, staged, Some(source))
}

fn client() -> Result<reqwest::blocking::Client> {
    Ok(reqwest::blocking::Client::builder()
        .user_agent(crate::product::provider_user_agent())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}
fn download(client: &reqwest::blocking::Client, path: &str, limit: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let response = client
        .get(format!("{MARKETPLACE}/{path}"))
        .send()
        .context("Couldn’t reach the extension marketplace. Check your connection.")?;
    anyhow::ensure!(response.status().is_success(), "The extension marketplace answered with an error ({}).", response.status().as_u16());
    let mut bytes = Vec::new();
    response.take(limit + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(bytes.len() as u64 <= limit, "A marketplace file is too large.");
    Ok(bytes)
}
/// One bad listing must not hide the others.
fn parse_index(bytes: &[u8]) -> Result<Vec<Listing>> {
    let index: Index = serde_json::from_slice(bytes).context("The extension marketplace list could not be read.")?;
    anyhow::ensure!(index.version == 1, "Update musicOS to use the extension marketplace.");
    Ok(index
        .extensions
        .into_iter()
        .filter_map(|value| serde_json::from_value::<Listing>(value).ok())
        .filter(|listing| {
            listing.manifest.check().is_ok()
                && (1..=MAX_FILES).contains(&listing.files.len())
                && listing.files.iter().all(|file| valid_file(&file.path) && file.sha256.len() == 64)
                && listing.icon_image.as_deref().map_or(true, |uri| uri.starts_with("data:image/"))
        })
        .collect())
}
fn marketplace() -> Result<Vec<Listing>> {
    parse_index(&download(&client()?, "index.json", MAX_INDEX)?)
}
fn verify(file: &RemoteFile, bytes: &[u8]) -> Result<()> {
    anyhow::ensure!(
        format!("{:x}", Sha256::digest(bytes)) == file.sha256.to_ascii_lowercase(),
        "The download didn’t match the marketplace. Try again in a few minutes."
    );
    Ok(())
}
fn install(root: &Path, id: &str, version: &str) -> Result<String> {
    let client = client()?;
    let listing = parse_index(&download(&client, "index.json", MAX_INDEX)?)?
        .into_iter()
        .find(|listing| listing.manifest.id == id)
        .context("This extension is no longer in the marketplace.")?;
    // The person agreed to the permissions of the version on screen.
    anyhow::ensure!(listing.manifest.version == version, "This extension was just updated. Refresh the marketplace to see what changed.");
    let staged = staging(root)?;
    let mut total = 0;
    for file in &listing.files {
        let bytes = download(&client, &format!("extensions/{id}/{}", file.path), MAX_FILE)?;
        verify(file, &bytes)?;
        total += bytes.len() as u64;
        anyhow::ensure!(total <= MAX_TOTAL, "The extension is too large.");
        let target = staged.path().join(&file.path);
        fs::create_dir_all(target.parent().context("extension folder")?)?;
        fs::write(target, bytes)?;
    }
    anyhow::ensure!(read_manifest(staged.path())? == listing.manifest, "The extension doesn’t match its marketplace listing.");
    place(root, staged, None)
}

fn storage_path(root: &Path, id: &str) -> PathBuf {
    root.join("storage").join(format!("{id}.json"))
}
fn installed_id(root: &Path, request: &Request) -> Result<String> {
    let id = request.id.clone().context("Choose an extension.")?;
    anyhow::ensure!(valid_id(&id) && read_state(root).contains_key(&id), "This extension is not installed.");
    Ok(id)
}
/// Text files an extension may save or open, always at a place the person just chose.
const SHARED_TYPES: [&str; 6] = ["mmod", "json", "txt", "csv", "md", "lrc"];
const MAX_SHARED: u64 = 4 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct FileRequest {
    path: PathBuf,
    /// The text to save. Without it, the file is read.
    text: Option<String>,
}
pub fn file(request: FileRequest) -> Result<Option<String>> {
    let kind = request.path.extension().and_then(|value| value.to_str()).unwrap_or_default().to_ascii_lowercase();
    anyhow::ensure!(SHARED_TYPES.contains(&kind.as_str()), "Extensions can’t use .{kind} files.");
    if let Some(text) = request.text {
        anyhow::ensure!(text.len() as u64 <= MAX_SHARED, "This file is too large.");
        fs::write(&request.path, text).context("The file could not be saved.")?;
        return Ok(None);
    }
    anyhow::ensure!(fs::metadata(&request.path).context("The file could not be opened.")?.len() <= MAX_SHARED, "This file is too large.");
    Ok(Some(String::from_utf8(fs::read(&request.path)?).ok().context("This file isn’t text.")?))
}
/// Whether an enabled extension holds this permission.
pub fn allows(permission: &str) -> bool {
    allows_in(&root(), permission)
}
fn allows_in(root: &Path, permission: &str) -> bool {
    read_state(root).iter().any(|(id, installed)| {
        installed.enabled && read_manifest(&root.join(id)).is_ok_and(|manifest| manifest.permissions.iter().any(|held| held == permission))
    })
}
pub fn execute(request: Request) -> Result<serde_json::Value> {
    execute_in(&root(), request)
}
fn execute_in(root: &Path, request: Request) -> Result<serde_json::Value> {
    match request.action.as_str() {
        "list" => {}
        "marketplace" => return Ok(serde_json::json!({"marketplace": marketplace()?})),
        "install" => {
            let id = request.id.as_deref().filter(|id| valid_id(id)).context("Choose an extension.")?;
            install(root, id, request.version.as_deref().unwrap_or_default())?;
        }
        "install_folder" => {
            install_folder(root, request.path.as_deref().context("Choose the extension’s folder.")?)?;
        }
        "reload" => {
            let id = installed_id(root, &request)?;
            let folder = read_state(root).remove(&id).and_then(|installed| installed.folder);
            let folder = folder.context("Only extensions added from a folder can be reloaded.")?;
            anyhow::ensure!(read_manifest(&folder)?.id == id, "The folder now contains a different extension.");
            install_folder(root, &folder)?;
        }
        "enable" => {
            let id = installed_id(root, &request)?;
            let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let mut state = read_state(root);
            if let Some(installed) = state.get_mut(&id) {
                installed.enabled = request.enabled.unwrap_or(true);
            }
            write_state(root, &state)?;
        }
        "remove" => {
            let id = installed_id(root, &request)?;
            let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let mut state = read_state(root);
            state.remove(&id);
            write_state(root, &state)?;
            let _ = fs::remove_file(storage_path(root, &id));
            let folder = root.join(&id);
            if folder.is_dir() {
                fs::remove_dir_all(folder)?;
            }
        }
        "source" => {
            let folder = root.join(installed_id(root, &request)?);
            let manifest = read_manifest(&folder)?;
            return Ok(serde_json::json!({"source": fs::read_to_string(folder.join(manifest.main))?}));
        }
        "compiled" => {
            let id = installed_id(root, &request)?;
            let code = request.code.context("The compiled extension is missing.")?;
            anyhow::ensure!(code.len() as u64 <= MAX_FILE * 2, "The compiled extension is too large.");
            fs::write(root.join(id).join(COMPILED), code)?;
        }
        "storage_read" => {
            let id = installed_id(root, &request)?;
            let values: serde_json::Map<_, _> =
                fs::read(storage_path(root, &id)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
            return Ok(serde_json::json!({"values": values}));
        }
        "storage_write" => {
            let id = installed_id(root, &request)?;
            let values = request.values.unwrap_or_default();
            anyhow::ensure!(serde_json::to_vec(&values)?.len() <= MAX_STORAGE, "An extension can store up to 1 MB.");
            let path = storage_path(root, &id);
            fs::create_dir_all(path.parent().context("storage folder")?)?;
            let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            musicos_desktop::storage::atomic_write_json(&path, &values)?;
            return Ok(serde_json::json!({}));
        }
        _ => anyhow::bail!("Unknown extension request"),
    }
    Ok(serde_json::json!({"extensions": list(root)}))
}

type Reply = tauri::http::Response<Vec<u8>>;
fn reply(status: u16, kind: &str, body: Vec<u8>) -> Reply {
    tauri::http::Response::builder()
        .status(status)
        .header("Content-Type", kind)
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        // Frames have no origin of their own, which fonts need permission for.
        .header("Access-Control-Allow-Origin", "*")
        .body(body)
        .unwrap_or_default()
}
fn policy(manifest: &Manifest, nonce: &str) -> String {
    let own = "extension: http://extension.localhost";
    let hosts: String = manifest.hosts.iter().map(|host| format!(" https://{host}")).collect();
    let connect = if hosts.is_empty() { " 'none'" } else { &hosts };
    format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline' {own}; img-src data: blob: {own}{hosts}; \
         media-src data: blob:{hosts}; font-src data: {own}; connect-src{connect}; form-action 'none'; base-uri 'none'"
    )
}
/// Script text must not be able to close its own element.
fn inline(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let closes = tail.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("</script"));
        out.push_str(if closes || tail.starts_with("<!--") { "<\\" } else { "<" });
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}
fn frame(root: &Path, id: &str) -> Result<Reply> {
    let folder = root.join(id);
    let manifest = read_manifest(&folder)?;
    let main = if manifest.main.ends_with(".ts") { COMPILED } else { &manifest.main };
    let code = fs::read_to_string(folder.join(main))?;
    let nonce = base64::engine::general_purpose::STANDARD.encode(rand::random::<[u8; 16]>());
    let theme = if manifest.theme == "app" { include_str!("extension_frame/theme.css") } else { "" };
    let page = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">\
         <style>{theme}</style><script nonce=\"{nonce}\">{}</script></head><body>\
         <script type=\"module\" nonce=\"{nonce}\">{}\n</script></body></html>",
        include_str!("extension_frame/sdk.js"),
        inline(&code),
    );
    let mut response = reply(200, "text/html; charset=utf-8", page.into_bytes());
    response.headers_mut().insert("Content-Security-Policy", policy(&manifest, &nonce).parse()?);
    Ok(response)
}
/// `/<id>/` is the frame. `/<id>/<file>` is a file beside it. `/_app/font` is the app's font.
pub fn serve(path: &str) -> Reply {
    serve_in(&root(), path)
}
fn serve_in(root: &Path, path: &str) -> Reply {
    let path = path.trim_start_matches('/');
    if path == "_app/font" {
        return reply(200, "font/ttf", include_bytes!("../../assets/fonts/Figtree-Variable.ttf").to_vec());
    }
    let missing = || reply(404, "text/plain", b"Not found".to_vec());
    let Some((id, file)) = path.split_once('/') else { return missing() };
    let state = read_state(root);
    if !valid_id(id) || !state.get(id).is_some_and(|installed| installed.enabled) {
        return missing();
    }
    if file.is_empty() {
        return frame(root, id).unwrap_or_else(|_| missing());
    }
    if !valid_file(file) {
        return missing();
    }
    let kind = image_type(file).unwrap_or(match file.rsplit('.').next() {
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        _ => "text/plain",
    });
    fs::read(root.join(id).join(file)).map(|bytes| reply(200, kind, bytes)).unwrap_or_else(|_| missing())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn manifest(extra: &str) -> String {
        format!(
            r##"{{"id":"test-panel","name":"Test","version":"1.0.0","author":"Me","description":"A test","icon":{{"name":"Song","color":"#e8467c"}}{extra}}}"##
        )
    }
    fn source(extra: &str, main: &str, code: &str) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("manifest.json"), manifest(extra)).unwrap();
        fs::write(folder.path().join(main), code).unwrap();
        folder
    }
    fn request(action: &str) -> Request {
        Request { action: action.into(), id: Some("test-panel".into()), ..Default::default() }
    }
    fn body(response: &Reply) -> String {
        String::from_utf8_lossy(response.body()).into_owned()
    }

    #[test]
    fn an_icon_is_required_and_must_be_an_image_or_a_colored_icon() {
        let parse = |icon: &str| {
            let text = manifest("").replace(r##"{"name":"Song","color":"#e8467c"}"##, icon);
            serde_json::from_str::<Manifest>(&text).map_err(anyhow::Error::from).and_then(|m| m.check())
        };
        assert!(parse(r#""icon.png""#).is_ok());
        assert!(parse(r##"{"name":"Song","color":"#00ff00"}"##).is_ok());
        for bad in ["null", "true", r#""icon.exe""#, r#""../icon.png""#, r#"{"name":"Song"}"#, r#"{"name":"Song","color":"red"}"#] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(serde_json::from_str::<Manifest>(&manifest("").replace(r##","icon":{"name":"Song","color":"#e8467c"}"##, "")).is_err());
    }
    #[test]
    fn paths_and_websites_stay_inside_their_limits() {
        for good in ["main.ts", "assets/a_b-c@2x.png"] {
            assert!(valid_file(good), "{good}");
        }
        for bad in ["../main.js", "/etc/x.txt", "a//b.js", ".compiled.js", "a/.x.js", "run.sh", "a\\b.js", "C:x.js", ""] {
            assert!(!valid_file(bad), "{bad}");
        }
        assert!(valid_host("api.example.com"));
        for bad in ["localhost", "ipc.localhost", "127.0.0.1", "[::1]", "*.example.com", "example.com:80", "a.com; script-src *", "router.local", "Example.com"] {
            assert!(!valid_host(bad), "{bad}");
        }
        assert!(!valid_id("../x") && !valid_id("A-b") && !valid_id("a") && valid_id("lyric-cards"));
    }
    #[test]
    fn folder_install_runs_disables_reloads_and_removes() {
        let root = tempfile::tempdir().unwrap();
        let code = "const a = '</script><b>'; // <!-- <script>";
        let folder = source(r#","hosts":["api.example.com"]"#, "main.js", code);
        fs::write(folder.path().join("run.sh"), "no").unwrap();
        let add = Request { action: "install_folder".into(), path: Some(folder.path().into()), ..Default::default() };
        let listed = execute_in(root.path(), add).unwrap();
        assert_eq!(listed["extensions"][0]["enabled"], true);
        assert!(!root.path().join("test-panel/run.sh").exists());

        let page = serve_in(root.path(), "/test-panel/");
        assert_eq!(page.status(), 200);
        let csp = page.headers()["Content-Security-Policy"].to_str().unwrap().to_owned();
        assert!(csp.contains("default-src 'none'") && csp.contains("connect-src https://api.example.com;"));
        assert!(!csp.contains("script-src 'unsafe") && !csp.contains("ipc"));
        assert_eq!(body(&page).matches("</script>").count(), 2);
        assert_eq!(serve_in(root.path(), "/test-panel/../state.json").status(), 404);
        assert_eq!(serve_in(root.path(), "/_app/font").status(), 200);

        let write = Request { values: serde_json::json!({"a": 1}).as_object().cloned(), ..request("storage_write") };
        execute_in(root.path(), write).unwrap();
        assert_eq!(execute_in(root.path(), request("storage_read")).unwrap()["values"]["a"], 1);

        fs::write(folder.path().join("main.js"), "changed()").unwrap();
        execute_in(root.path(), request("reload")).unwrap();
        assert!(body(&serve_in(root.path(), "/test-panel/")).contains("changed()"));
        execute_in(root.path(), Request { enabled: Some(false), ..request("enable") }).unwrap();
        assert_eq!(serve_in(root.path(), "/test-panel/").status(), 404);
        // An update keeps the choice to have it off.
        execute_in(root.path(), request("reload")).unwrap();
        assert_eq!(execute_in(root.path(), request("list")).unwrap()["extensions"][0]["enabled"], false);
        execute_in(root.path(), request("remove")).unwrap();
        assert!(!root.path().join("test-panel").exists() && !storage_path(root.path(), "test-panel").exists());
        assert!(execute_in(root.path(), request("storage_read")).is_err());
        assert!(folder.path().join("main.js").exists());
    }
    #[test]
    fn extension_files_are_small_text_of_known_kinds() {
        let root = tempfile::tempdir().unwrap();
        let at = |name: &str, text: Option<&str>| file(FileRequest { path: root.path().join(name), text: text.map(Into::into) });
        at("song.MMOD", Some("{}")).unwrap();
        assert_eq!(at("song.MMOD", None).unwrap().as_deref(), Some("{}"));
        for name in ["run.command", "app.sh", "noext", "page.html"] {
            assert!(at(name, Some("x")).is_err() && !root.path().join(name).exists());
        }
        fs::write(root.path().join("bad.json"), [0xff, 0xfe]).unwrap();
        fs::write(root.path().join("big.json"), vec![b' '; MAX_SHARED as usize + 1]).unwrap();
        assert!(at("bad.json", None).is_err() && at("big.json", None).is_err() && at("none.json", None).is_err());
    }
    #[test]
    fn song_edits_need_an_enabled_extension_that_asked_for_them() {
        let root = tempfile::tempdir().unwrap();
        let folder = source(r#","permissions":["song-edits"]"#, "main.js", "1");
        let id = install_folder(root.path(), folder.path()).unwrap();
        assert!(allows_in(root.path(), "song-edits") && !allows_in(root.path(), "lyrics"));
        execute_in(root.path(), Request { id: Some(id), enabled: Some(false), ..request("enable") }).unwrap();
        assert!(!allows_in(root.path(), "song-edits"));
    }
    #[test]
    fn typescript_waits_for_the_interface_to_compile_it() {
        let root = tempfile::tempdir().unwrap();
        let folder = source(r#","main":"main.ts""#, "main.ts", "const a: number = 1;");
        let add = || Request { action: "install_folder".into(), path: Some(folder.path().into()), ..Default::default() };
        assert_eq!(execute_in(root.path(), add()).unwrap()["extensions"][0]["needs_compile"], true);
        assert_eq!(serve_in(root.path(), "/test-panel/").status(), 404);
        assert_eq!(execute_in(root.path(), request("source")).unwrap()["source"], "const a: number = 1;");
        let done = execute_in(root.path(), Request { code: Some("const a = 1;".into()), ..request("compiled") }).unwrap();
        assert_eq!(done["extensions"][0]["needs_compile"], false);
        assert!(body(&serve_in(root.path(), "/test-panel/")).contains("const a = 1;"));
        // New source is compiled again.
        assert_eq!(execute_in(root.path(), add()).unwrap()["extensions"][0]["needs_compile"], true);
    }
    #[test]
    fn a_failed_install_keeps_the_working_version() {
        let root = tempfile::tempdir().unwrap();
        install_folder(root.path(), source("", "main.js", "good()").path()).unwrap();
        assert!(install_folder(root.path(), source("", "other.js", "bad()").path()).is_err());
        assert!(body(&serve_in(root.path(), "/test-panel/")).contains("good()"));
        let leftovers = fs::read_dir(root.path()).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with('.')).count();
        assert_eq!(leftovers, 0);
    }
    #[test]
    fn marketplace_lists_skip_bad_entries_and_downloads_are_verified() {
        let hash = format!("{:x}", Sha256::digest(b"hello"));
        let entry = |file: &str| {
            let mut value: serde_json::Value = serde_json::from_str(&manifest("")).unwrap();
            value["files"] = serde_json::json!([{"path": file, "sha256": hash}]);
            value
        };
        let index = serde_json::json!({"version": 1, "extensions": [entry("main.js"), entry("../main.js"), {"id": "broken"}]});
        let listings = parse_index(&serde_json::to_vec(&index).unwrap()).unwrap();
        assert_eq!(listings.len(), 1);
        assert!(verify(&listings[0].files[0], b"hello").is_ok());
        assert!(verify(&listings[0].files[0], b"hello!").is_err());
        assert!(parse_index(br#"{"version":2,"extensions":[]}"#).is_err());
    }
}
