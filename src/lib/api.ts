import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

// Bu türler `src-tauri/src/model` ile aynı olmalı.
export interface PlayerSnapshot {
  videoId: string | null;
  title: string | null;
  artist: string | null;
  artwork: string | null;
  playing: boolean;
  adPlaying: boolean;
  position: number;
  duration: number;
  volume: number;
  muted: boolean;
  ready: boolean;
  contentReady: boolean;
  loggedIn: boolean;
  like: LikeStatus | null;
  /** Sitenin oynatıcısında görüntü var: klip ya da reklam. */
  videoShown: boolean;
  /** Çalan parçanın hem şarkı hem video sürümü var. */
  canSwitch: boolean;
  videoMode: boolean;
  signingIn: boolean;
}

export interface Account {
  name: string;
  detail: string | null;
  photo: string | null;
}

export type Theme = "dark" | "light" | "auto" | "cover" | "midnight" | "sunset" | "forest";

export interface Settings {
  theme: Theme;
  closeToTray: boolean;
  alwaysOnTop: boolean;
  notifications: boolean;
  shortcuts: boolean;
  syncedLyrics: boolean;
  autostart: boolean;
}

export interface ShortcutInfo {
  action: string;
  /** Ctrl ve Alt ile birlikte basılan tuş. */
  key: string;
  active: boolean;
}

/** Ana pencerede, CSS pikseli olarak bir alan. */
export interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type LikeStatus = "LIKE" | "DISLIKE" | "INDIFFERENT";
export type Privacy = "PUBLIC" | "UNLISTED" | "PRIVATE";

export interface QueueItem {
  videoId: string | null;
  counterpartId: string | null;
  title: string;
  artist: string;
  thumbnail: string | null;
  duration: string | null;
}

export interface Queue {
  items: QueueItem[];
  automix: QueueItem[];
  selected: number | null;
  repeat: "NONE" | "ALL" | "ONE";
  shuffle: boolean;
}

export interface PlayTarget {
  videoId?: string | null;
  playlistId?: string | null;
  params?: string | null;
  /** Şarkı mı klip mi; sitenin verdiği değer. */
  videoType?: string | null;
}

export type PlayerCommand =
  | { kind: "play" | "pause" | "next" | "previous" | "toggleShuffle" | "cycleRepeat" | "toggleMute" }
  | { kind: "seek"; seconds: number }
  | { kind: "setVolume"; volume: number }
  | { kind: "setVideoMode"; video: boolean }
  | { kind: "playQueueItem"; index: number; videoId: string | null }
  | { kind: "removeFromQueue"; index: number; videoId: string | null }
  | { kind: "moveInQueue"; index: number; to: number; videoId: string | null }
  | ({ kind: "addToQueue"; next: boolean } & PlayTarget)
  | ({ kind: "open" } & PlayTarget);

export type ItemKind = "track" | "album" | "artist" | "playlist" | "podcast" | "episode" | "button" | "other";

export interface TextRun {
  text: string;
  browseId?: string;
}

export interface PageLink {
  browseId: string;
  params: string | null;
}

export interface Item {
  kind: ItemKind;
  title: string;
  columns: TextRun[][];
  thumbnail: string | null;
  videoId: string | null;
  playlistId: string | null;
  videoType: string | null;
  link: PageLink | null;
  duration: string | null;
  index: string | null;
  explicit: boolean;
  like: LikeStatus | null;
  setVideoId: string | null;
  color: string | null;
  icon: string | null;
  pinned: boolean;
}

export interface Shelf {
  layout: "list" | "carousel" | "rowCarousel" | "grid" | "topResult" | "speedDial";
  title: string | null;
  strapline: string | null;
  more: PageLink | null;
  /** `more` düğmesinin yazısı. */
  moreLabel: string | null;
  playAll: PlayTarget | null;
  sorts: SortOption[];
  items: Item[];
}

/** "Sırala" menüsündeki bir seçenek: `token` listeyi bu sırayla ister, `edit` kendi listesinin ayarını değiştirir. */
export interface SortOption {
  label: string;
  selected: boolean;
  token: string | null;
  edit: PlaylistEdit | null;
}

export interface PageHeader {
  kind: ItemKind;
  title: string;
  strapline: TextRun[];
  subtitle: TextRun[];
  secondSubtitle: TextRun[];
  description: string | null;
  thumbnail: string | null;
  play: PlayTarget | null;
  shuffle: PlayTarget | null;
  radio: PlayTarget | null;
  library: { playlistId: string; saved: boolean } | null;
  subscription: { channelId: string; subscribed: boolean; count: string | null } | null;
  editable: { playlistId: string; privacy: Privacy } | null;
  owner: { name: string; photo: string | null; browseId: string | null } | null;
}

export interface PlaylistOption {
  playlistId: string;
  title: string;
  detail: string | null;
  thumbnail: string | null;
  contains: boolean;
}

export interface PlaylistDetails {
  title: string;
  description: string;
  privacy: Privacy;
}

export type PlaylistEdit =
  | { kind: "add"; videoId: string }
  | { kind: "remove"; videoId: string; setVideoId: string }
  | { kind: "move"; setVideoId: string; before: string | null }
  | ({ kind: "details" } & PlaylistDetails)
  | { kind: "order" | "sortPreference"; value: number };

export interface Chip {
  label: string;
  selected: boolean;
  params: string;
}

export interface Page {
  header: PageHeader | null;
  chips: Chip[];
  shelves: Shelf[];
  continuation: string | null;
  /** `continuation` bitince istenecek bölümler. */
  after: string | null;
}

export interface TrackTabs {
  lyrics: string | null;
  related: string | null;
  track: Track | null;
}

/** Zamanlı sözleri aramak için şarkının künyesi. */
export interface Track {
  title: string;
  artist: string;
  duration: number;
}

export interface LyricLine {
  /** Satırın başladığı saniye. */
  start: number;
  /** Yalnızca çalgı olan bölümlerde boş. */
  text: string;
}

export interface Lyrics {
  text: string;
  source: string | null;
}

export const playerCommand = (command: PlayerCommand) => invoke<void>("player_command", { command });
export const signIn = () => invoke<void>("sign_in");
export const cancelSignIn = () => invoke<void>("cancel_sign_in");
export const signOut = () => invoke<void>("sign_out");
export const getAccount = () => invoke<Account>("get_account");
/** Resmi oynatıcıyı pencerenin bu alanına yerleştirir, `null` gizler. */
export const placeEngine = (area: Area | null) => invoke<void>("place_engine", { area });
export const getSnapshot = () => invoke<PlayerSnapshot>("get_snapshot");
export const getQueue = () => invoke<Queue>("get_queue");

/** Yüklenememiş siteyi yeniden açar; site zaten hazırsa bir şey yapmaz. */
export const reopenEngine = () => invoke<void>("reopen_engine");
export const getSettings = () => invoke<Settings>("get_settings");
export const getShortcuts = () => invoke<ShortcutInfo[]>("get_shortcuts");
export const saveSettings = (settings: Settings) => invoke<void>("save_settings", { settings });
export const setMini = (mini: boolean) => invoke<void>("set_mini", { mini });

export const getPage = (browseId: string, params: string | null = null) => invoke<Page>("get_page", { browseId, params });
/** Sayfanın bilgisayarda saklanan son hali; YouTube Music yüklenmeden de okunur. */
export const getSavedPage = (browseId: string, params: string | null = null) =>
  invoke<Page | null>("get_saved_page", { browseId, params });
export const getContinuation = (token: string) => invoke<Page>("get_continuation", { token });
export const search = (query: string, params: string | null = null) => invoke<Page>("search", { query, params });
export const searchSuggestions = (input: string) => invoke<string[]>("search_suggestions", { input });
export const searchHistory = () => invoke<string[]>("search_history");
export const removeSearch = (query: string) => invoke<void>("remove_search", { query });
export const getTrackTabs = (videoId: string) => invoke<TrackTabs>("get_track_tabs", { videoId });
export const getLyrics = (browseId: string) => invoke<Lyrics | null>("get_lyrics", { browseId });
export const getSyncedLyrics = (track: Track) => invoke<LyricLine[] | null>("get_synced_lyrics", { track });

export const setLike = (target: PlayTarget, status: LikeStatus) => invoke<void>("set_like", { target, status });
export const setSubscription = (channelId: string, subscribed: boolean) =>
  invoke<void>("set_subscription", { channelId, subscribed });
export const getPlaylistOptions = (videoId: string) => invoke<PlaylistOption[]>("get_playlist_options", { videoId });
export const createPlaylist = (details: PlaylistDetails, videoId: string | null) =>
  invoke<string>("create_playlist", { ...details, videoId });
export const deletePlaylist = (playlistId: string) => invoke<void>("delete_playlist", { playlistId });
export const checkUpdate = () => invoke<{ version: string; notes: string | null } | null>("check_update");
export function installUpdate(onProgress: (percent: number) => void): Promise<void> {
  const progress = new Channel<number>();
  progress.onmessage = onProgress;
  return invoke("install_update", { progress });
}
export const editPlaylist = (playlistId: string, edit: PlaylistEdit) => invoke<void>("edit_playlist", { playlistId, edit });

export const onPlayerError = (handler: (message: string) => void): Promise<UnlistenFn> =>
  listen<string>("player://error", (event) => handler(event.payload));
export const onSnapshot = (handler: (snapshot: PlayerSnapshot) => void): Promise<UnlistenFn> =>
  listen<PlayerSnapshot>("player://snapshot", (event) => handler(event.payload));
export const onQueue = (handler: (queue: Queue) => void): Promise<UnlistenFn> =>
  listen<Queue>("player://queue", (event) => handler(event.payload));
