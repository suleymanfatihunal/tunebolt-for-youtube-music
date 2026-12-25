import { SvelteMap } from "svelte/reactivity";
import {
  createPlaylist, deletePlaylist, editPlaylist, setLike, setSubscription,
  type Item, type LikeStatus, type PlaylistDetails, type PlaylistEdit, type PlayTarget,
} from "../api";
import { forgetAll } from "./pages";
import { LIBRARY, router } from "./router.svelte";
import { ui } from "./ui.svelte";

const SITE = "https://music.youtube.com";

class Library {
  /** Bu oturumda verilen oylar; sayfalardaki eski bilginin önüne geçer. */
  #likes = new SvelteMap<string, LikeStatus>();
  /** Listeler değiştikçe artar; onları gösteren yerler yeniden yüklenir. */
  version = $state(0);

  /** İşlemi yürütür; hatayı gizlemeden bildirir ve başarılı olup olmadığını döndürür. */
  async #run(action: () => Promise<unknown>, success: string | null): Promise<boolean> {
    try {
      await action();
      if (success) ui.notify(success);
      return true;
    } catch (error) {
      ui.notify(String(error));
      return false;
    }
  }

  #changed() {
    forgetAll();
    this.version += 1;
  }

  likeOf(videoId: string | null, known: LikeStatus | null): LikeStatus {
    return (videoId && this.#likes.get(videoId)) || known || "INDIFFERENT";
  }

  /** Aynı düğmeye ikinci basış oyu geri alır. */
  async toggleLike(videoId: string, known: LikeStatus | null, wanted: "LIKE" | "DISLIKE") {
    const before = this.likeOf(videoId, known);
    const status = before === wanted ? "INDIFFERENT" : wanted;
    this.#likes.set(videoId, status);
    const message = { LIKE: "Beğenilen şarkılara eklendi", DISLIKE: "Beğenmediğin kaydedildi", INDIFFERENT: "Oyun geri alındı" };
    if (await this.#run(() => setLike({ videoId }, status), message[status])) forgetAll();
    else this.#likes.set(videoId, before);
  }

  async setSaved(playlistId: string, saved: boolean): Promise<boolean> {
    const done = await this.#run(
      () => setLike({ playlistId }, saved ? "LIKE" : "INDIFFERENT"),
      saved ? "Kitaplığa kaydedildi" : "Kitaplıktan kaldırıldı",
    );
    if (done) this.#changed();
    return done;
  }

  async setSubscribed(channelId: string, subscribed: boolean): Promise<boolean> {
    const done = await this.#run(() => setSubscription(channelId, subscribed), subscribed ? "Abone olundu" : "Abonelikten çıkıldı");
    if (done) forgetAll();
    return done;
  }

  async edit(playlistId: string, edit: PlaylistEdit, success: string | null): Promise<boolean> {
    const done = await this.#run(() => editPlaylist(playlistId, edit), success);
    if (done) this.#changed();
    return done;
  }

  async create(details: PlaylistDetails, videoId: string | null): Promise<boolean> {
    let id = "";
    const done = await this.#run(async () => (id = await createPlaylist(details, videoId)), "Oynatma listesi oluşturuldu");
    if (!done) return false;
    this.#changed();
    if (!videoId) router.browse(`VL${id}`);
    return true;
  }

  async delete(playlistId: string): Promise<boolean> {
    const done = await this.#run(() => deletePlaylist(playlistId), "Oynatma listesi silindi");
    if (!done) return false;
    this.#changed();
    router.browse(LIBRARY);
    return true;
  }

  share(target: PlayTarget & { link?: Item["link"] }) {
    const page = target.link?.browseId;
    const url = target.videoId
      ? `${SITE}/watch?v=${target.videoId}`
      : page?.startsWith("UC")
        ? `${SITE}/channel/${page}`
        : page?.startsWith("VL")
          ? `${SITE}/playlist?list=${page.slice(2)}`
          : target.playlistId
            ? `${SITE}/playlist?list=${target.playlistId}`
            : `${SITE}/browse/${page}`;
    return this.#run(() => navigator.clipboard.writeText(url), "Bağlantı kopyalandı");
  }
}

export const library = new Library();
