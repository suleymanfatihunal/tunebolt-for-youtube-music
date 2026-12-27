import {
  iconAlbum, iconArrowDown, iconArrowUp, iconArtist, iconDelete, iconEdit, iconHistory, iconLogout, iconMix, iconPlaylistPlay,
  iconPlaylistPlus, iconPlaylistRemove, iconSettings, iconShare, iconShuffle, iconThumbUp, iconThumbUpOutline,
} from "./icons";
import type { Item, PageHeader, QueueItem, TextRun } from "./api";
import { library } from "./state/library.svelte";
import { player } from "./state/player.svelte";
import { router } from "./state/router.svelte";
import { ui, type MenuEntry } from "./state/ui.svelte";
import { t } from "./i18n";

/** Kullanıcının kendi listesindeki bir satırın ek işlemleri. */
export interface RowActions {
  remove: () => void;
  moveUp: (() => void) | null;
  moveDown: (() => void) | null;
}

const present = (entries: (MenuEntry | null | false | undefined | "")[]) => entries.filter((entry) => !!entry);

function queueEntries(target: { videoId: string | null; playlistId: string | null }): MenuEntry[] {
  const { videoId, playlistId } = target;
  const add = (next: boolean) => player.send({ kind: "addToQueue", videoId, playlistId: videoId ? null : playlistId, next });
  return [
    { label: t("Play next"), icon: iconPlaylistPlay, run: () => add(true) },
    { label: t("Add to queue"), icon: iconPlaylistPlus, run: () => add(false) },
  ];
}

function trackEntries(videoId: string, title: string, known: Item["like"]): MenuEntry[] {
  const liked = library.likeOf(videoId, known) === "LIKE";
  return [
    {
      label: liked ? t("Remove from liked songs") : t("Add to liked songs"),
      icon: liked ? iconThumbUp : iconThumbUpOutline,
      run: () => library.toggleLike(videoId, known, "LIKE"),
    },
    { label: t("Save to playlist"), icon: iconPlaylistPlus, run: () => (ui.dialog = { kind: "save", videoId, title }) },
  ];
}

const pageEntry = (runs: TextRun[], prefix: string, label: string, icon: string): MenuEntry | undefined => {
  const id = runs.find((run) => run.browseId?.startsWith(prefix))?.browseId;
  return id ? { label, icon, run: () => router.browse(id) } : undefined;
};

export function itemMenu(item: Item, actions: RowActions | null = null): MenuEntry[] {
  const { videoId, playlistId, title } = item;
  const list = playlistId ?? (item.kind === "playlist" && item.link ? item.link.browseId.replace(/^VL/, "") : null);
  const runs = item.columns.flat();
  return present([
    videoId && item.kind !== "episode" && { label: t("Start mix"), icon: iconMix, run: () => player.openRadio(videoId, item.videoType) },
    ...(item.kind !== "artist" && (videoId || list) ? queueEntries({ videoId, playlistId: list }) : []),
    ...(videoId ? trackEntries(videoId, title, item.like) : []),
    actions?.moveUp && { label: t("Move up"), icon: iconArrowUp, run: actions.moveUp },
    actions?.moveDown && { label: t("Move down"), icon: iconArrowDown, run: actions.moveDown },
    actions && { label: t("Remove from playlist"), icon: iconPlaylistRemove, run: actions.remove },
    pageEntry(runs, "MPREb_", t("Go to album"), iconAlbum),
    item.kind !== "artist" && pageEntry(runs, "UC", t("Go to artist"), iconArtist),
    (videoId || list || item.link) && { label: t("Share"), icon: iconShare, run: () => library.share({ videoId, playlistId: list, link: item.link }) },
  ]);
}

export function queueMenu(item: QueueItem, index: number): MenuEntry[] {
  const { videoId, title } = item;
  const { items, selected } = player.queue;
  const editable = index < items.length;
  const move = (to: number) => player.send({ kind: "moveInQueue", index, to, videoId });
  return present([
    editable && index > 0 && { label: t("Move up"), icon: iconArrowUp, run: () => move(index - 1) },
    editable && index < items.length - 1 && { label: t("Move down"), icon: iconArrowDown, run: () => move(index + 1) },
    editable && index !== selected && {
      label: t("Remove from queue"), icon: iconPlaylistRemove, run: () => player.send({ kind: "removeFromQueue", index, videoId }),
    },
    ...(videoId ? trackEntries(videoId, title, null) : []),
    videoId && { label: t("Share"), icon: iconShare, run: () => library.share({ videoId }) },
  ]);
}

/** Çalan şarkının menüsü. */
export function currentMenu(): MenuEntry[] {
  const { videoId, title, like } = player.snapshot;
  if (!videoId || !title) return [];
  return [
    { label: t("Start mix"), icon: iconMix, run: () => player.openRadio(videoId, null) },
    ...trackEntries(videoId, title, like),
    { label: t("Share"), icon: iconShare, run: () => library.share({ videoId }) },
  ];
}

export function accountMenu(): MenuEntry[] {
  return [
    { label: t("Sign out"), icon: iconLogout, run: () => player.signOut() },
    { label: t("History"), icon: iconHistory, run: () => router.browse("FEmusic_history") },
    ...appMenu(),
  ];
}

/** Oturum açılmadan da kullanılabilenler. */
export function appMenu(): MenuEntry[] {
  return [{ label: t("Settings"), icon: iconSettings, run: () => (ui.dialog = { kind: "settings" }) }];
}

export function headerMenu(header: PageHeader, browseId: string): MenuEntry[] {
  const { shuffle, radio, play, editable, title, description } = header;
  const list = editable?.playlistId ?? play?.playlistId ?? null;
  return present([
    shuffle && { label: t("Shuffle play"), icon: iconShuffle, run: () => player.open(shuffle) },
    radio && { label: t("Start mix"), icon: iconMix, run: () => player.open(radio) },
    ...(list ? queueEntries({ videoId: null, playlistId: list }) : []),
    editable && {
      label: t("Edit playlist"),
      icon: iconEdit,
      run: () => (ui.dialog = { kind: "edit", title, description: description ?? "", ...editable }),
    },
    editable && { label: t("Delete playlist"), icon: iconDelete, run: () => (ui.dialog = { kind: "delete", playlistId: editable.playlistId, title }) },
    { label: t("Share"), icon: iconShare, run: () => library.share({ playlistId: list, link: { browseId, params: null } }) },
  ]);
}
