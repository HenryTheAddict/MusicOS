use anyhow::{ensure, Context, Result};
use musicos_desktop::{local::{LibraryRepository, LocalLibraryRepository, smart_playlists::SmartPlaylistDef}, storage::{atomic_write_json}};
use serde::{Deserialize, Serialize};
use std::path::Path;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Spark { pub id: String, pub definition: SmartPlaylistDef }
#[derive(Serialize)]
pub struct Collection { pub updated_at:i64, #[serde(skip_serializing_if="Option::is_none")] pub last_added_order:Option<i64>, pub id: String, pub name: String, pub track_ids: Vec<i64>, pub spark: Option<SmartPlaylistDef>, pub kind: String, pub description: String, pub artwork: Option<String>, pub artwork_choice: Option<String>, pub target_count: Option<usize> }
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request { pub action: String, pub id: Option<String>, pub name: Option<String>, pub track_ids: Option<Vec<i64>>, pub definition: Option<SmartPlaylistDef>, pub description: Option<String>, pub artwork_choice: Option<String>, pub target_count: Option<usize> }
pub(crate) fn presentation(repo:&LocalLibraryRepository)->Result<musicos_init::database::Connection>{
    let connection=musicos_init::database::Connection::open(repo.db_path())?;
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    connection.execute_batch("PRAGMA foreign_keys=ON; CREATE TABLE IF NOT EXISTS desktop_playlist_details_v1 (playlist_id INTEGER PRIMARY KEY REFERENCES playlists(id) ON DELETE CASCADE, description TEXT NOT NULL DEFAULT '', artwork TEXT);")?;
    connection.execute_batch("CREATE TABLE IF NOT EXISTS desktop_collection_art_v1(collection_id TEXT PRIMARY KEY, choice TEXT NOT NULL)")?;
    connection.execute_batch("CREATE TABLE IF NOT EXISTS desktop_collection_modified_v1(id TEXT PRIMARY KEY,updated_at INTEGER NOT NULL)")?;
    Ok(connection)
}
const COVERS:&[&str]=&["Apart","Baltimore","Beach","Biggest","Bird","Cave","Clouds","Crowd","Flamingo","Flock","Hills","Hungry","Lake","Lama","Luck","Monk","Overcast","Pier","Pup","Rocks","SaltyRoads","Sand","Sea","State","Stop","Towers","Vacate","butterfly","poletower","skate","sky","tritower"];
pub(crate) fn validate_cover(choice:&str)->Result<()> {
    ensure!(choice=="collage"||choice=="custom"||COVERS.iter().any(|name|choice==format!("playlist/{name}"))||(1..=9).any(|n|choice==format!("auto/{n}")),"Choose an available collection cover");Ok(())
}
fn cover_choice(repo:&LocalLibraryRepository,id:&str)->Result<Option<String>> {
    use rusqlite::OptionalExtension;
    Ok(presentation(repo)?.query_row("SELECT choice FROM desktop_collection_art_v1 WHERE collection_id=?",[id],|r|r.get(0)).optional()?)
}
fn save_cover(repo:&LocalLibraryRepository,id:&str,choice:&str)->Result<()> {
    validate_cover(choice)?;
    presentation(repo)?.execute("INSERT INTO desktop_collection_art_v1 VALUES (?,?) ON CONFLICT(collection_id) DO UPDATE SET choice=excluded.choice",rusqlite::params![id,choice])?;Ok(())
}
pub(crate) fn spark_path(db: &Path) -> std::path::PathBuf { db.with_extension("sparklists.json") }
pub(crate) fn read_sparks(db: &Path) -> Result<Vec<Spark>> {
    let path=spark_path(db);
    if !path.exists() { return Ok(vec![]); }
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}
pub fn list(repo: &LocalLibraryRepository) -> Result<Vec<Collection>> {
    use std::collections::{HashMap, HashSet};
    let connection = presentation(repo)?;
    let db = musicos_init::database::Db::open(&repo.db_path().to_string_lossy())?;
    let pairs = |sql: &str| -> Result<HashMap<String, String>> {
        Ok(connection.prepare(sql)?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    };
    let covers = pairs("SELECT collection_id,choice FROM desktop_collection_art_v1")?;
    let numbers = |sql: &str| -> Result<HashMap<String, i64>> {
        Ok(connection.prepare(sql)?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    };
    let modified = numbers("SELECT id,updated_at FROM desktop_collection_modified_v1")?;
    let edited = numbers("SELECT 'playlist/'||id,updated_at FROM playlists")?;
    let added = numbers("SELECT 'playlist/'||playlist_id,add_order FROM desktop_playlist_last_add_v1")?;
    let details: HashMap<i64, (String, Option<String>)> = connection
        .prepare("SELECT playlist_id,description,artwork FROM desktop_playlist_details_v1")?
        .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
        .collect::<rusqlite::Result<_>>()?;
    let mut songs = HashMap::<i64, Vec<i64>>::new();
    let mut rows = connection.prepare(
        "SELECT pt.playlist_id,t.id FROM playlist_tracks pt JOIN tracks t ON t.id=pt.track_id WHERE t.deleted_at IS NULL
         ORDER BY pt.playlist_id,pt.position,CASE WHEN t.track_number>0 THEN 0 ELSE 1 END,t.track_number,t.title COLLATE NOCASE",
    )?;
    for row in rows.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
        let (playlist, track) = row?;
        songs.entry(playlist).or_default().push(track);
    }
    let mut sequences = crate::companion_sync::sequences(repo.db_path())?;
    let mut items = Vec::new();
    for playlist in db.get_playlists()? {
        let id = format!("playlist/{}", playlist.id);
        let (description, artwork) = details.get(&playlist.id).cloned().unwrap_or_default();
        let mut track_ids = songs.remove(&playlist.id).unwrap_or_default();
        if let Some((base, ids)) = sequences.remove(&playlist.id) {
            if base == crate::companion_sync::collection_revision(&playlist.name, &track_ids) {
                track_ids = ids;
            }
        }
        items.push(Collection {
            updated_at: 0, last_added_order: added.get(&id).copied(), name: playlist.name, track_ids, spark: None, kind: "manual".into(),
            description, artwork, target_count: None, artwork_choice: covers.get(&id).cloned(), id,
        });
    }
    let sparks = read_sparks(repo.db_path())?;
    if !sparks.is_empty() {
        // Only rules need the whole library.
        let tracks = repo.snapshot(&Default::default())?.tracks;
        for spark in sparks {
            items.push(Collection {
                updated_at: 0, last_added_order: None, name: spark.definition.name.clone(),
                track_ids: spark.definition.evaluate(&tracks).iter().map(|t| t.id).collect(), spark: Some(spark.definition), kind: "rule".into(),
                description: String::new(), artwork: None, target_count: None, artwork_choice: covers.get(&spark.id).cloned(), id: spark.id,
            });
        }
    }
    let audio = crate::audio_collections::list(repo.db_path())?;
    if !audio.is_empty() {
        let hidden = connection
            .prepare("SELECT id FROM tracks WHERE deleted_at IS NOT NULL")?
            .query_map([], |row| row.get::<_, i64>(0))?
            .collect::<rusqlite::Result<HashSet<_>>>()?;
        for mut item in audio {
            item.track_ids.retain(|id| !hidden.contains(id));
            items.push(Collection {
                updated_at: item.updated_at, last_added_order: None, id: item.id, name: item.name, track_ids: item.track_ids, spark: None,
                kind: "audio".into(), description: item.description, artwork: None, target_count: Some(item.generation.target_count),
                artwork_choice: Some(item.artwork_choice),
            });
        }
    }
    for item in &mut items {
        let created = item.id.split('/').next_back().and_then(|v| v.parse::<i128>().ok()).filter(|v| *v > 1_000_000_000_000).map_or(0, |v| (v / 1_000_000_000) as i64);
        let manual = edited.get(&item.id).copied().unwrap_or(0);
        item.updated_at = item.updated_at.max(modified.get(&item.id).copied().unwrap_or(manual.max(created)));
    }
    Ok(items)
}
/// Two playlists cannot share a name, so say so instead of quietly reusing the other one.
fn free_name(repo: &LocalLibraryRepository, name: &str, own: Option<i64>) -> Result<()> {
    let db = musicos_init::database::Db::open(&repo.db_path().to_string_lossy())?;
    ensure!(!db.get_playlists()?.iter().any(|p| p.name == name && Some(p.id) != own), "You already have a playlist named “{name}”. Choose another name.");
    Ok(())
}
fn valid_name(name: &str) -> Result<&str> { let name=name.trim(); ensure!(!name.is_empty() && name.chars().count()<=120,"Use a name between 1 and 120 characters"); Ok(name) }
pub fn file_action(repo:&LocalLibraryRepository,action:&str,id:Option<&str>,path:&Path)->Result<serde_json::Value>{
    if action=="import" {
        ensure!(path.extension().and_then(|v|v.to_str()).is_some_and(|v|v.eq_ignore_ascii_case("m3u")||v.eq_ignore_ascii_case("m3u8")),"Choose an M3U or M3U8 playlist");
        ensure!(std::fs::metadata(path)?.len()<=10*1024*1024,"Playlist file is too large");
        let result=musicos_desktop::local::playlists::import_m3u(repo,path)?;
        return Ok(serde_json::json!({"items":list(repo)?,"missing":result.missing,"imported":result.imported}));
    }
    let id=id.and_then(|s|s.strip_prefix("playlist/")).and_then(|s|s.parse::<i64>().ok()).ok_or_else(||anyhow::anyhow!("Choose a manual playlist"))?;
    ensure!(repo.playlists()?.iter().any(|p|p.id==id),"Playlist no longer exists");
    match action {
        "export"=>musicos_desktop::local::playlists::export_m3u(repo,id,path)?,
        "artwork"=>{
            use sha2::{Digest,Sha256};
            ensure!(std::fs::metadata(path)?.len()<=20*1024*1024,"Choose artwork smaller than 20 MB");
            let mut reader=image::io::Reader::open(path)?.with_guessed_format()?;
            let mut limits=image::io::Limits::default();limits.max_alloc=Some(96*1024*1024);limits.max_image_width=Some(8192);limits.max_image_height=Some(8192);reader.limits(limits);
            let image=reader.decode()?.thumbnail(1200,1200);
            let dir=repo.db_path().parent().unwrap_or(Path::new(".")).join("playlist-artwork");std::fs::create_dir_all(&dir)?;
            let mut bytes=std::io::Cursor::new(Vec::new());image.write_to(&mut bytes,image::ImageOutputFormat::Png)?;
            let target=dir.join(format!("{:x}.png",Sha256::digest(bytes.get_ref())));
            if !target.exists(){let pending=target.with_extension(format!("{}.pending",std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));std::fs::write(&pending,bytes.get_ref())?;std::fs::rename(pending,&target)?;}
            presentation(repo)?.execute("INSERT INTO desktop_playlist_details_v1 (playlist_id,artwork) VALUES (?1,?2) ON CONFLICT(playlist_id) DO UPDATE SET artwork=excluded.artwork",rusqlite::params![id,target.to_string_lossy()])?;
        },
        _=>anyhow::bail!("Unknown playlist file action"),
    }
    if action=="artwork" {save_cover(repo,&format!("playlist/{id}"),"custom")?;}
    Ok(serde_json::json!({"items":list(repo)?,"missing":[],"imported":0}))
}
pub fn change(repo: &LocalLibraryRepository, request: Request) -> Result<Vec<Collection>> {
    let current=list(repo)?;
    if request.id.as_deref().is_some_and(|id|id.starts_with("audio/")) {
        ensure!(matches!(request.action.as_str(),"rename"|"describe"|"cover"|"delete"|"length"),"Refresh this audio Sparklist rather than editing its generated membership");
        if request.action=="length" {crate::audio_collections::set_length(repo.db_path(),request.id.as_deref().unwrap(),request.target_count.context("Choose a length")?)?;} else {crate::audio_collections::edit(repo.db_path(),request.id.as_deref().unwrap(),request.name.as_deref(),request.description.as_deref(),request.artwork_choice.as_deref(),request.action=="delete")?;}
    } else if request.action=="cover" {
        let id=request.id.as_deref().unwrap_or("");ensure!(current.iter().any(|c|c.id==id),"Collection no longer exists");
        save_cover(repo,id,request.artwork_choice.as_deref().context("Choose a cover")?)?;
    } else if request.action=="create_spark" || request.action=="update_spark" || (request.action=="delete" && request.id.as_deref().unwrap_or("").starts_with("spark/")) {
        let mut sparks=read_sparks(repo.db_path())?;
        if request.action=="delete" { ensure!(sparks.iter().any(|s|Some(&s.id)==request.id.as_ref()),"Sparklist no longer exists"); sparks.retain(|s|Some(&s.id)!=request.id.as_ref()); }
        else {
            let mut definition=request.definition.ok_or_else(||anyhow::anyhow!("Choose Sparklist rules"))?;
            definition.name=valid_name(&definition.name)?.to_owned();
            ensure!(!definition.rules.is_empty() && definition.rules.len()<=20,"Add between 1 and 20 rules");
            ensure!(definition.limit.is_none_or(|n|n>0 && n<=100000),"Invalid song limit");
            use musicos_desktop::local::smart_playlists::{SmartRuleField as F, SmartRuleOp as O};
            for rule in &definition.rules {
                ensure!(rule.value.chars().count()<=512,"Rule value too long");
                match rule.field {
                    F::Favorited=>ensure!(rule.op==O::IsTrue,"Use is_true for favorites"),
                    F::Genre|F::Artist|F::Album=>ensure!(matches!(rule.op,O::Contains|O::Equals)&&!rule.value.trim().is_empty(),"Choose a text match and enter a value"),
                    _=>ensure!(matches!(rule.op,O::Equals|O::GreaterThan|O::LessThan)&&rule.value.trim().parse::<i64>().is_ok(),"Choose a numeric comparison and enter a number"),
                }
            }
            if request.action=="update_spark" { let spark=sparks.iter_mut().find(|s|Some(&s.id)==request.id.as_ref()).ok_or_else(||anyhow::anyhow!("Sparklist no longer exists"))?; spark.definition=definition; }
            else { let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos(); sparks.push(Spark {id:format!("spark/{stamp}"),definition}); }
        }
        atomic_write_json(&spark_path(repo.db_path()),&sparks)?;
    } else if request.action=="create" {
        if let Some(choice)=&request.artwork_choice {validate_cover(choice)?;}
        let ids=request.track_ids.unwrap_or_default();
        let known=repo.snapshot(&Default::default())?.tracks.into_iter().map(|t|t.id).collect::<std::collections::HashSet<_>>();
        ensure!(ids.iter().all(|id|known.contains(id)),"Some selected songs no longer exist");
        let name=valid_name(request.name.as_deref().unwrap_or(""))?;
        // Creation is undone if adding songs fails, which must never touch an existing playlist.
        free_name(repo,name,None)?;
        let playlist=repo.create_playlist(name)?;
        if let Err(error)=repo.add_tracks(playlist.id,&ids){repo.delete_playlist(playlist.id)?;return Err(error);}
        let choice=request.artwork_choice.unwrap_or_else(||format!("playlist/{}",COVERS[(playlist.id as usize)%COVERS.len()]));
        if let Err(error)=save_cover(repo,&format!("playlist/{}",playlist.id),&choice) {repo.delete_playlist(playlist.id)?;return Err(error);}
    } else {
        let collection=current.iter().find(|c|Some(&c.id)==request.id.as_ref()).ok_or_else(||anyhow::anyhow!("Playlist no longer exists"))?;
        ensure!(collection.spark.is_none(),"Edit Sparklist rules instead of individual songs");
        let id=collection.id.strip_prefix("playlist/").unwrap_or("").parse::<i64>()?;
        match request.action.as_str() {
            "rename"=>{let name=valid_name(request.name.as_deref().unwrap_or(""))?;if name!=collection.name{free_name(repo,name,Some(id))?;repo.rename_playlist(id,name)?;}},
            "describe"=>{let value=request.description.unwrap_or_default();ensure!(value.chars().count()<=2000,"Use a description under 2,000 characters");presentation(repo)?.execute("INSERT INTO desktop_playlist_details_v1 (playlist_id,description) VALUES (?1,?2) ON CONFLICT(playlist_id) DO UPDATE SET description=excluded.description",rusqlite::params![id,value])?;},
            "delete"=>{repo.delete_playlist(id)?;presentation(repo)?.execute("DELETE FROM desktop_collection_art_v1 WHERE collection_id=?",[&collection.id])?;},
            "add"|"remove"|"reorder"=>{
                let ids=request.track_ids.unwrap_or_default();
                ensure!(ids.len()<=10000,"Select up to 10,000 songs");
                let db=musicos_init::database::Db::open(&repo.db_path().to_string_lossy())?;
                ensure!(ids.iter().all(|id|db.get_track_by_id(*id).ok().flatten().is_some()),"A selected song no longer exists");
                match request.action.as_str() { "add"=>repo.add_tracks(id,&ids)?,"remove"=>repo.remove_tracks(id,&ids)?,_=>{
                    let sorted=|ids:&[i64]|{let mut ids=ids.to_vec();ids.sort_unstable();ids};
                    ensure!(sorted(&ids)==sorted(&collection.track_ids),"This playlist changed while you were moving songs. Try again.");
                    let mut seen=std::collections::HashSet::new();
                    let unique=ids.iter().copied().filter(|id|seen.insert(*id)).collect::<Vec<_>>();
                    repo.reorder_tracks(id,&unique)?;
                    if unique.len()<ids.len(){crate::companion_sync::save_sequence(repo.db_path(),id,&collection.name,&unique,&ids)?;}
                } }
            },
            _=>anyhow::bail!("Unknown playlist action"),
        }
    }
    let mut next=list(repo)?;
    let presentation=presentation(repo)?;
    for item in &mut next {if current.iter().find(|old|old.id==item.id).is_none_or(|old|serde_json::to_value(old).ok()!=serde_json::to_value(&*item).ok()) {
        item.updated_at=item.updated_at.max(presentation.query_row("INSERT INTO desktop_collection_modified_v1 VALUES (?,unixepoch()) ON CONFLICT(id) DO UPDATE SET updated_at=excluded.updated_at RETURNING updated_at",[&item.id],|r|r.get(0))?);
    }}
    Ok(next)
}
#[cfg(test)] mod tests {
    use super::*;

    #[test] fn built_in_covers_are_persisted_without_overwriting_custom_artwork() {
        let dir=tempfile::tempdir().unwrap();let repo=LocalLibraryRepository::new(dir.path().join("library.sqlite"),dir.path().join("media"));repo.ensure_ready().unwrap();
        let items=change(&repo,Request{action:"create".into(),name:Some("Cover test".into()),artwork_choice:Some("playlist/Lake".into()),..Default::default()}).unwrap();let id=items[0].id.clone();
        assert_eq!(list(&repo).unwrap()[0].artwork_choice.as_deref(),Some("playlist/Lake"));
        let bad=change(&repo,Request{action:"cover".into(),id:Some(id.clone()),artwork_choice:Some("playlist/not-real".into()),..Default::default()});assert!(bad.is_err());assert_eq!(list(&repo).unwrap()[0].artwork_choice.as_deref(),Some("playlist/Lake"));
        let art=dir.path().join("art.png");image::RgbImage::from_pixel(4,4,image::Rgb([10,20,30])).save(&art).unwrap();file_action(&repo,"artwork",Some(&id),&art).unwrap();
        let custom=list(&repo).unwrap()[0].artwork.clone();assert_eq!(list(&repo).unwrap()[0].artwork_choice.as_deref(),Some("custom"));
        change(&repo,Request{action:"cover".into(),id:Some(id.clone()),artwork_choice:Some("collage".into()),..Default::default()}).unwrap();assert_eq!(list(&repo).unwrap()[0].artwork,custom);
        change(&repo,Request{action:"delete".into(),id:Some(id.clone()),..Default::default()}).unwrap();assert!(cover_choice(&repo,&id).unwrap().is_none());
    }
    #[test] fn a_taken_name_is_refused_and_the_existing_playlist_is_untouched() {
        let dir=tempfile::tempdir().unwrap();let repo=LocalLibraryRepository::new(dir.path().join("library.sqlite"),dir.path().join("media"));repo.ensure_ready().unwrap();
        let db=musicos_init::database::Db::open(repo.db_path().to_str().unwrap()).unwrap();
        let archive=dir.path().join("archive");std::fs::create_dir_all(&archive).unwrap();let source=db.add_library_source("reference",archive.to_str().unwrap(),"Archive").unwrap();
        let ids=(1..=3).map(|n|{let song=archive.join(format!("{n}.mp3"));std::fs::write(&song,b"fixture").unwrap();let id=db.insert_track(song.to_str().unwrap(),&format!("Song {n}"),"Artist","Album",n,1,1).unwrap();db.assign_track_source(id,source.id).unwrap();id}).collect::<Vec<_>>();
        let make=|name:&str,ids:Vec<i64>|Request{action:"create".into(),name:Some(name.into()),track_ids:Some(ids),..Default::default()};
        let first=change(&repo,make("Night",ids[..2].to_vec())).unwrap().remove(0);
        let before=serde_json::to_value(&list(&repo).unwrap()).unwrap();
        for attempt in [make("Night",vec![ids[2]]),make(" Night ",vec![])] {
            assert!(change(&repo,attempt).err().unwrap().to_string().contains("already have a playlist"));
        }
        assert_eq!(serde_json::to_value(list(&repo).unwrap()).unwrap(),before);
        let run=change(&repo,make("Run",vec![])).unwrap().into_iter().find(|c|c.name=="Run").unwrap();
        let rename=|name:&str|Request{action:"rename".into(),id:Some(run.id.clone()),name:Some(name.into()),..Default::default()};
        assert!(change(&repo,rename("Night")).err().unwrap().to_string().contains("already have a playlist"));
        change(&repo,rename("Run")).unwrap();
        // A playlist with a repeated song from a phone can still be rearranged.
        let number=first.id.strip_prefix("playlist/").unwrap().parse().unwrap();
        crate::companion_sync::save_sequence(repo.db_path(),number,"Night",&ids[..2],&[ids[0],ids[1],ids[0]]).unwrap();
        let moved=change(&repo,Request{action:"reorder".into(),id:Some(first.id.clone()),track_ids:Some(vec![ids[1],ids[0],ids[0]]),..Default::default()}).unwrap();
        assert_eq!(moved.iter().find(|c|c.id==first.id).unwrap().track_ids,[ids[1],ids[0],ids[0]]);
        // Importing a file never merges into a playlist that happens to share its name.
        let file=archive.join("Night.m3u");std::fs::write(&file,b"#EXTM3U\n3.mp3\ncaf\xe9.mp3\n").unwrap();
        let result=file_action(&repo,"import",None,&file).unwrap();
        assert_eq!((result["imported"].as_u64(),result["missing"].as_array().unwrap().len()),(Some(1),1));
        let items=list(&repo).unwrap();
        assert_eq!(items.iter().find(|c|c.name=="Night 2").unwrap().track_ids,[ids[2]]);
        assert_eq!(items.iter().find(|c|c.name=="Night").unwrap().track_ids.len(),3);
    }
    #[test] fn names_are_trimmed_and_required() { assert_eq!(valid_name("  Night drive  ").unwrap(),"Night drive"); assert!(valid_name(" ").is_err()); }
    #[test] fn playlists_and_sparks_survive_reload() {
        let dir=tempfile::tempdir().unwrap(); let repo=LocalLibraryRepository::new(dir.path().join("library.sqlite"),dir.path().join("media")); repo.ensure_ready().unwrap();
        change(&repo,Request{action:"create".into(),id:None,name:Some(" Test ".into()),track_ids:None,definition:None,..Default::default()}).unwrap();
        let definition=musicos_desktop::local::smart_playlists::default_smart_playlists().remove(0);
        change(&repo,Request{action:"create_spark".into(),id:None,name:None,track_ids:None,definition:Some(definition),..Default::default()}).unwrap();
        let items=list(&repo).unwrap(); assert_eq!(items.len(),2); assert_eq!(items[0].name,"Test"); assert!(items[1].spark.is_some());
        assert_eq!(items[0].last_added_order,None);
        let db=musicos_init::database::Db::open(repo.db_path().to_str().unwrap()).unwrap();
        let archive=dir.path().join("archive");std::fs::create_dir_all(&archive).unwrap();let a_path=archive.join("a.flac"); let b_path=archive.join("b.flac"); std::fs::write(&a_path,b"fixture").unwrap(); std::fs::write(&b_path,b"fixture").unwrap();
        let a=db.insert_track(a_path.to_str().unwrap(),"One","Artist","Album",1,1,20).unwrap();
        let b=db.insert_track(b_path.to_str().unwrap(),"Two","Artist","Album",2,1,30).unwrap();
        let source=db.add_library_source("reference",archive.to_str().unwrap(),"Archive").unwrap();db.assign_track_source(a,source.id).unwrap();db.assign_track_source(b,source.id).unwrap();
        let id=items[0].id.clone();
        let request=|action:&str,ids:Vec<i64>|Request{action:action.into(),id:Some(id.clone()),name:None,track_ids:Some(ids),definition:None,..Default::default()};
        change(&repo,request("add",vec![a,b,a])).unwrap();
        assert_eq!(list(&repo).unwrap()[0].track_ids,vec![a,b]);
        assert_eq!(list(&repo).unwrap()[0].last_added_order,Some(1));
        let second=change(&repo,Request{action:"create".into(),name:Some("Second".into()),track_ids:Some(vec![a]),..Default::default()}).unwrap().into_iter().find(|item|item.name=="Second").unwrap();
        assert_eq!(second.last_added_order,Some(2));
        change(&repo,request("add",vec![b])).unwrap();
        assert_eq!(list(&repo).unwrap().into_iter().find(|item|item.id==id).unwrap().last_added_order,Some(1));
        change(&repo,Request{action:"delete".into(),id:Some(second.id),..Default::default()}).unwrap();
        change(&repo,request("reorder",vec![b,a])).unwrap();
        assert_eq!(list(&repo).unwrap()[0].track_ids,vec![b,a]);
        assert!(change(&repo,request("add",vec![a,999999])).is_err());
        repo.update_source(source.id,false).unwrap();
        change(&repo,request("reorder",vec![a,b])).unwrap();
        assert_eq!(list(&repo).unwrap()[0].track_ids,vec![a,b]);
        change(&repo,Request{action:"describe".into(),id:Some(id.clone()),description:Some("Saved after restarting".into()),..Default::default()}).unwrap();
        let image=dir.path().join("art.png");image::RgbImage::from_pixel(8,8,image::Rgb([120,50,80])).save(&image).unwrap();
        file_action(&repo,"artwork",Some(&id),&image).unwrap();
        std::fs::remove_file(image).unwrap();
        let reloaded=list(&repo).unwrap();assert_eq!(reloaded[0].description,"Saved after restarting");assert!(Path::new(reloaded[0].artwork.as_ref().unwrap()).is_file());
        assert_eq!(reloaded[0].last_added_order,Some(1));
        let export=dir.path().join("preserved.m3u8");file_action(&repo,"export",Some(&id),&export).unwrap();
        let body=std::fs::read_to_string(&export).unwrap();assert!(body.contains(a_path.to_str().unwrap())&&body.contains(b_path.to_str().unwrap()));
        std::fs::write(&export,format!("{body}{}\n{}\n",a_path.display(),dir.path().join("missing.flac").display())).unwrap();
        let imported=file_action(&repo,"import",None,&export).unwrap();assert_eq!(imported["imported"],2);assert_eq!(imported["missing"].as_array().unwrap().len(),1);
        let latest=list(&repo).unwrap().into_iter().max_by_key(|item|item.last_added_order).unwrap();
        assert_ne!(latest.id,id);
        assert_eq!(latest.track_ids,vec![a,b]);
        change(&repo,request("remove",vec![a])).unwrap();
        assert_eq!(list(&repo).unwrap()[0].track_ids,vec![b]);
        assert!(db.toggle_favorite(b).unwrap());
        let reopened=musicos_init::database::Db::open(repo.db_path().to_str().unwrap()).unwrap();
        assert!(reopened.get_track_by_id(b).unwrap().unwrap().favorited);
    }
}
