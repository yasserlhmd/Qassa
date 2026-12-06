//! The running sync service on one device: its iroh endpoint, the loop that
//! syncs with each paired device, pairing, and the status the app shows.

use crate::item::Item;
use crate::pair::{self, DeviceInfo, PairMsg};
use crate::session::{self, Progress};
use crate::store::{Applied, Collection, Store};
use iroh::endpoint::{presets, Connection};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, SecretKey};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{oneshot, Notify};

pub const SYNC_ALPN: &[u8] = b"qassa/sync/1";
pub const PAIR_ALPN: &[u8] = b"qassa/pair/1";
/// How long another device counts as having a project open after we last heard from it.
const OPEN_FRESH: Duration = Duration::from_secs(180);

/// Which networks sync may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Network {
    /// Local network, direct internet links, and iroh's public relays and
    /// lookup when nothing direct works (all end-to-end encrypted).
    Everywhere,
    /// Only devices on the same local network; nothing leaves it.
    LocalOnly,
    /// Loopback only, no lookup: for tests.
    Test,
}

pub struct Config {
    /// The sync folder (index, key, downloaded media).
    pub dir: PathBuf,
    pub name: String,
    pub platform: String,
    pub collections: Vec<Collection>,
    pub network: Network,
    /// How often to look for changes and sync when nothing pokes it.
    pub interval: Duration,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Event {
    /// Something arrived from another device.
    Changed { from: String, applied: Applied },
    /// Someone typed this device's code on another device: answer with [`Node::answer`].
    JoinRequest { device: DeviceInfo },
    /// The question from `JoinRequest` no longer needs an answer (answered,
    /// timed out or the code was cancelled): close it.
    JoinEnded,
    /// Devices, connections or progress changed.
    Status,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStatus {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub me: bool,
    pub online: bool,
    /// Milliseconds since 1970 of the last good sync.
    pub last_sync: Option<u64>,
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InviteInfo {
    /// "123 456 789"
    pub code: String,
    pub qr: String,
    pub seconds_left: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub enabled: bool,
    pub network: Network,
    pub devices: Vec<DeviceStatus>,
    pub syncing: bool,
    pub got: u64,
    pub to_get: u64,
    pub invite: Option<InviteInfo>,
}

#[derive(Default)]
struct Runtime {
    last_sync: Option<u64>,
    online: bool,
    problem: Option<String>,
    open: Vec<String>,
    heard: Option<Instant>,
}

struct Invite {
    code: String,
    until: Instant,
    endpoint: Endpoint,
}

/// What a code led to, held until the person says "Join" (see
/// [`Node::finish_join`]): nothing of it is used, and nothing syncs, before.
struct Pending {
    circle: String,
    host: DeviceInfo,
    devices: Vec<Item>,
}

type Listener = Arc<dyn Fn(Event) + Send + Sync>;

struct Inner {
    cfg: Config,
    name: Mutex<String>,
    endpoint: Endpoint,
    store: Arc<Mutex<Store>>,
    listener: Listener,
    runtime: Mutex<HashMap<String, Runtime>>,
    progress: Progress,
    poke: Notify,
    enabled: AtomicBool,
    syncing: AtomicBool,
    invite: Mutex<Option<Invite>>,
    answer: Mutex<Option<oneshot::Sender<bool>>>,
    pending: Mutex<Option<Pending>>,
    hints: Mutex<HashMap<String, EndpointAddr>>,
    stopped: AtomicBool,
    tasks: Mutex<Vec<tokio::task::JoinHandle<()>>>,
}

#[derive(Clone)]
pub struct Node {
    inner: Arc<Inner>,
}

/// Removed from the circle (kept under its own key, see `Node::remove`).
fn is_removed(s: &Store, id: &str) -> bool {
    s.data(&format!("removed/{id}")).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn load_key(dir: &Path) -> std::io::Result<SecretKey> {
    let path = dir.join("device.key");
    if let Ok(b) = std::fs::read(&path) {
        if let Ok(bytes) = <[u8; 32]>::try_from(b.as_slice()) {
            return Ok(SecretKey::from_bytes(&bytes));
        }
    }
    let key = SecretKey::generate();
    std::fs::create_dir_all(dir)?;
    std::fs::write(&path, key.to_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(key)
}

async fn bind(network: Network, key: SecretKey, alpns: Vec<Vec<u8>>) -> Result<Endpoint, String> {
    let b = match network {
        Network::Everywhere => Endpoint::builder(presets::N0),
        Network::LocalOnly | Network::Test => Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled),
    };
    let b = b.secret_key(key).alpns(alpns);
    let b = match network {
        Network::Test => b.clear_ip_transports().bind_addr("127.0.0.1:0").map_err(|e| e.to_string())?,
        _ => b.address_lookup(iroh_mdns_address_lookup::MdnsAddressLookup::builder()),
    };
    let endpoint = b.bind().await.map_err(|e| format!("could not start sync networking: {e}"))?;
    book_write(network, &endpoint);
    Ok(endpoint)
}

/// In tests, devices find each other through a shared folder of addresses
/// (`QASSA_SYNC_TEST_BOOK`) instead of the network's lookup.
fn test_book() -> Option<PathBuf> {
    std::env::var_os("QASSA_SYNC_TEST_BOOK").map(PathBuf::from)
}

fn book_write(network: Network, endpoint: &Endpoint) {
    if network != Network::Test {
        return;
    }
    if let Some(book) = test_book() {
        let _ = std::fs::create_dir_all(&book);
        if let Ok(json) = serde_json::to_vec(&endpoint.addr()) {
            let _ = std::fs::write(book.join(format!("{}.json", endpoint.id())), json);
        }
    }
}

fn book_read(network: Network, id: &EndpointId) -> Option<EndpointAddr> {
    if network != Network::Test {
        return None;
    }
    serde_json::from_slice(&std::fs::read(test_book()?.join(format!("{id}.json"))).ok()?).ok()
}

async fn timeout<T, E: std::fmt::Display>(d: Duration, f: impl std::future::Future<Output = Result<T, E>>, what: &str) -> Result<T, String> {
    match tokio::time::timeout(d, f).await {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err(format!("{what} took too long")),
    }
}

async fn send_pair<W: AsyncWrite + Unpin>(w: &mut W, msg: &PairMsg) -> std::io::Result<()> {
    let b = serde_json::to_vec(msg).map_err(std::io::Error::other)?;
    w.write_u32(b.len() as u32).await?;
    w.write_all(&b).await?;
    w.flush().await
}

async fn recv_pair<R: AsyncRead + Unpin>(r: &mut R) -> Result<PairMsg, String> {
    let len = r.read_u32().await.map_err(|e| e.to_string())?;
    if len > 1 << 20 {
        return Err("pairing message too big".into());
    }
    let mut b = vec![0; len as usize];
    r.read_exact(&mut b).await.map_err(|e| e.to_string())?;
    serde_json::from_slice(&b).map_err(|e| e.to_string())
}

impl Node {
    pub async fn start(cfg: Config, listener: impl Fn(Event) + Send + Sync + 'static) -> Result<Node, String> {
        let key = load_key(&cfg.dir).map_err(|e| format!("could not read this device's sync key: {e}"))?;
        let me = key.public().to_string();
        let store = Store::open(&cfg.dir, &me, cfg.collections.clone()).map_err(|e| format!("could not open the sync index: {e}"))?;
        let endpoint = bind(cfg.network, key, vec![SYNC_ALPN.to_vec()]).await?;
        let enabled = store.circle().is_some();
        let inner = Arc::new(Inner {
            name: Mutex::new(cfg.name.clone()),
            cfg,
            endpoint,
            store: Arc::new(Mutex::new(store)),
            listener: Arc::new(listener),
            runtime: Mutex::new(HashMap::new()),
            progress: Progress::default(),
            poke: Notify::new(),
            enabled: AtomicBool::new(enabled),
            syncing: AtomicBool::new(false),
            invite: Mutex::new(None),
            answer: Mutex::new(None),
            pending: Mutex::new(None),
            hints: Mutex::new(HashMap::new()),
            stopped: AtomicBool::new(false),
            tasks: Mutex::new(vec![]),
        });
        let node = Node { inner };
        node.refresh_me();
        let a = tokio::spawn(node.clone().accept_loop());
        let b = tokio::spawn(node.clone().sync_loop());
        lock(&node.inner.tasks).extend([a, b]);
        Ok(node)
    }

    pub fn id(&self) -> String {
        self.inner.endpoint.id().to_string()
    }

    pub fn store(&self) -> Arc<Mutex<Store>> {
        self.inner.store.clone()
    }

    /// This device's address, for tests that cannot look devices up.
    pub fn addr(&self) -> EndpointAddr {
        self.inner.endpoint.addr()
    }

    /// Where a device can be reached, when lookup cannot find it (tests).
    pub fn add_hint(&self, addr: EndpointAddr) {
        lock(&self.inner.hints).insert(addr.id.to_string(), addr);
    }

    fn emit(&self, e: Event) {
        (self.inner.listener)(e)
    }

    fn info(&self) -> DeviceInfo {
        DeviceInfo { id: self.id(), name: lock(&self.inner.name).clone(), platform: self.inner.cfg.platform.clone() }
    }

    /// Keeps this device's own entry (name, platform) current in the shared list.
    fn refresh_me(&self) {
        let info = self.info();
        let mut s = lock(&self.inner.store);
        if s.circle().is_none() {
            return;
        }
        let key = format!("devices/{}", info.id);
        if !is_removed(&s, &info.id) && s.put_data(&key, serde_json::json!({"name": info.name, "platform": info.platform})) {
            let _ = s.save();
        }
    }

    pub fn rename(&self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        *lock(&self.inner.name) = name.chars().take(60).collect();
        self.refresh_me();
        self.sync_now();
    }

    /// Paired devices that have not been removed, this one included.
    fn members(&self) -> Vec<(String, serde_json::Value)> {
        let s = lock(&self.inner.store);
        s.data_under("devices/").into_iter().filter(|(id, _)| !is_removed(&s, id)).collect()
    }

    fn is_member(&self, id: &str) -> bool {
        lock(&self.inner.store).circle().is_some() && self.members().iter().any(|(d, _)| d == id)
    }

    pub fn status(&self) -> Status {
        let me = self.id();
        let rt = lock(&self.inner.runtime);
        let mut devices: Vec<DeviceStatus> = self
            .members()
            .into_iter()
            .map(|(id, v)| {
                let r = rt.get(&id);
                DeviceStatus {
                    me: id == me,
                    name: v.get("name").and_then(|n| n.as_str()).unwrap_or("Device").to_owned(),
                    platform: v.get("platform").and_then(|n| n.as_str()).unwrap_or("").to_owned(),
                    online: id == me || r.is_some_and(|r| r.online),
                    last_sync: r.and_then(|r| r.last_sync),
                    problem: r.and_then(|r| r.problem.clone()),
                    id,
                }
            })
            .collect();
        devices.sort_by(|a, b| b.me.cmp(&a.me).then(a.name.cmp(&b.name)));
        let invite = lock(&self.inner.invite).as_ref().and_then(|i| {
            let left = i.until.saturating_duration_since(Instant::now()).as_secs();
            (left > 0).then(|| InviteInfo { code: pair::display(&i.code), qr: pair::qr_svg(&i.code), seconds_left: left })
        });
        Status {
            enabled: self.inner.enabled.load(Ordering::Relaxed),
            network: self.inner.cfg.network,
            devices,
            syncing: self.inner.syncing.load(Ordering::Relaxed),
            got: self.inner.progress.got.load(Ordering::Relaxed),
            to_get: self.inner.progress.to_get.load(Ordering::Relaxed),
            invite,
        }
    }

    /// Look for changes and sync with every device now.
    pub fn sync_now(&self) {
        self.inner.poke.notify_one();
    }

    /// Small shared settings (language, export choices...).
    pub fn set_pref(&self, key: &str, value: serde_json::Value) {
        let mut s = lock(&self.inner.store);
        if s.put_data(&format!("prefs/{key}"), value) {
            let _ = s.save();
            drop(s);
            self.sync_now();
        }
    }

    pub fn prefs(&self) -> HashMap<String, serde_json::Value> {
        lock(&self.inner.store).data_under("prefs/").into_iter().collect()
    }

    /// The person opened this file here: hold other devices' changes to it.
    pub fn opened(&self, path: &Path) {
        lock(&self.inner.store).lock(path);
        self.sync_now();
    }

    /// Closed: bring in what waited, keeping both versions if both changed.
    pub fn closed(&self, path: &Path) -> Applied {
        let applied = {
            let mut s = lock(&self.inner.store);
            let a = s.unlock(path);
            let _ = s.save();
            a
        };
        if !applied.is_empty() {
            self.emit(Event::Changed { from: self.id(), applied: applied.clone() });
        }
        self.sync_now();
        applied
    }

    /// The name of another device that has this file open, if any.
    pub fn open_elsewhere(&self, path: &Path) -> Option<String> {
        let key = lock(&self.inner.store).key_for_path(path)?;
        let me = self.id();
        let rt = lock(&self.inner.runtime);
        let (id, _) = rt.iter().find(|(id, r)| **id != me && r.open.contains(&key) && r.heard.is_some_and(|h| h.elapsed() < OPEN_FRESH))?;
        Some(lock(&self.inner.store).device_name(id))
    }

    /// Removes a device from the circle. Removing this device stops syncing here.
    pub fn remove(&self, id: &str) {
        {
            // Its own key, so a rename on that device can't undo the removal.
            let mut s = lock(&self.inner.store);
            s.put_data(&format!("removed/{id}"), serde_json::json!(true));
            let _ = s.save();
        }
        if id == self.id() {
            self.leave();
        } else {
            self.sync_now();
        }
    }

    /// Stops syncing on this device, keeping its files.
    fn leave(&self) {
        let mut s = lock(&self.inner.store);
        // Forget the old device list here, so joining again later starts fresh.
        s.forget_prefix("devices/");
        s.forget_prefix("removed/");
        s.set_circle_none();
        let _ = s.save();
        self.inner.enabled.store(false, Ordering::Relaxed);
        drop(s);
        self.emit(Event::Status);
    }

    async fn accept_loop(self) {
        while let Some(incoming) = self.inner.endpoint.accept().await {
            let node = self.clone();
            tokio::spawn(async move {
                let Ok(conn) = incoming.await else { return };
                if conn.alpn() != SYNC_ALPN {
                    conn.close(1u32.into(), b"unknown protocol");
                    return;
                }
                let remote = conn.remote_id().to_string();
                if !node.is_member(&remote) {
                    conn.close(2u32.into(), b"not paired");
                    return;
                }
                let result = async {
                    let (mut send, mut recv) = conn.accept_bi().await.map_err(|e| e.to_string())?;
                    node.session(&remote, &mut recv, &mut send).await
                }
                .await;
                node.record(&remote, result);
                // The side that dialled closes once it has everything.
                let _ = tokio::time::timeout(Duration::from_secs(15), conn.closed()).await;
            });
        }
    }

    async fn scan(&self) {
        let store = self.inner.store.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let mut s = lock(&store);
            if !s.scan().is_empty() {
                let _ = s.save();
            }
        })
        .await;
    }

    async fn session<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(&self, remote: &str, recv: &mut R, send: &mut W) -> Result<session::Outcome, String> {
        self.scan().await;
        let name = lock(&self.inner.name).clone();
        let out =
            timeout(Duration::from_secs(6 * 3600), session::run(&self.inner.store, &name, recv, send, Some(remote), &self.inner.progress), "sync").await?;
        Ok(out)
    }

    fn record(&self, remote: &str, result: Result<session::Outcome, String>) {
        let mut changed = None;
        {
            let mut rt = lock(&self.inner.runtime);
            let r = rt.entry(remote.to_owned()).or_default();
            match result {
                Ok(out) => {
                    r.online = true;
                    r.problem = None;
                    r.last_sync = Some(crate::stamp::now_ms());
                    r.open = out.open;
                    r.heard = Some(Instant::now());
                    if !out.applied.is_empty() {
                        changed = Some(out.applied);
                    }
                }
                Err(e) => {
                    eprintln!("sync: with {}: {e}", &remote[..8.min(remote.len())]);
                    r.online = false;
                    r.problem = Some(e);
                }
            }
        }
        // A newly learned device list may have removed this one.
        let me = self.id();
        let removed = is_removed(&lock(&self.inner.store), &me);
        if let Some(applied) = changed {
            self.emit(Event::Changed { from: remote.to_owned(), applied });
        }
        if removed && self.inner.enabled.load(Ordering::Relaxed) {
            self.leave();
        }
        self.emit(Event::Status);
    }

    /// Syncs with one device now.
    pub async fn sync_with(&self, id: &str) -> Result<(), String> {
        // Only with devices of this group: a code waiting for "Join" sends nothing.
        if !self.is_member(id) {
            return Err("not paired with that device".into());
        }
        let endpoint_id = EndpointId::from_str(id).map_err(|e| e.to_string())?;
        let hint = lock(&self.inner.hints).get(id).cloned();
        let addr = hint.or_else(|| book_read(self.inner.cfg.network, &endpoint_id)).unwrap_or_else(|| EndpointAddr::from(endpoint_id));
        let result = async {
            let conn: Connection = timeout(Duration::from_secs(20), self.inner.endpoint.connect(addr, SYNC_ALPN), "reaching the device").await?;
            let (mut send, mut recv) = conn.open_bi().await.map_err(|e| e.to_string())?;
            let out = self.session(id, &mut recv, &mut send).await;
            let _ = tokio::time::timeout(Duration::from_secs(5), send.stopped()).await;
            conn.close(0u32.into(), b"done");
            out
        }
        .await;
        let ok = result.as_ref().map(|_| ()).map_err(|e| e.clone());
        self.record(id, result);
        ok
    }

    async fn sync_loop(self) {
        loop {
            tokio::select! {
                _ = tokio::time::sleep(self.inner.cfg.interval) => {}
                _ = self.inner.poke.notified() => {}
            }
            if self.inner.stopped.load(Ordering::Relaxed) {
                return;
            }
            if !self.inner.enabled.load(Ordering::Relaxed) {
                continue;
            }
            self.inner.syncing.store(true, Ordering::Relaxed);
            self.emit(Event::Status);
            self.scan().await;
            let me = self.id();
            for (id, _) in self.members() {
                if self.inner.stopped.load(Ordering::Relaxed) {
                    return;
                }
                if id != me {
                    let _ = self.sync_with(&id).await;
                }
            }
            self.inner.progress.got.store(0, Ordering::Relaxed);
            self.inner.progress.to_get.store(0, Ordering::Relaxed);
            self.inner.syncing.store(false, Ordering::Relaxed);
            let _ = tokio::task::spawn_blocking({
                let store = self.inner.store.clone();
                move || lock(&store).prune()
            })
            .await;
            self.emit(Event::Status);
        }
    }

    /// Shows a code for a new device to type. Lives ten minutes, works once.
    pub async fn invite(&self) -> Result<InviteInfo, String> {
        self.cancel_invite();
        let code = pair::new_code();
        let keys = {
            let c = code.clone();
            tokio::task::spawn_blocking(move || pair::keys_for(&c)).await.map_err(|e| e.to_string())?
        };
        let endpoint = bind(self.inner.cfg.network, keys.endpoint.clone(), vec![PAIR_ALPN.to_vec()]).await?;
        let until = Instant::now() + Duration::from_secs(pair::CODE_MINUTES * 60);
        *lock(&self.inner.invite) = Some(Invite { code: code.clone(), until, endpoint: endpoint.clone() });
        let node = self.clone();
        tokio::spawn(async move {
            let result = tokio::time::timeout(Duration::from_secs(pair::CODE_MINUTES * 60), node.host_pairing(&endpoint, &keys)).await;
            if let Ok(Err(e)) = result {
                eprintln!("sync: pairing ended: {e}");
            }
            node.cancel_invite();
            node.emit(Event::Status);
        });
        self.emit(Event::Status);
        Ok(InviteInfo { code: pair::display(&code), qr: pair::qr_svg(&code), seconds_left: pair::CODE_MINUTES * 60 })
    }

    /// The pairing endpoint of the code on show, for tests.
    pub fn invite_addr(&self) -> Option<EndpointAddr> {
        lock(&self.inner.invite).as_ref().map(|i| i.endpoint.addr())
    }

    pub fn cancel_invite(&self) {
        if let Some(i) = lock(&self.inner.invite).take() {
            let ep = i.endpoint;
            tokio::spawn(async move { ep.close().await });
        }
        if lock(&self.inner.answer).take().is_some() {
            self.emit(Event::JoinEnded);
        }
    }

    /// Whether a device is waiting for "Add it?" to be answered.
    pub fn answer_pending(&self) -> bool {
        lock(&self.inner.answer).is_some()
    }

    /// The person's answer to "Add <device>?".
    pub fn answer(&self, allow: bool) {
        if let Some(tx) = lock(&self.inner.answer).take() {
            let _ = tx.send(allow);
        }
    }

    async fn host_pairing(&self, endpoint: &Endpoint, keys: &pair::CodeKeys) -> Result<(), String> {
        loop {
            let incoming = endpoint.accept().await.ok_or("pairing stopped")?;
            let Ok(conn) = incoming.await else { continue };
            let (mut send, mut recv) = match conn.accept_bi().await {
                Ok(s) => s,
                Err(_) => continue,
            };
            let Ok(Ok(PairMsg::Ask { device, proof })) = tokio::time::timeout(Duration::from_secs(20), recv_pair(&mut recv)).await else { continue };
            if device.id != conn.remote_id().to_string() || !keys.check(&device.id, &proof) {
                let _ = send_pair(&mut send, &PairMsg::Refused { reason: "wrong code".into() }).await;
                continue;
            }
            let (tx, rx) = oneshot::channel();
            *lock(&self.inner.answer) = Some(tx);
            self.emit(Event::JoinRequest { device: device.clone() });
            let allow = matches!(tokio::time::timeout(Duration::from_secs(180), rx).await, Ok(Ok(true)));
            lock(&self.inner.answer).take();
            self.emit(Event::JoinEnded);
            // Used up either way: the code disappears from the screen.
            if let Some(i) = lock(&self.inner.invite).as_mut() {
                i.until = Instant::now();
            }
            if !allow {
                let _ = send_pair(&mut send, &PairMsg::Refused { reason: "not allowed".into() }).await;
                let _ = tokio::time::timeout(Duration::from_secs(5), conn.closed()).await;
                return Err("the person said no".into());
            }
            let (circle, devices) = {
                let mut s = lock(&self.inner.store);
                if s.circle().is_none() {
                    let c: [u8; 16] = rand::random();
                    s.set_circle(&data_encoding::HEXLOWER.encode(&c));
                }
                let me = self.info();
                s.put_data(&format!("devices/{}", me.id), serde_json::json!({"name": me.name, "platform": me.platform}));
                s.put_data(&format!("devices/{}", device.id), serde_json::json!({"name": device.name, "platform": device.platform}));
                // Added again after being removed: the person said yes just now.
                if is_removed(&s, &device.id) {
                    s.put_data(&format!("removed/{}", device.id), serde_json::json!(false));
                }
                let _ = s.save();
                let devices: Vec<Item> = s.items().into_iter().filter(|i| i.key.starts_with("devices/") || i.key.starts_with("removed/")).collect();
                (s.circle().unwrap_or_default().to_owned(), devices)
            };
            self.inner.enabled.store(true, Ordering::Relaxed);
            send_pair(&mut send, &PairMsg::Welcome { circle, host: self.info(), devices }).await.map_err(|e| e.to_string())?;
            let _ = send.finish();
            let _ = tokio::time::timeout(Duration::from_secs(10), conn.closed()).await;
            self.emit(Event::Status);
            return Ok(());
        }
    }

    /// Joins the devices of whoever shows `code` at once. Returns that
    /// device's name. The app asks first instead ([`Node::ask_join`]).
    pub async fn join(&self, code: &str) -> Result<String, String> {
        self.join_at(code, None).await
    }

    pub async fn join_at(&self, code: &str, hint: Option<EndpointAddr>) -> Result<String, String> {
        self.ask_join_at(code, hint).await?;
        self.finish_join(true)
    }

    /// Reaches whoever shows `code` and learns its name, but joins nothing
    /// yet: the person first sees "Join <name>?" and what will be copied
    /// there, then answers with [`Node::finish_join`]. A code printed or
    /// shown by someone else therefore copies nothing on its own.
    pub async fn ask_join(&self, code: &str) -> Result<DeviceInfo, String> {
        self.ask_join_at(code, None).await
    }

    /// The answer to "Join <name>?": yes joins that device's group (any old
    /// group here is left first, its files stay) and starts syncing; no
    /// forgets what the code led to. Returns the other device's name.
    pub fn finish_join(&self, join: bool) -> Result<String, String> {
        let Some(Pending { circle, host, devices }) = lock(&self.inner.pending).take() else {
            return Err("there is no device waiting: scan or type the code again".into());
        };
        if !join {
            return Ok(host.name);
        }
        // Typing a code means "join that device's group": any old
        // group here is left first (its files stay).
        if lock(&self.inner.store).circle().is_some_and(|c| c != circle) {
            self.leave();
        }
        {
            let mut s = lock(&self.inner.store);
            s.forget_prefix("devices/");
            s.forget_prefix("removed/");
            s.set_circle(&circle);
            s.yield_to_group();
            s.apply(devices);
            let _ = s.save();
        }
        self.inner.enabled.store(true, Ordering::Relaxed);
        self.refresh_me();
        self.sync_now();
        self.emit(Event::Status);
        Ok(host.name)
    }

    /// Whether "Join <name>?" is waiting for the person's answer.
    pub fn join_pending(&self) -> bool {
        lock(&self.inner.pending).is_some()
    }

    pub async fn ask_join_at(&self, code: &str, hint: Option<EndpointAddr>) -> Result<DeviceInfo, String> {
        lock(&self.inner.pending).take();
        let code = pair::normalize(code).ok_or("a code has nine digits")?;
        let keys = tokio::task::spawn_blocking(move || pair::keys_for(&code)).await.map_err(|e| e.to_string())?;
        let target = keys.endpoint.public();
        let addr = hint.or_else(|| book_read(self.inner.cfg.network, &target)).unwrap_or_else(|| EndpointAddr::from(target));
        let conn = timeout(Duration::from_secs(45), self.inner.endpoint.connect(addr, PAIR_ALPN), "finding the other device")
            .await
            .map_err(|_| "could not find a device showing that code: check the digits and that both devices are online".to_owned())?;
        let (mut send, mut recv) = conn.open_bi().await.map_err(|e| e.to_string())?;
        let me = self.info();
        let proof = keys.prove(&me.id);
        send_pair(&mut send, &PairMsg::Ask { device: me, proof }).await.map_err(|e| e.to_string())?;
        let reply = timeout(Duration::from_secs(200), recv_pair(&mut recv), "waiting for the other device").await?;
        conn.close(0u32.into(), b"done");
        match reply {
            PairMsg::Welcome { circle, host, devices } => {
                *lock(&self.inner.pending) = Some(Pending { circle, host: host.clone(), devices });
                Ok(host)
            }
            PairMsg::Refused { reason } if reason == "wrong code" => Err("that code is not right".into()),
            PairMsg::Refused { .. } => Err("the other device said no".into()),
            PairMsg::Ask { .. } => Err("unexpected reply".into()),
        }
    }

    /// Stops for good: no more scans or syncs from this node, so a new one
    /// can take over the same folder. Waits for its work to end.
    pub async fn shutdown(&self) {
        self.inner.stopped.store(true, Ordering::Relaxed);
        self.cancel_invite();
        self.inner.poke.notify_one();
        self.inner.endpoint.close().await;
        let tasks: Vec<_> = lock(&self.inner.tasks).drain(..).collect();
        for t in tasks {
            if tokio::time::timeout(Duration::from_secs(10), t).await.is_err() {
                eprintln!("sync: a task did not stop in time");
            }
        }
        let _ = lock(&self.inner.store).save();
    }
}
