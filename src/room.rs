//! Birlikte dinleme odası. Odayı açanın bilgisayarı kaynaktır; ötekiler ona doğrudan bağlanır (iroh, QUIC),
//! doğrudan yol yoksa iroh'un aktarıcısından geçer. İki durumda da içerik uçtan uca şifrelidir, ses gönderilmez:
//! herkes şarkıyı kendi çalar, yalnızca hangi şarkının neresinde olunduğu paylaşılır.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use iroh::endpoint::{Connection, RecvStream, SendStream, VarInt, presets};
use iroh::{Endpoint, EndpointAddr, SecretKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep, timeout};

use crate::youtube::content::{Credit, PlayTarget, QueueTrack};

/// Odayı açan dahil
pub const MOST_PEOPLE: usize = 16;
/// Paylaşılan sıradaki şarkı sayısı
pub const QUEUE: usize = 40;
const PROTOCOL: &[u8] = b"tunebolt/oda/1";
const LINE: u64 = 256 << 10;
const LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTVWXYZ23456789";
const CODE: usize = 12;
/// Bağlantı koparsa bu süre boyunca yeniden denenir.
const RETRY: Duration = Duration::from_secs(60);

/// Odanın o anki hali. Zamanlar odayı açanın saatindedir.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub song: Option<QueueTrack>,
    pub playing: bool,
    /// `at` anında şarkının kaçıncı saniyesi
    pub position: f64,
    pub at: f64,
    pub speed: f32,
    /// Herkes yönetebilir mi
    pub open: bool,
}

impl State {
    /// Şarkının `now` anında olması gereken yer
    pub fn position_at(&self, now: f64) -> f64 {
        let passed = if self.playing { (now - self.at).max(0.0) * f64::from(self.speed) } else { 0.0 };
        self.position + passed
    }
}

/// Bir konuğun odadan istediği
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Act {
    Toggle,
    Skip,
    Previous,
    Seek(f64),
    Jump(String),
    Play { target: PlayTarget, song: Option<QueueTrack> },
    PlayAll(Vec<QueueTrack>),
    Enqueue { song: QueueTrack, next: bool },
}

#[derive(Debug, Serialize, Deserialize)]
enum Say {
    Hello { name: String },
    Ping(f64),
    Act(Box<Act>),
}

#[derive(Debug, Serialize, Deserialize)]
enum Tell {
    Welcome,
    Full,
    Closed,
    Pong { asked: f64, now: f64 },
    State(Box<State>),
    Queue(Vec<QueueTrack>),
    People(Vec<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Bu kodla açık bir oda yok ya da ulaşılamıyor.
    NotFound,
    Full,
    Closed,
    Lost,
    Failed,
}

#[derive(Debug)]
pub enum Event {
    /// Oda dışarıdan bulunabilir ya da odaya girildi.
    Ready,
    Reconnecting,
    /// Odayı açanın saati öğrenildi; konum bundan önce hesaplanamaz.
    Synced,
    State(State),
    Queue(Vec<QueueTrack>),
    People(Vec<String>),
    Joined(String),
    Left(String),
    Act {
        name: String,
        act: Act,
    },
    Ended(End),
}

type Emit = Arc<dyn Fn(Event) + Send + Sync>;

enum Command {
    State(State),
    Queue(Vec<QueueTrack>),
    Act(Act),
}

/// Açık oda. Bırakılınca bağlantılar kapanır.
pub struct Room {
    commands: mpsc::UnboundedSender<Command>,
    clock: Arc<Clock>,
}

/// Odayı açanın saati; konukta, gidip gelen iletilerin süresinden kestirilir.
struct Clock {
    started: Instant,
    offset: AtomicU64,
}

impl Clock {
    fn new() -> Arc<Self> {
        Arc::new(Self { started: Instant::now(), offset: AtomicU64::new(0f64.to_bits()) })
    }

    fn own(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn shared(&self) -> f64 {
        self.own() + f64::from_bits(self.offset.load(Ordering::Relaxed))
    }
}

impl Room {
    pub fn now(&self) -> f64 {
        self.clock.shared()
    }

    pub fn send_state(&self, state: State) {
        let _ = self.commands.send(Command::State(state));
    }

    pub fn send_queue(&self, queue: Vec<QueueTrack>) {
        let _ = self.commands.send(Command::Queue(queue));
    }

    pub fn act(&self, act: Act) {
        let _ = self.commands.send(Command::Act(act));
    }
}

/// Yeni oda kodu; yaklaşık 59 bit, tahmin edilemez.
pub fn new_code() -> String {
    // Anahtar üreteci işletim sisteminin rastgele kaynağını kullanır.
    let random = SecretKey::generate().to_bytes();
    random.iter().take(CODE).map(|byte| LETTERS[usize::from(*byte) % LETTERS.len()] as char).collect()
}

/// Okunması kolay hali: `ABCD-EFGH-JKMN`
pub fn show_code(code: &str) -> String {
    code.as_bytes().chunks(4).map(String::from_utf8_lossy).collect::<Vec<_>>().join("-")
}

/// Kullanıcının yazdığı kod; boşluk, çizgi ve küçük harf sorun olmaz.
pub fn read_code(text: &str) -> Option<String> {
    let code: String = text.trim().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let code = code.to_ascii_uppercase();
    (code.len() == CODE && code.bytes().all(|byte| LETTERS.contains(&byte))).then_some(code)
}

/// Odanın kimliği koddan türer: kodu bilen odayı bulur, bilmeyen bulamaz.
fn key(code: &str) -> SecretKey {
    let mut hash = Sha256::digest(format!("tunebolt oda 1 {code}"));
    for _ in 0..20_000 {
        hash = Sha256::digest(hash);
    }
    let bytes: [u8; 32] = hash.into();
    SecretKey::from_bytes(&bytes)
}

pub fn host(code: String, name: String, emit: Emit) -> Room {
    open(emit, move |commands, clock, emit| hosting(code, name, commands, clock, emit))
}

pub fn join(code: String, name: String, emit: Emit) -> Room {
    open(emit, move |commands, clock, emit| visiting(code, name, commands, clock, emit))
}

fn open<F: Future<Output = End>>(
    emit: Emit,
    work: impl FnOnce(mpsc::UnboundedReceiver<Command>, Arc<Clock>, Emit) -> F + Send + 'static,
) -> Room {
    let (commands, received) = mpsc::unbounded_channel();
    let clock = Clock::new();
    let shared = Arc::clone(&clock);
    std::thread::spawn(move || {
        let end = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime.block_on(work(received, shared, Arc::clone(&emit))),
            Err(error) => {
                log::error!("oda açılamadı: {error}");
                End::Failed
            }
        };
        emit(Event::Ended(end));
    });
    Room { commands, clock }
}

/// Geliştirme derlemesinde iki kopya aynı makinede, dış sunucusuz denenebilir.
fn rehearsal() -> Option<std::net::SocketAddr> {
    if cfg!(test) {
        return "127.0.0.1:47047".parse().ok();
    }
    if cfg!(debug_assertions) { std::env::var("TUNEBOLT_ROOM").ok()?.parse().ok() } else { None }
}

async fn endpoint(secret: Option<SecretKey>) -> Option<Endpoint> {
    let mut builder = match rehearsal() {
        Some(_) => Endpoint::builder(presets::Minimal),
        None => Endpoint::builder(presets::N0),
    };
    if let Some(secret) = secret {
        builder = builder.secret_key(secret).alpns(vec![PROTOCOL.to_vec()]);
        if let Some(address) = rehearsal() {
            builder = builder.clear_ip_transports().bind_addr(address).ok()?;
        }
    }
    builder.bind().await.inspect_err(|error| log::warn!("oda bağlantısı açılamadı: {error}")).ok()
}

struct Guests {
    names: Mutex<BTreeMap<u64, String>>,
    people: watch::Sender<Vec<String>>,
    host: String,
}

impl Guests {
    fn change(&self, work: impl FnOnce(&mut BTreeMap<u64, String>)) {
        let mut names = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        work(&mut names);
        let _ = self.people.send(std::iter::once(&self.host).chain(names.values()).cloned().collect());
    }

    fn count(&self) -> usize {
        self.names.lock().unwrap_or_else(PoisonError::into_inner).len()
    }
}

#[derive(Clone)]
struct Shared {
    state: watch::Receiver<State>,
    queue: watch::Receiver<Vec<QueueTrack>>,
    people: watch::Receiver<Vec<String>>,
    closing: watch::Receiver<bool>,
}

async fn hosting(
    code: String,
    name: String,
    mut commands: mpsc::UnboundedReceiver<Command>,
    clock: Arc<Clock>,
    emit: Emit,
) -> End {
    let Some(endpoint) = endpoint(Some(key(&code))).await else { return End::Failed };
    if rehearsal().is_none() && timeout(Duration::from_secs(15), endpoint.online()).await.is_err() {
        endpoint.close().await;
        return End::Failed;
    }
    emit(Event::Ready);
    let (state, state_seen) = watch::channel(State::default());
    let (queue, queue_seen) = watch::channel(Vec::new());
    let (people, people_seen) = watch::channel(vec![name.clone()]);
    let (closing, closing_seen) = watch::channel(false);
    let shared = Shared { state: state_seen, queue: queue_seen, people: people_seen, closing: closing_seen };
    let guests = Arc::new(Guests { names: Mutex::default(), people, host: name });
    let mut last = 0;
    loop {
        tokio::select! {
            command = commands.recv() => match command {
                Some(Command::State(new)) => { state.send_replace(new); }
                Some(Command::Queue(new)) => { queue.send_replace(new); }
                Some(Command::Act(_)) => {}
                None => break,
            },
            incoming = endpoint.accept() => {
                let Some(incoming) = incoming else { return End::Lost };
                last += 1;
                let (guests, shared, clock, emit) = (Arc::clone(&guests), shared.clone(), Arc::clone(&clock), Arc::clone(&emit));
                let id = last;
                tokio::spawn(async move {
                    let Ok(Ok(connection)) = timeout(Duration::from_secs(15), incoming).await else { return };
                    let name = welcome(id, &connection, &guests, shared, &clock, &emit).await;
                    guests.change(|names| { names.remove(&id); });
                    if let Some(name) = name {
                        emit(Event::Left(name));
                        emit(Event::People(guests.people.borrow().clone()));
                    }
                });
            }
        }
    }
    closing.send_replace(true);
    // Konuklar vedayı alıp ayrılsın diye kısa bir an.
    for _ in 0..20 {
        if guests.count() == 0 {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    endpoint.close().await;
    End::Closed
}

/// Bir konuk bağlı kaldıkça sürer; odaya girdiyse adını verir.
async fn welcome(
    id: u64,
    connection: &Connection,
    guests: &Guests,
    mut shared: Shared,
    clock: &Clock,
    emit: &Emit,
) -> Option<String> {
    let wait = Duration::from_secs(10);
    let (mut send, receive) = timeout(wait, connection.accept_bi()).await.ok()?.ok()?;
    let mut lines = Lines::new(receive);
    let Some(Say::Hello { name }) = timeout(wait, lines.next()).await.ok()? else { return None };
    let name = clean_name(&name);
    if guests.count() + 1 >= MOST_PEOPLE {
        tell(&mut send, &Tell::Full).await?;
        let _ = send.finish();
        let _ = timeout(Duration::from_secs(2), connection.closed()).await;
        return None;
    }
    guests.change(|names| {
        names.insert(id, name.clone());
    });
    emit(Event::Joined(name.clone()));
    emit(Event::People(guests.people.borrow().clone()));
    let (pongs, mut waiting) = mpsc::unbounded_channel();
    let reading = async {
        while let Some(said) = lines.next().await {
            match said {
                Say::Hello { .. } => {}
                Say::Ping(asked) => {
                    let _ = pongs.send(Tell::Pong { asked, now: clock.own() });
                }
                Say::Act(act) => {
                    if let Some(act) = clean_act(*act) {
                        emit(Event::Act { name: name.clone(), act });
                    }
                    // Bir konuk odayı istek yağmuruna tutamasın.
                    sleep(Duration::from_millis(120)).await;
                }
            }
        }
    };
    let writing = async {
        tell(&mut send, &Tell::Welcome).await?;
        shared.state.mark_changed();
        shared.queue.mark_changed();
        shared.people.mark_changed();
        loop {
            let message = tokio::select! {
                biased;
                _ = shared.closing.changed() => {
                    tell(&mut send, &Tell::Closed).await?;
                    let _ = send.finish();
                    // Bağlantı hemen bırakılırsa veda yolda kaybolur.
                    let _ = timeout(Duration::from_secs(1), connection.closed()).await;
                    return Some(());
                }
                pong = waiting.recv() => pong?,
                changed = shared.state.changed() => { changed.ok()?; Tell::State(Box::new(shared.state.borrow_and_update().clone())) }
                changed = shared.queue.changed() => { changed.ok()?; Tell::Queue(shared.queue.borrow_and_update().clone()) }
                changed = shared.people.changed() => { changed.ok()?; Tell::People(shared.people.borrow_and_update().clone()) }
            };
            timeout(wait, tell(&mut send, &message)).await.ok()??;
        }
    };
    tokio::select! {
        () = reading => {}
        _ = writing => {}
    }
    Some(name)
}

async fn visiting(
    code: String,
    name: String,
    mut commands: mpsc::UnboundedReceiver<Command>,
    clock: Arc<Clock>,
    emit: Emit,
) -> End {
    let Some(endpoint) = endpoint(None).await else { return End::Failed };
    let address = match rehearsal() {
        Some(address) => EndpointAddr::from_parts(key(&code).public(), [iroh::TransportAddr::Ip(address)]),
        None => key(&code).public().into(),
    };
    let mut entered = false;
    let mut lost = Instant::now();
    let end = loop {
        let connecting = timeout(Duration::from_secs(20), endpoint.connect(address.clone(), PROTOCOL));
        let connection = tokio::select! {
            connection = connecting => connection,
            // Beklerken gelen istekler geçersizdir; uygulama odadan çıktıysa kanal kapanır.
            () = closed(&mut commands) => break End::Closed,
        };
        if let Ok(Err(error)) = &connection {
            log::info!("odaya bağlanılamadı: {error:#}");
        }
        if let Ok(Ok(connection)) = connection {
            let end = visit(&connection, &name, &mut commands, &clock, &emit, &mut entered).await;
            connection.close(VarInt::from_u32(0), b"");
            if end != End::Lost {
                break end;
            }
            lost = Instant::now();
        }
        if !entered {
            break End::NotFound;
        }
        if lost.elapsed() > RETRY {
            break End::Lost;
        }
        emit(Event::Reconnecting);
        sleep(Duration::from_secs(2)).await;
    };
    endpoint.close().await;
    end
}

async fn closed(commands: &mut mpsc::UnboundedReceiver<Command>) {
    while commands.recv().await.is_some() {}
}

async fn visit(
    connection: &Connection,
    name: &str,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    clock: &Clock,
    emit: &Emit,
    entered: &mut bool,
) -> End {
    let Ok(Ok((mut send, receive))) = timeout(Duration::from_secs(10), connection.open_bi()).await else {
        return End::Lost;
    };
    if tell(&mut send, &Say::Hello { name: name.into() }).await.is_none() {
        return End::Lost;
    }
    let mut lines = Lines::new(receive);
    let mut trips: Vec<(f64, f64)> = Vec::new();
    let reading = async {
        while let Some(told) = lines.next().await {
            match told {
                Tell::Welcome => {
                    *entered = true;
                    emit(Event::Ready);
                }
                Tell::Full => return End::Full,
                Tell::Closed => return End::Closed,
                Tell::Pong { asked, now } => {
                    // En kısa süren gidiş geliş, saat farkını en doğru verendir.
                    let trip = clock.own() - asked;
                    trips.push((trip, now + trip / 2.0 - clock.own()));
                    if trips.len() > 12 {
                        trips.remove(0);
                    }
                    let best = trips.iter().min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |(_, offset)| *offset);
                    clock.offset.store(best.to_bits(), Ordering::Relaxed);
                    if trips.len() == 3 {
                        emit(Event::Synced);
                    }
                }
                Tell::State(mut state) => {
                    state.song = state.song.and_then(clean_song);
                    state.speed = state.speed.clamp(0.25, 4.0);
                    emit(Event::State(*state));
                }
                Tell::Queue(songs) => {
                    emit(Event::Queue(songs.into_iter().take(QUEUE).filter_map(clean_song).collect()));
                }
                Tell::People(names) => {
                    emit(Event::People(names.iter().take(MOST_PEOPLE).map(|name| clean_name(name)).collect()));
                }
            }
        }
        End::Lost
    };
    let writing = async {
        let mut pings = 0u32;
        loop {
            // Saat farkı ilk saniyede birkaç kez, sonra seyrek ölçülür.
            let pause = Duration::from_millis(if pings < 6 { 60 } else { 5000 });
            tokio::select! {
                command = commands.recv() => match command {
                    Some(Command::Act(act)) => { if tell(&mut send, &Say::Act(Box::new(act))).await.is_none() { return End::Lost; } }
                    Some(_) => {}
                    None => return End::Closed,
                },
                () = sleep(pause) => {
                    pings += 1;
                    if tell(&mut send, &Say::Ping(clock.own())).await.is_none() { return End::Lost; }
                }
            }
        }
    };
    tokio::select! {
        end = reading => end,
        end = writing => end,
    }
}

async fn tell(send: &mut SendStream, message: &impl Serialize) -> Option<()> {
    let mut line = serde_json::to_vec(message).ok()?;
    line.push(b'\n');
    send.write_all(&line).await.ok()
}

/// Her satırı bir ileti olan akış
struct Lines(BufReader<RecvStream>);

impl Lines {
    fn new(receive: RecvStream) -> Self {
        Self(BufReader::new(receive))
    }

    async fn next<T: serde::de::DeserializeOwned>(&mut self) -> Option<T> {
        let mut line = Vec::new();
        let read = (&mut self.0).take(LINE).read_until(b'\n', &mut line).await.ok()?;
        if read == 0 || line.last() != Some(&b'\n') {
            return None;
        }
        serde_json::from_slice(&line).inspect_err(|error| log::debug!("oda iletisi okunamadı: {error}")).ok()
    }
}

pub fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(24).collect();
    if name.trim().is_empty() { "?".into() } else { name.trim().into() }
}

fn clean_act(act: Act) -> Option<Act> {
    Some(match act {
        Act::Toggle | Act::Skip | Act::Previous => act,
        Act::Seek(to) => Act::Seek(Some(to).filter(|to| (0.0..86_400.0).contains(to))?),
        Act::Jump(id) => Act::Jump(Some(id).filter(|id| is_id(id))?),
        Act::Play { target, song } => {
            let ids = [&target.video_id, &target.playlist_id, &target.params, &target.video_type];
            let sound = ids.into_iter().flatten().all(|id| is_id(id));
            Act::Play { target: sound.then_some(target)?, song: song.and_then(clean_song) }
        }
        Act::PlayAll(songs) => {
            Act::PlayAll(Some(songs.into_iter().filter_map(clean_song).collect::<Vec<_>>()).filter(|s| !s.is_empty())?)
        }
        Act::Enqueue { song, next } => Act::Enqueue { song: clean_song(song)?, next },
    })
}

fn is_id(id: &str) -> bool {
    !id.is_empty() && id.len() < 200 && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_%=".contains(&byte))
}

/// Karşıdan gelen şarkıda yalnızca beklenen alanlar kalır. Kapak yalnızca Google'dan istenir; yoksa odadaki biri
/// ötekilerin bilgisayarına istediği adresi açtırabilirdi.
fn clean_song(song: QueueTrack) -> Option<QueueTrack> {
    let text = |text: String| text.chars().filter(|c| !c.is_control()).take(300).collect::<String>();
    let credit =
        |credit: Credit| Credit { name: text(credit.name), browse_id: credit.browse_id.filter(|id| is_id(id)) };
    let google = |url: &String| {
        let host = url.strip_prefix("https://").and_then(|rest| rest.split('/').next()).unwrap_or_default();
        [".googleusercontent.com", ".ggpht.com", ".ytimg.com"].iter().any(|end| host.ends_with(end))
    };
    Some(QueueTrack {
        video_id: Some(song.video_id).filter(|id| is_id(id) && id.len() == 11)?,
        title: text(song.title),
        artists: song.artists.into_iter().take(12).map(credit).collect(),
        album: song.album.map(credit),
        duration: song.duration.min(86_400),
        thumbnail: song.thumbnail.filter(google),
        video_type: song.video_type.filter(|kind| is_id(kind)),
        counterpart: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_survive_being_typed() {
        let code = new_code();
        assert_eq!(read_code(&show_code(&code).to_lowercase()), Some(code.clone()));
        assert_eq!(read_code(&format!(" {} ", show_code(&code).replace('-', " "))), Some(code.clone()));
        assert_eq!(read_code("ABCD-EFGH"), None);
        assert_eq!(read_code("ABCD-EFGH-JKL0"), None);
        assert_eq!(key(&code).public(), key(&code).public());
        assert_ne!(key(&code).public(), key(&new_code()).public());
    }

    #[test]
    fn foreign_songs_are_cleaned() {
        let song = |id: &str, cover: &str| QueueTrack {
            video_id: id.into(),
            title: "Ad\u{7}".into(),
            thumbnail: Some(cover.into()),
            ..QueueTrack::default()
        };
        let good = clean_song(song("SX_ViT4Ra7k", "https://lh3.googleusercontent.com/a=w60")).unwrap();
        assert_eq!((good.title.as_str(), good.thumbnail.is_some()), ("Ad", true));
        assert_eq!(clean_song(song("SX_ViT4Ra7k", "https://kotu.example/a?.ytimg.com")).unwrap().thumbnail, None);
        assert_eq!(clean_song(song("../../x", "")), None);
        assert_eq!(clean_act(Act::Seek(-4.0)), None);
        let target = PlayTarget { playlist_id: Some("RD\"x".into()), ..PlayTarget::default() };
        assert_eq!(clean_act(Act::Play { target, song: None }), None);
    }

    fn wait(events: &std::sync::mpsc::Receiver<Event>, test: impl Fn(&Event) -> bool) -> Event {
        loop {
            let event = events.recv_timeout(Duration::from_secs(10)).unwrap();
            if test(&event) {
                return event;
            }
        }
    }

    #[test]
    fn a_guest_follows_and_asks() {
        let listen = || {
            let (send, events) = std::sync::mpsc::channel();
            let emit: Emit = Arc::new(move |event| drop(send.send(event)));
            (emit, events)
        };
        let ((host_emit, host_events), (guest_emit, guest_events)) = (listen(), listen());
        let code = new_code();
        let host = host(code.clone(), "Ali".into(), host_emit);
        wait(&host_events, |event| matches!(event, Event::Ready));
        let song = QueueTrack { video_id: "SX_ViT4Ra7k".into(), title: "Lemon".into(), ..QueueTrack::default() };
        let playing = State { song: Some(song), playing: true, position: 42.0, at: host.now(), speed: 1.0, open: true };
        host.send_state(playing);
        let guest = join(code, "Ayşe".into(), guest_emit);
        wait(&host_events, |event| matches!(event, Event::Joined(name) if name == "Ayşe"));
        let held = wait(&guest_events, |event| matches!(event, Event::State(state) if state.song.is_some()));
        std::thread::sleep(Duration::from_millis(900));
        let Event::State(state) = held else { unreachable!() };
        let here = state.position_at(guest.now());
        assert!((here - 42.0 - (host.now() - state.at)).abs() < 0.05, "konum {here}");
        guest.act(Act::Skip);
        let asked = wait(&host_events, |event| matches!(event, Event::Act { .. }));
        assert!(matches!(asked, Event::Act { name, act: Act::Skip } if name == "Ayşe"));
        drop(host);
        assert!(matches!(wait(&guest_events, |event| matches!(event, Event::Ended(_))), Event::Ended(End::Closed)));
    }

    #[test]
    fn position_moves_with_the_clock() {
        let state = State { playing: true, position: 10.0, at: 100.0, speed: 1.5, ..State::default() };
        assert!((state.position_at(102.0) - 13.0).abs() < 1e-9);
        assert!((State { playing: false, ..state }.position_at(102.0) - 10.0).abs() < 1e-9);
    }
}
