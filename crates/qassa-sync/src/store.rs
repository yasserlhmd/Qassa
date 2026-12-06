//! The sync index on one device: which files and settings are shared, the
//! version of each, and the rules that bring another device's versions in.
//!
//! Files stay where the app keeps them. The index remembers each one's
//! stamp, its BLAKE3 hash and the media it points at, and lives in the sync
//! folder with the blobs that arrived from other devices:
//!
//! ```text
//! sync/
//!   index.json   items, what each file looked like when last seen
//!   media/       media other devices sent, named <hash>.<ext>
//!   blobs/       other files as they arrived, before paths were swapped
//!   trash/       projects deleted on another device, kept for undo
//!   staging/     downloads in progress
//! ```

use crate::item::{decide, Decision, Item, MediaRef, Value};
use crate::stamp::{device_tag, Clock, Stamp};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Component, Path, PathBuf};

/// What happens when two devices changed the same thing at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// The later change wins (settings, brand kit).
    LastWins,
    /// Both are kept: the later one under the usual name, the other as
    /// "Name (Device)". A deletion never beats an edit. For projects.
    KeepBoth,
}

/// A folder whose files are shared, such as the brand kit or the projects.
#[derive(Clone, Debug)]
pub struct Collection {
    pub name: String,
    pub dir: PathBuf,
    pub policy: Policy,
    /// File extensions to share, lower case without the dot; empty = all.
    pub extensions: Vec<String>,
    /// Files are JSON that may point at media by absolute path.
    pub media: bool,
    /// How many folder levels below `dir` to look in (0 = only `dir`).
    pub depth: usize,
    /// An emptied folder is the person deleting everything in it (it lives
    /// in the app's own data, not on a drive that could be swapped), so the
    /// deletions are shared like any other. A missing folder is still not.
    pub trust_empty: bool,
}

impl Collection {
    pub fn new(name: &str, dir: impl Into<PathBuf>, policy: Policy) -> Collection {
        Collection { name: name.to_owned(), dir: dir.into(), policy, extensions: vec![], media: false, depth: 2, trust_empty: false }
    }
    pub fn trust_empty(mut self) -> Collection {
        self.trust_empty = true;
        self
    }
    pub fn only(mut self, exts: &[&str]) -> Collection {
        self.extensions = exts.iter().map(|e| e.to_string()).collect();
        self
    }
    pub fn with_media(mut self) -> Collection {
        self.media = true;
        self
    }
    pub fn depth(mut self, depth: usize) -> Collection {
        self.depth = depth;
        self
    }
}

/// A file as last seen on disk: when it changed, its size and the hash of its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Seen {
    mtime: i64,
    size: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Local {
    #[serde(flatten)]
    seen: Seen,
    hash: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    circle: Option<String>,
    #[serde(default)]
    items: BTreeMap<String, Item>,
    /// Shared files by key, as last seen or written.
    #[serde(default)]
    local: BTreeMap<String, Local>,
    /// Media files by path, so a big file is hashed once.
    #[serde(default)]
    known: BTreeMap<String, Local>,
}

/// A blob this device needs from the other one.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Want {
    pub hash: String,
    pub size: u64,
    /// Media keep their extension so players recognise them.
    #[serde(default)]
    pub ext: Option<String>,
}

/// What a sync brought in.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Applied {
    /// Keys whose content changed here.
    pub changed: Vec<String>,
    /// Copies made because two devices changed the same project.
    pub conflicts: Vec<String>,
    /// Changes held back because the file is open here.
    pub waiting: Vec<String>,
}

impl Applied {
    pub fn merge(&mut self, other: Applied) {
        self.changed.extend(other.changed);
        self.conflicts.extend(other.conflicts);
        self.waiting.extend(other.waiting);
    }
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.conflicts.is_empty() && self.waiting.is_empty()
    }
}

pub struct Store {
    dir: PathBuf,
    me: String,
    clock: Clock,
    collections: Vec<Collection>,
    saved: Saved,
    locked: HashSet<String>,
    pending: BTreeMap<String, Item>,
    media_files: HashMap<String, PathBuf>,
}

fn mtime_of(meta: &std::fs::Metadata) -> i64 {
    meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as i64).unwrap_or(0)
}

fn seen(path: &Path) -> Option<Seen> {
    let meta = std::fs::metadata(path).ok()?;
    meta.is_file().then(|| Seen { mtime: mtime_of(&meta), size: meta.len() })
}

/// A BLAKE3 hash as hex: the only thing allowed to name a blob file.
pub fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn hash_file(path: &Path) -> io::Result<String> {
    let mut h = blake3::Hasher::new();
    let mut f = std::fs::File::open(path)?;
    io::copy(&mut f, &mut h)?;
    Ok(h.finalize().to_hex().to_string())
}

/// Writes through a temporary file in the same folder, so readers never see half a file.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("sync-{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// A relative path from another device, refused if it could leave the folder.
fn safe_rel(rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    if rel.is_empty() || p.is_absolute() || rel.contains('\\') {
        return None;
    }
    p.components().all(|c| matches!(c, Component::Normal(_))).then(|| p.to_owned())
}

fn skip_name(name: &str) -> bool {
    name.starts_with('.') || name.ends_with(".tmp") || name.ends_with('~') || name.ends_with(".part")
}

/// Every string in a JSON document that is the absolute path of a file here.
pub fn media_paths(json: &str) -> Vec<String> {
    fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::String(s) => {
                let p = Path::new(s);
                if s.len() > 2 && p.is_absolute() && p.is_file() && !out.contains(s) {
                    out.push(s.clone());
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            serde_json::Value::Object(o) => o.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(json) {
        walk(&v, &mut out);
    }
    out
}

/// Swaps paths in a JSON document (every string equal to a key becomes its value).
pub fn swap_paths(json: &[u8], swaps: &HashMap<String, String>) -> Option<Vec<u8>> {
    fn walk(v: &mut serde_json::Value, swaps: &HashMap<String, String>) {
        match v {
            serde_json::Value::String(s) => {
                if let Some(to) = swaps.get(s.as_str()) {
                    *s = to.clone();
                }
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(|x| walk(x, swaps)),
            serde_json::Value::Object(o) => o.values_mut().for_each(|x| walk(x, swaps)),
            _ => {}
        }
    }
    let mut v: serde_json::Value = serde_json::from_slice(json).ok()?;
    walk(&mut v, swaps);
    serde_json::to_vec_pretty(&v).ok()
}

/// "Trip.qassa" lost to another change made on "Laptop" → "Trip (Laptop).qassa".
pub fn copy_name(rel: &str, device: &str) -> String {
    let device: String = device.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect();
    let device = if device.trim().is_empty() { "other device".to_owned() } else { device.trim().to_owned() };
    let (dir, file) = match rel.rfind('/') {
        Some(i) => (&rel[..=i], &rel[i + 1..]),
        None => ("", rel),
    };
    match file.rfind('.') {
        Some(i) if i > 0 => format!("{dir}{} ({device}){}", &file[..i], &file[i..]),
        _ => format!("{dir}{file} ({device})"),
    }
}

impl Store {
    pub fn open(dir: impl Into<PathBuf>, me: &str, collections: Vec<Collection>) -> io::Result<Store> {
        let dir = dir.into();
        for sub in ["media", "blobs", "trash", "staging"] {
            std::fs::create_dir_all(dir.join(sub))?;
        }
        let saved: Saved = match std::fs::read(dir.join("index.json")) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Saved::default(),
            Err(e) => return Err(e),
        };
        let mut clock = Clock::new(device_tag(me));
        for it in saved.items.values() {
            clock.observe(it.stamp);
        }
        let mut media_files = HashMap::new();
        for e in std::fs::read_dir(dir.join("media"))?.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(hash) = name.split('.').next().filter(|h| h.len() == 64) {
                media_files.insert(hash.to_owned(), e.path());
            }
        }
        // Downloads cut off last time are useless now.
        for e in std::fs::read_dir(dir.join("staging"))?.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
        Ok(Store { dir, me: me.to_owned(), clock, collections, saved, locked: HashSet::new(), pending: BTreeMap::new(), media_files })
    }

    pub fn me(&self) -> &str {
        &self.me
    }
    pub fn dir(&self) -> &Path {
        &self.dir
    }
    pub fn circle(&self) -> Option<&str> {
        self.saved.circle.as_deref()
    }
    pub fn set_circle(&mut self, circle: &str) {
        self.saved.circle = Some(circle.to_owned());
    }
    /// Leaves the circle: nothing syncs until the device is paired again.
    pub fn set_circle_none(&mut self) {
        self.saved.circle = None;
    }

    /// Just joined a group: what this device had before counts as older than
    /// anything the group has, so the group's brand kit and settings win and a
    /// same-named project keeps the group's version under its name (ours is
    /// kept as a copy). Things only this device had still go to the others.
    pub fn yield_to_group(&mut self) {
        self.scan();
        let me = self.me.clone();
        let dev = crate::stamp::device_tag(&me);
        for (k, it) in self.saved.items.iter_mut() {
            if it.by == me && !k.starts_with("devices/") && !k.starts_with("removed/") {
                it.stamp = Stamp { ms: 1, n: 0, dev };
                it.history.clear();
            }
        }
    }

    /// Drops items under a prefix from this device's index only, without
    /// telling anyone (used when leaving, so a later join starts clean).
    pub fn forget_prefix(&mut self, prefix: &str) {
        self.saved.items.retain(|k, _| !k.starts_with(prefix));
    }

    pub fn save(&self) -> io::Result<()> {
        let json = serde_json::to_vec(&self.saved).map_err(io::Error::other)?;
        write_atomically(&self.dir.join("index.json"), &json)
    }

    pub fn items(&self) -> Vec<Item> {
        self.saved.items.values().cloned().collect()
    }
    pub fn item(&self, key: &str) -> Option<&Item> {
        self.saved.items.get(key)
    }

    /// Small shared data such as a setting or a device entry.
    pub fn data(&self, key: &str) -> Option<&serde_json::Value> {
        match &self.saved.items.get(key)?.value {
            Value::Data { value } => Some(value),
            _ => None,
        }
    }

    /// All data items under a prefix such as "devices/".
    pub fn data_under(&self, prefix: &str) -> Vec<(String, serde_json::Value)> {
        self.saved
            .items
            .range(prefix.to_owned()..)
            .take_while(|(k, _)| k.starts_with(prefix))
            .filter_map(|(k, it)| match &it.value {
                Value::Data { value } => Some((k[prefix.len()..].to_owned(), value.clone())),
                _ => None,
            })
            .collect()
    }

    /// Sets a data item; returns false when it already holds that value.
    pub fn put_data(&mut self, key: &str, value: serde_json::Value) -> bool {
        let v = Value::Data { value };
        self.put(key, v)
    }

    fn put(&mut self, key: &str, value: Value) -> bool {
        let stamp = self.clock.tick();
        let item = match self.saved.items.get(key) {
            Some(old) if old.value == value => return false,
            Some(old) => old.next(stamp, &self.me, value),
            None if value.is_gone() => return false,
            None => Item { key: key.to_owned(), stamp, history: vec![], by: self.me.clone(), value },
        };
        self.saved.items.insert(key.to_owned(), item);
        true
    }

    /// A device's name from the shared device list.
    pub fn device_name(&self, id: &str) -> String {
        self.data(&format!("devices/{id}")).and_then(|d| d.get("name")).and_then(|n| n.as_str()).unwrap_or("another device").to_owned()
    }

    fn collection(&self, name: &str) -> Option<&Collection> {
        self.collections.iter().find(|c| c.name == name)
    }

    /// Where a shared file lives here, or None for data or unsafe keys.
    pub fn path_for_key(&self, key: &str) -> Option<PathBuf> {
        let (name, rel) = key.split_once('/')?;
        Some(self.collection(name)?.dir.join(safe_rel(rel)?))
    }

    pub fn key_for_path(&self, path: &Path) -> Option<String> {
        self.collections.iter().find_map(|c| {
            let rel = path.strip_prefix(&c.dir).ok()?;
            let rel: Vec<String> = rel.components().map(|x| x.as_os_str().to_string_lossy().to_string()).collect();
            (!rel.is_empty()).then(|| format!("{}/{}", c.name, rel.join("/")))
        })
    }

    fn policy_of(&self, key: &str) -> Policy {
        key.split_once('/').and_then(|(n, _)| self.collection(n)).map(|c| c.policy).unwrap_or(Policy::LastWins)
    }

    /// Hash of a media file, from the cache while it is unchanged.
    fn media_hash(&mut self, path: &Path) -> Option<(String, u64)> {
        let now = seen(path)?;
        let key = path.to_string_lossy().to_string();
        if let Some(k) = self.saved.known.get(&key) {
            if k.seen == now {
                return Some((k.hash.clone(), now.size));
            }
        }
        let hash = hash_file(path).ok()?;
        self.saved.known.insert(key, Local { seen: now, hash: hash.clone() });
        Some((hash, now.size))
    }

    /// The collection's files, or None when its folder can't be read at all
    /// (missing, renamed, on an unplugged drive): that is not "all deleted".
    fn list_files(c: &Collection) -> Option<Vec<PathBuf>> {
        fn walk(dir: &Path, depth: usize, c: &Collection, out: &mut Vec<PathBuf>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if skip_name(&name) {
                    continue;
                }
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_dir() {
                    if depth > 0 {
                        walk(&e.path(), depth - 1, c, out);
                    }
                } else if ft.is_file() {
                    let ext = Path::new(&name).extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                    if c.extensions.is_empty() || c.extensions.contains(&ext) {
                        out.push(e.path());
                    }
                }
            }
        }
        std::fs::read_dir(&c.dir).ok()?;
        let mut out = vec![];
        walk(&c.dir, c.depth, c, &mut out);
        out.sort();
        Some(out)
    }

    /// Looks for files changed, added or deleted here since last time and
    /// gives them new versions. Returns the keys that changed.
    pub fn scan(&mut self) -> Vec<String> {
        let mut changed = vec![];
        let collections = self.collections.clone();
        let mut present = HashSet::new();
        // Collections whose deletions are not trusted this time.
        let mut hold = HashSet::new();
        for c in &collections {
            let Some(files) = Self::list_files(c) else {
                hold.insert(c.name.clone());
                continue;
            };
            let live = |k: &String, it: &Item| k.starts_with(&format!("{}/", c.name)) && matches!(it.value, Value::File { .. });
            let had = self.saved.items.iter().filter(|(k, it)| live(k, it)).count();
            if files.is_empty() && had >= 2 && !c.trust_empty {
                // Every file vanished at once: more likely a swapped or
                // emptied drive than a person deleting them all.
                eprintln!("sync: {} looks empty; not sharing that as deletions", c.name);
                hold.insert(c.name.clone());
            }
            for path in files {
                let Some(key) = self.key_for_path(&path) else { continue };
                present.insert(key.clone());
                let Some(now) = seen(&path) else { continue };
                if self.saved.local.get(&key).is_some_and(|l| l.seen == now) {
                    continue;
                }
                let Ok(hash) = hash_file(&path) else { continue };
                let same_bytes = self.saved.local.get(&key).is_some_and(|l| l.hash == hash);
                self.saved.local.insert(key.clone(), Local { seen: now, hash: hash.clone() });
                if same_bytes && self.saved.items.get(&key).is_some_and(|i| !i.value.is_gone()) {
                    continue;
                }
                let mut media = vec![];
                if c.media {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    for p in media_paths(&text) {
                        if let Some((h, size)) = self.media_hash(Path::new(&p)) {
                            media.push(MediaRef { path: p, hash: h, size });
                        }
                    }
                }
                if self.put(&key, Value::File { hash, size: now.size, media }) {
                    changed.push(key);
                }
            }
        }
        // Shared files that are gone from disk were deleted here.
        let gone: Vec<String> = self
            .saved
            .items
            .iter()
            .filter(|(k, it)| matches!(it.value, Value::File { .. }) && self.path_for_key(k).is_some() && !present.contains(*k))
            .filter(|(k, _)| !k.split_once('/').is_some_and(|(c, _)| hold.contains(c)))
            .map(|(k, _)| k.clone())
            .collect();
        for key in gone {
            if self.locked.contains(&key) {
                continue;
            }
            self.saved.local.remove(&key);
            if self.put(&key, Value::Gone) {
                changed.push(key);
            }
        }
        changed
    }

    /// Where a blob with this hash can be read here, if anywhere.
    pub fn blob_path(&self, hash: &str) -> Option<PathBuf> {
        if !is_hash(hash) {
            return None;
        }
        let b = self.dir.join("blobs").join(hash);
        if b.is_file() {
            return Some(b);
        }
        if let Some(p) = self.media_files.get(hash).filter(|p| p.is_file()) {
            return Some(p.clone());
        }
        let unchanged = |path: &Path, l: &Local| l.hash == hash && seen(path).is_some_and(|s| s == l.seen);
        for (key, l) in &self.saved.local {
            if let Some(p) = self.path_for_key(key) {
                if unchanged(&p, l) {
                    return Some(p);
                }
            }
        }
        self.saved.known.iter().find(|(p, l)| unchanged(Path::new(p), l)).map(|(p, _)| PathBuf::from(p))
    }

    /// A fresh file to download a blob into.
    pub fn staging_path(&self, hash: &str) -> PathBuf {
        // Unique per download: two syncs may fetch the same file at once.
        let n: u32 = rand::random();
        self.dir.join("staging").join(format!("{hash}.{n:08x}.part"))
    }

    /// Files a downloaded (and already checked) blob where it belongs.
    pub fn accept_blob(&mut self, want: &Want, staged: &Path) -> io::Result<()> {
        if !is_hash(&want.hash) {
            let _ = std::fs::remove_file(staged);
            return Err(io::Error::other("not a file hash"));
        }
        let to = match &want.ext {
            Some(ext) => {
                let p = self.dir.join("media").join(format!("{}.{ext}", want.hash));
                self.media_files.insert(want.hash.clone(), p.clone());
                p
            }
            None => self.dir.join("blobs").join(&want.hash),
        };
        if to.exists() {
            return std::fs::remove_file(staged);
        }
        std::fs::rename(staged, &to)
    }

    /// Whether a media file can stand in here: the blob, or the same path with the same bytes.
    fn have_media(&mut self, m: &MediaRef) -> bool {
        if self.blob_path(&m.hash).is_some() {
            return true;
        }
        self.same_file_here(m)
    }

    /// The path another device names holds the same bytes here too (shared
    /// disks, same user folders). Only files of the right size are hashed, so
    /// a peer can't make this device read some big unrelated file.
    fn same_file_here(&mut self, m: &MediaRef) -> bool {
        let p = Path::new(&m.path);
        p.metadata().is_ok_and(|md| md.is_file() && md.len() == m.size) && self.media_hash(p).is_some_and(|(h, _)| h == m.hash)
    }

    /// The blobs needed to bring in another device's versions.
    pub fn wants(&mut self, theirs: &[Item]) -> Vec<Want> {
        let mut out: Vec<Want> = vec![];
        let add = |w: Want, out: &mut Vec<Want>| {
            if !out.iter().any(|x| x.hash == w.hash) {
                out.push(w)
            }
        };
        for t in theirs {
            let Value::File { hash, size, media } = &t.value else { continue };
            // Hashes become file names here: anything but 64 hex digits is refused.
            if self.path_for_key(&t.key).is_none() || !is_hash(hash) || media.iter().any(|m| !is_hash(&m.hash)) {
                continue;
            }
            let d = decide(self.saved.items.get(&t.key), t);
            if matches!(d, Decision::Ignore | Decision::Absorb) {
                continue;
            }
            if let Decision::Conflict { theirs_wins: false } = d {
                if self.policy_of(&t.key) == Policy::LastWins {
                    continue;
                }
            }
            if self.blob_path(hash).is_none() {
                add(Want { hash: hash.clone(), size: *size, ext: None }, &mut out);
            }
            for m in media {
                if !self.have_media(m) {
                    let ext = Path::new(&m.path)
                        .extension()
                        .map(|e| e.to_string_lossy().to_ascii_lowercase())
                        .filter(|e| e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()));
                    add(Want { hash: m.hash.clone(), size: m.size, ext: Some(ext.unwrap_or_else(|| "bin".into())) }, &mut out);
                }
            }
        }
        out
    }

    /// Writes another device's file here, with its media paths pointed at
    /// the copies on this device.
    fn write_file(&mut self, key: &str, path: &Path, hash: &str, media: &[MediaRef]) -> io::Result<()> {
        let src = self.blob_path(hash).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("missing blob {hash}")))?;
        let bytes = std::fs::read(&src)?;
        let mut swaps = HashMap::new();
        for m in media {
            if self.same_file_here(m) {
                continue;
            }
            if let Some(p) = self.blob_path(&m.hash) {
                swaps.insert(m.path.clone(), p.to_string_lossy().to_string());
            }
        }
        let out = if swaps.is_empty() { bytes } else { swap_paths(&bytes, &swaps).unwrap_or(bytes) };
        // Keep the bytes as sent, so this device can pass them on unchanged.
        let keep = self.dir.join("blobs").join(hash);
        if src != keep && !keep.exists() && blake3::hash(&out).to_hex().as_str() != hash {
            std::fs::copy(&src, &keep)?;
        }
        write_atomically(path, &out)?;
        let s = seen(path).ok_or_else(|| io::Error::other("file vanished after writing"))?;
        self.saved.local.insert(key.to_owned(), Local { seen: s, hash: blake3::hash(&out).to_hex().to_string() });
        Ok(())
    }

    fn remove_file(&mut self, key: &str, path: &Path, policy: Policy) -> io::Result<()> {
        self.saved.local.remove(key);
        if !path.exists() {
            return Ok(());
        }
        match policy {
            Policy::LastWins => std::fs::remove_file(path),
            Policy::KeepBoth => {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let to = self.dir.join("trash").join(format!("{} {name}", crate::stamp::now_ms()));
                std::fs::rename(path, &to).or_else(|_| std::fs::copy(path, &to).and_then(|_| std::fs::remove_file(path)))
            }
        }
    }

    fn take(&mut self, theirs: Item, out: &mut Applied) -> io::Result<()> {
        let key = theirs.key.clone();
        if let Some(path) = self.path_for_key(&key) {
            if self.locked.contains(&key) {
                out.waiting.push(key.clone());
                self.pending.insert(key, theirs);
                return Ok(());
            }
            match &theirs.value {
                Value::File { hash, media, .. } => {
                    let (hash, media) = (hash.clone(), media.clone());
                    self.write_file(&key, &path, &hash, &media)?
                }
                Value::Gone => self.remove_file(&key, &path, self.policy_of(&key))?,
                Value::Data { .. } => return Ok(()),
            }
        } else if matches!(theirs.value, Value::File { .. }) {
            return Ok(()); // a folder this device does not share
        }
        self.clock.observe(theirs.stamp);
        self.saved.items.insert(key.clone(), theirs);
        out.changed.push(key);
        Ok(())
    }

    /// Puts the losing side of a project conflict under its own name.
    fn keep_copy(&mut self, loser: &Item, ours_lost: bool, out: &mut Applied) -> io::Result<()> {
        let Value::File { .. } = &loser.value else { return Ok(()) };
        let Some((coll, rel)) = loser.key.split_once('/') else { return Ok(()) };
        let mut copy_key = format!("{coll}/{}", copy_name(rel, &self.device_name(&loser.by)));
        let mut n = 2;
        while self.saved.items.get(&copy_key).is_some_and(|i| !i.value.same_content(&loser.value) && !i.value.is_gone()) {
            copy_key = format!("{coll}/{}", copy_name(rel, &format!("{} {n}", self.device_name(&loser.by))));
            n += 1;
        }
        if self.saved.items.get(&copy_key).is_some_and(|i| i.value.same_content(&loser.value)) {
            return Ok(());
        }
        let Some(to) = self.path_for_key(&copy_key) else { return Ok(()) };
        if ours_lost {
            let from = self.path_for_key(&loser.key).ok_or_else(|| io::Error::other("bad key"))?;
            if let Some(dir) = to.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::copy(&from, &to)?;
            if let Some(l) = self.saved.local.get(&loser.key).cloned() {
                let s = seen(&to).unwrap_or(l.seen);
                self.saved.local.insert(copy_key.clone(), Local { seen: s, hash: l.hash });
            }
        } else if let Value::File { hash, media, .. } = &loser.value {
            let (hash, media) = (hash.clone(), media.clone());
            self.write_file(&copy_key, &to, &hash, &media)?;
        }
        // Same stamp on every device, so the copies never conflict with each other.
        let copy = Item { key: copy_key.clone(), stamp: loser.stamp, history: vec![], by: loser.by.clone(), value: loser.value.clone() };
        self.saved.items.insert(copy_key.clone(), copy);
        out.conflicts.push(copy_key);
        Ok(())
    }

    /// Brings in another device's versions (their blobs already here).
    pub fn apply(&mut self, theirs: Vec<Item>) -> Applied {
        let mut out = Applied::default();
        // Devices first, so conflict copies are named after the right device.
        let mut theirs = theirs;
        theirs.sort_by_key(|t| !t.key.starts_with("devices/"));
        for t in theirs {
            if let Err(e) = self.apply_one(t, &mut out) {
                eprintln!("sync: could not bring in a change: {e}");
            }
        }
        out
    }

    fn apply_one(&mut self, t: Item, out: &mut Applied) -> io::Result<()> {
        let ours = self.saved.items.get(&t.key).cloned();
        match decide(ours.as_ref(), &t) {
            Decision::Ignore => Ok(()),
            Decision::Absorb => {
                self.clock.observe(t.stamp);
                if let Some(o) = self.saved.items.get_mut(&t.key) {
                    o.absorb(&t);
                }
                Ok(())
            }
            Decision::Take => self.take(t, out),
            Decision::Conflict { theirs_wins } => {
                let ours = ours.expect("a conflict needs our version");
                match self.policy_of(&t.key) {
                    Policy::LastWins if theirs_wins => self.take(t, out),
                    Policy::LastWins => {
                        self.clock.observe(t.stamp);
                        if let Some(o) = self.saved.items.get_mut(&t.key) {
                            o.learn(&t);
                        }
                        Ok(())
                    }
                    Policy::KeepBoth => {
                        if self.locked.contains(&t.key) {
                            out.waiting.push(t.key.clone());
                            self.pending.insert(t.key.clone(), t);
                            return Ok(());
                        }
                        // An edit always beats a deletion.
                        let theirs_wins = match (ours.value.is_gone(), t.value.is_gone()) {
                            (true, false) => true,
                            (false, true) => false,
                            _ => theirs_wins,
                        };
                        if theirs_wins {
                            if !ours.value.is_gone() {
                                self.keep_copy(&ours, true, out)?;
                            }
                            self.take(t, out)
                        } else {
                            self.clock.observe(t.stamp);
                            if !t.value.is_gone() {
                                self.keep_copy(&t, false, out)?;
                            }
                            if let Some(o) = self.saved.items.get_mut(&t.key) {
                                o.learn(&t);
                            }
                            Ok(())
                        }
                    }
                }
            }
        }
    }

    /// Marks a file as open here: changes from other devices wait until it closes.
    pub fn lock(&mut self, path: &Path) -> Option<String> {
        let key = self.key_for_path(path)?;
        self.locked.insert(key.clone());
        Some(key)
    }

    /// The file is closed: picks up its last edits here, then what waited.
    pub fn unlock(&mut self, path: &Path) -> Applied {
        let Some(key) = self.key_for_path(path) else { return Applied::default() };
        self.locked.remove(&key);
        self.scan();
        match self.pending.remove(&key) {
            Some(t) => self.apply(vec![t]),
            None => Applied::default(),
        }
    }

    pub fn locked_keys(&self) -> Vec<String> {
        self.locked.iter().cloned().collect()
    }

    /// Removes kept blobs nothing refers to any more.
    pub fn prune(&mut self) {
        let used: HashSet<String> = self
            .saved
            .items
            .values()
            .chain(self.pending.values())
            .filter_map(|i| match &i.value {
                Value::File { hash, .. } => Some(hash.clone()),
                _ => None,
            })
            .collect();
        if let Ok(rd) = std::fs::read_dir(self.dir.join("blobs")) {
            for e in rd.flatten() {
                if !used.contains(&e.file_name().to_string_lossy().to_string()) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        self.saved.known.retain(|p, _| Path::new(p).exists());
    }

    pub fn stamp_of(&self, key: &str) -> Option<Stamp> {
        self.saved.items.get(key).map(|i| i.stamp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_from_other_devices_cannot_leave_the_folder() {
        assert!(safe_rel("Trip.qassa").is_some());
        assert!(safe_rel("a/b.json").is_some());
        for bad in ["../x", "a/../../x", "/etc/passwd", "a\\..\\x", "", "./x"] {
            assert!(safe_rel(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn conflict_copies_are_named_after_the_device() {
        assert_eq!(copy_name("Trip.qassa", "Laptop"), "Trip (Laptop).qassa");
        assert_eq!(copy_name("old/Trip.qassa", "My/PC?"), "old/Trip (MyPC).qassa");
        assert_eq!(copy_name("README", ""), "README (other device)");
    }

    #[test]
    fn media_paths_are_found_and_swapped() {
        let dir = std::env::temp_dir().join(format!("qassa-sync-media-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mp4");
        std::fs::write(&clip, b"video").unwrap();
        let c = clip.to_string_lossy().to_string();
        let json = serde_json::json!({"assets": [{"path": c, "name": "clip"}], "missing": "/nowhere/x.mp4"}).to_string();
        assert_eq!(media_paths(&json), vec![c.clone()]);
        let swapped = swap_paths(json.as_bytes(), &HashMap::from([(c, "/here/abc.mp4".to_owned())])).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&swapped).unwrap();
        assert_eq!(v["assets"][0]["path"], "/here/abc.mp4");
        assert_eq!(v["assets"][0]["name"], "clip");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
