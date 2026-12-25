import {
  getQueue, getSnapshot, isEngineReady, onQueue, onSnapshot, playerCommand,
  type Item, type PlayerCommand, type PlayerSnapshot, type PlayTarget, type Queue,
} from "../api";

const EMPTY: PlayerSnapshot = {
  videoId: null, title: null, artist: null, artwork: null, playing: false, adPlaying: false,
  position: 0, duration: 0, volume: 100, muted: false, loggedIn: false,
};

class Player {
  snapshot = $state.raw<PlayerSnapshot>(EMPTY);
  queue = $state.raw<Queue>({ items: [], automix: [], selected: null, repeat: "NONE", shuffle: false });
  ready = $state(false);
  error = $state<string | null>(null);
  /** Motor, siteyi açtığında bir oynatıcı hazırlar; şarkı seçilmeden çubuk gösterilmez. */
  active = $derived(!!this.snapshot.videoId && !!this.snapshot.title);

  async start() {
    await onSnapshot((snapshot) => (this.snapshot = snapshot));
    await onQueue((queue) => (this.queue = queue));
    [this.snapshot, this.queue] = await Promise.all([getSnapshot(), getQueue()]);
    while (!(await isEngineReady())) await new Promise((resolve) => setTimeout(resolve, 250));
    this.ready = true;
  }

  async send(command: PlayerCommand) {
    try {
      await playerCommand(command);
      this.error = null;
    } catch (error) {
      this.error = String(error);
    }
  }

  open(target: PlayTarget) {
    const { videoId, playlistId, params } = target;
    return this.send({ kind: "open", videoId, playlistId, params });
  }

  /** Tek şarkı kendi radyosuyla açılır; yalnız kimlikle açılınca site kuyruğu bazen boş bırakıyor. */
  openItem(item: Item) {
    const radio = item.kind === "track" && item.videoId ? `RDAMVM${item.videoId}` : null;
    return this.open({ videoId: item.videoId, playlistId: item.playlistId ?? radio });
  }

  toggle() {
    return this.send({ kind: this.snapshot.playing ? "pause" : "play" });
  }

  seek(seconds: number) {
    this.snapshot = { ...this.snapshot, position: seconds };
    return this.send({ kind: "seek", seconds });
  }

  setVolume(volume: number) {
    this.snapshot = { ...this.snapshot, volume, muted: false };
    return this.send({ kind: "setVolume", volume });
  }
}

export const player = new Player();
