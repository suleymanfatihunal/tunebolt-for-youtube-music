import {
  cancelSignIn, getAccount, getQueue, getSnapshot, signIn, signOut, onPlayerError, onQueue, onSnapshot, playerCommand,
  type Account, type Item, type PlayerCommand, type PlayerSnapshot, type PlayTarget, type Queue, type QueueItem,
} from "../api";

const PENDING_LIMIT_MS = 15_000;
const SWITCH_LIMIT_MS = 5_000;
/** Çalarken konum saniyede bir bildirilir. */
const REPORT_LIMIT_MS = 2_000;
/** Türü bilinmeyen parça şarkı sayılır. */
const SONG = "MUSIC_VIDEO_TYPE_ATV";
const videoTypeOf = (item: Item) => item.videoType ?? (item.kind === "track" ? SONG : null);
const EMPTY: PlayerSnapshot = {
  videoId: null, title: null, artist: null, artwork: null, playing: false, adPlaying: false,
  position: 0, duration: 0, volume: 100, muted: false, ready: false, contentReady: false, loggedIn: false, like: null,
  videoShown: false, canSwitch: false, videoMode: false, signingIn: false,
};

class Player {
  snapshot = $state.raw<PlayerSnapshot>(EMPTY);
  queue = $state.raw<Queue>({ items: [], automix: [], selected: null, repeat: "NONE", shuffle: false });
  /** Tıklanan ama sitede henüz başlamayan şarkı; oynatıcı çubuğu beklemeden bunu gösterir. */
  pending = $state.raw<{ title: string; artist: string; artwork: string | null; from: string | null } | null>(null);
  ready = $derived(this.snapshot.ready);
  contentReady = $derived(this.snapshot.contentReady);
  loggedIn = $derived(this.snapshot.loggedIn);
  /** Uzun listelerde her satır bunlara bakar; ayrı tutulur ki saniyelik konum bildirimi satırları dolaştırmasın. */
  videoId = $state<string | null>(null);
  playing = $state(false);
  error = $state<string | null>(null);
  account = $state.raw<Account | null>(null);
  /** Hesap bilgisi istendi ama alınamadı. */
  accountMissing = $state(false);
  /** Motor, siteyi açtığında bir oynatıcı hazırlar; şarkı seçilmeden çubuk gösterilmez. */
  active = $derived(!!this.pending || (!!this.snapshot.videoId && !!this.snapshot.title));
  /** Sürmekte olan şarkı/video geçişi. */
  #switch = $state.raw<{ video: boolean; wasPlaying: boolean } | null>(null);
  /** Ekranda gösterilecek şarkı. */
  shown = $derived(this.pending ? { ...this.snapshot, ...this.pending, position: 0, duration: 0, adPlaying: false } : this.snapshot);
  /** Resmi oynatıcının görüntüsü (klip ya da reklam) gösterilmeli. Sürüm değişirken kapak görünür. */
  videoShown = $derived(this.snapshot.videoShown && !this.pending && this.#switch === null);
  /** Son konumun bildirildiği an. */
  #positionAt = 0;
  #pendingTimer: ReturnType<typeof setTimeout> | undefined;
  #whenReady: (() => void)[] = [];
  #switchTimer: ReturnType<typeof setTimeout> | undefined;

  async start() {
    await onSnapshot((snapshot) => this.#accept(snapshot));
    await onPlayerError((message) => {
      this.#settle();
      this.error = message;
    });
    await onQueue((queue) => (this.queue = queue));
    const [snapshot, queue] = await Promise.all([getSnapshot(), getQueue()]);
    this.queue = queue;
    this.#accept(snapshot);
  }

  #accept(snapshot: PlayerSnapshot) {
    this.#positionAt = performance.now();
    this.snapshot = snapshot;
    this.videoId = snapshot.videoId;
    this.playing = snapshot.playing;
    if (this.pending && snapshot.playing && snapshot.videoId !== this.pending.from) this.#settle();
    const change = this.#switch;
    if (change && snapshot.videoMode === change.video && (snapshot.playing || !change.wasPlaying)) this.#switch = null;
    if (snapshot.ready) for (const resume of this.#whenReady.splice(0)) resume();
  }

  #expect(track: { title: string; artist: string; artwork: string | null }) {
    this.pending = { ...track, from: this.snapshot.videoId };
    clearTimeout(this.#pendingTimer);
    this.#pendingTimer = setTimeout(() => this.#settle(), PENDING_LIMIT_MS);
  }

  #settle() {
    clearTimeout(this.#pendingTimer);
    this.pending = null;
  }

  signIn = () => this.#session(signIn);
  cancelSignIn = () => this.#session(cancelSignIn);
  signOut = () => this.#session(signOut);

  async #session(step: () => Promise<void>) {
    try {
      await step();
      this.error = null;
    } catch (error) {
      this.error = String(error);
    }
  }

  /** Hesap adı ve resmi alınamazsa menü yine de çalışır. */
  async loadAccount() {
    this.account = null;
    this.accountMissing = false;
    if (!this.loggedIn) return;
    const account = await getAccount().catch(() => null);
    if (!this.loggedIn) return;
    this.account = account;
    this.accountMissing = !account;
  }

  /** Oynatıcı hâlâ yükleniyorsa komut, hazır olunca gönderilir. */
  async send(command: PlayerCommand) {
    if (!this.ready) await new Promise<void>((resolve) => this.#whenReady.push(resolve));
    try {
      await playerCommand(command);
      this.error = null;
    } catch (error) {
      this.#settle();
      this.error = String(error);
    }
  }

  open(target: PlayTarget) {
    return this.send({ kind: "open", ...target });
  }

  /** Tek şarkı kendi radyosuyla açılır; yalnız kimlikle açılınca site kuyruğu bazen boş bırakıyor. */
  openItem(item: Item) {
    if ((item.kind === "track" || item.kind === "episode") && item.videoId !== this.snapshot.videoId) {
      const artist = item.columns[0]?.map((run) => run.text).join("") ?? "";
      this.#expect({ title: item.title, artist, artwork: item.thumbnail });
    }
    if (item.kind === "track" && item.videoId && !item.playlistId) return this.openRadio(item.videoId, item.videoType);
    return this.open({ videoId: item.videoId, playlistId: item.playlistId, videoType: videoTypeOf(item) });
  }

  openRadio(videoId: string, videoType: string | null) {
    return this.open({ videoId, playlistId: `RDAMVM${videoId}`, videoType: videoType ?? SONG });
  }

  playQueueItem(item: QueueItem, index: number) {
    if (item.videoId !== this.snapshot.videoId) this.#expect({ title: item.title, artist: item.artist, artwork: item.thumbnail });
    return this.send({ kind: "playQueueItem", index, videoId: item.videoId });
  }

  toggle() {
    return this.send({ kind: this.snapshot.playing ? "pause" : "play" });
  }

  setVideoMode(video: boolean) {
    if (video === this.snapshot.videoMode) return;
    this.#switch = { video, wasPlaying: this.snapshot.playing };
    clearTimeout(this.#switchTimer);
    this.#switchTimer = setTimeout(() => (this.#switch = null), SWITCH_LIMIT_MS);
    return this.send({ kind: "setVideoMode", video });
  }

  seek(seconds: number) {
    this.#positionAt = performance.now();
    this.snapshot = { ...this.snapshot, position: seconds };
    return this.send({ kind: "seek", seconds });
  }

  /** Bildirimler arasında ilerletilmiş konum. Bildirim kesilirse şarkı takılmış olabilir, konum da durur. */
  positionNow() {
    const { position, playing } = this.snapshot;
    const passed = Math.min(performance.now() - this.#positionAt, REPORT_LIMIT_MS);
    return playing ? position + passed / 1000 : position;
  }

  setVolume(volume: number) {
    this.snapshot = { ...this.snapshot, volume, muted: false };
    return this.send({ kind: "setVolume", volume });
  }
}

export const player = new Player();
