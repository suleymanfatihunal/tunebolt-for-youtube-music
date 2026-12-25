import {
  mdiAccountMusic, mdiAlbum, mdiArrowDown, mdiArrowUp, mdiCogOutline, mdiDelete, mdiHistory, mdiLogout, mdiPencil, mdiPlaylistMinus, mdiPlaylistPlay, mdiPlaylistPlus,
  mdiPlaylistRemove, mdiRadioTower, mdiShare, mdiShuffle, mdiThumbUp, mdiThumbUpOutline,
} from "@mdi/js";
import type { Item, PageHeader, QueueItem, TextRun } from "./api";
import { library } from "./state/library.svelte";
import { player } from "./state/player.svelte";
import { router } from "./state/router.svelte";
import { ui, type MenuEntry } from "./state/ui.svelte";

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
    { label: "Bundan sonra oynat", icon: mdiPlaylistPlay, run: () => add(true) },
    { label: "Sıraya ekle", icon: mdiPlaylistPlus, run: () => add(false) },
  ];
}

function trackEntries(videoId: string, title: string, known: Item["like"]): MenuEntry[] {
  const liked = library.likeOf(videoId, known) === "LIKE";
  return [
    {
      label: liked ? "Beğenilen şarkılardan çıkar" : "Beğenilen şarkılara ekle",
      icon: liked ? mdiThumbUp : mdiThumbUpOutline,
      run: () => library.toggleLike(videoId, known, "LIKE"),
    },
    { label: "Oynatma listesine kaydet", icon: mdiPlaylistPlus, run: () => (ui.dialog = { kind: "save", videoId, title }) },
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
    videoId && item.kind !== "episode" && { label: "Mix'i başlat", icon: mdiRadioTower, run: () => player.open({ videoId, playlistId: `RDAMVM${videoId}` }) },
    ...(item.kind !== "artist" && (videoId || list) ? queueEntries({ videoId, playlistId: list }) : []),
    ...(videoId ? trackEntries(videoId, title, item.like) : []),
    actions?.moveUp && { label: "Yukarı taşı", icon: mdiArrowUp, run: actions.moveUp },
    actions?.moveDown && { label: "Aşağı taşı", icon: mdiArrowDown, run: actions.moveDown },
    actions && { label: "Oynatma listesinden kaldır", icon: mdiPlaylistMinus, run: actions.remove },
    pageEntry(runs, "MPREb_", "Albüme git", mdiAlbum),
    item.kind !== "artist" && pageEntry(runs, "UC", "Sanatçıya git", mdiAccountMusic),
    (videoId || list || item.link) && { label: "Paylaş", icon: mdiShare, run: () => library.share({ videoId, playlistId: list, link: item.link }) },
  ]);
}

export function queueMenu(item: QueueItem, index: number): MenuEntry[] {
  const { videoId, title } = item;
  const { items, selected } = player.queue;
  const editable = index < items.length;
  const move = (to: number) => player.send({ kind: "moveInQueue", index, to, videoId });
  return present([
    editable && index > 0 && { label: "Yukarı taşı", icon: mdiArrowUp, run: () => move(index - 1) },
    editable && index < items.length - 1 && { label: "Aşağı taşı", icon: mdiArrowDown, run: () => move(index + 1) },
    editable && index !== selected && {
      label: "Sıradan kaldır", icon: mdiPlaylistRemove, run: () => player.send({ kind: "removeFromQueue", index, videoId }),
    },
    ...(videoId ? trackEntries(videoId, title, null) : []),
    videoId && { label: "Paylaş", icon: mdiShare, run: () => library.share({ videoId }) },
  ]);
}

/** Çalan şarkının menüsü. */
export function currentMenu(): MenuEntry[] {
  const { videoId, title, like } = player.snapshot;
  if (!videoId || !title) return [];
  return [
    { label: "Mix'i başlat", icon: mdiRadioTower, run: () => player.open({ videoId, playlistId: `RDAMVM${videoId}` }) },
    ...trackEntries(videoId, title, like),
    { label: "Paylaş", icon: mdiShare, run: () => library.share({ videoId }) },
  ];
}

export function accountMenu(): MenuEntry[] {
  return [
    { label: "Oturumu kapat", icon: mdiLogout, run: () => player.signOut() },
    { label: "Geçmiş", icon: mdiHistory, run: () => router.browse("FEmusic_history") },
    ...appMenu(),
  ];
}

/** Oturum açılmadan da kullanılabilenler. */
export function appMenu(): MenuEntry[] {
  return [{ label: "Ayarlar", icon: mdiCogOutline, run: () => (ui.dialog = { kind: "settings" }) }];
}

export function headerMenu(header: PageHeader, browseId: string): MenuEntry[] {
  const { shuffle, radio, play, editable, title, description } = header;
  const list = editable?.playlistId ?? play?.playlistId ?? null;
  return present([
    shuffle && { label: "Karışık oynat", icon: mdiShuffle, run: () => player.open(shuffle) },
    radio && { label: "Mix'i başlat", icon: mdiRadioTower, run: () => player.open(radio) },
    ...(list ? queueEntries({ videoId: null, playlistId: list }) : []),
    editable && {
      label: "Oynatma listesini düzenle",
      icon: mdiPencil,
      run: () => (ui.dialog = { kind: "edit", title, description: description ?? "", ...editable }),
    },
    editable && { label: "Oynatma listesini sil", icon: mdiDelete, run: () => (ui.dialog = { kind: "delete", playlistId: editable.playlistId, title }) },
    { label: "Paylaş", icon: mdiShare, run: () => library.share({ playlistId: list, link: { browseId, params: null } }) },
  ]);
}
