import { setMini } from "../api";

/** Bütün uygulamada tek olan yüzeyler: bildirim, menü ve iletişim penceresi. */
export interface MenuHeader {
  title: string;
  detail: string | null;
  image: string | null;
}

export interface MenuEntry {
  label: string;
  /** Seçenek menüsünde simge yoktur. */
  icon?: string;
  selected?: boolean;
  run: () => void;
}

export type PlaylistDialog =
  | { kind: "save"; videoId: string; title: string }
  | { kind: "create"; videoId: string | null }
  | { kind: "edit"; playlistId: string; title: string; description: string; privacy: "PUBLIC" | "UNLISTED" | "PRIVATE" }
  | { kind: "delete"; playlistId: string; title: string };

export type Dialog = PlaylistDialog | { kind: "settings" };

const TOAST_MS = 4000;

class Ui {
  toast = $state<string | null>(null);
  menu = $state.raw<{ x: number; y: number; entries: MenuEntry[]; header: MenuHeader | null } | null>(null);
  dialog = $state.raw<Dialog | null>(null);
  /** Pencere, mini oynatıcı boyutunda. */
  mini = $state(false);
  /** Arama önerileri açık. */
  searching = $state(false);
  /** Resmi oynatıcı arayüzün üstünde ayrı bir katmandır; altında kalacak bir yüzey açılınca çekilir. */
  covered = $derived(!!this.menu || !!this.dialog || this.searching);
  #timer: ReturnType<typeof setTimeout> | undefined;

  notify(message: string) {
    this.toast = message;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => (this.toast = null), TOAST_MS);
  }

  async setMini(mini: boolean) {
    try {
      await setMini(mini);
      this.mini = mini;
    } catch (error) {
      this.notify(String(error));
    }
  }

  /** Sıralama gibi, biri seçili olan seçenekler; düğmenin sol kenarına hizalanır. */
  openOptions(button: HTMLElement, entries: MenuEntry[]) {
    const box = button.getBoundingClientRect();
    this.menu = { x: box.left, y: box.bottom + 12, entries, header: null };
  }

  /** Düğmeden açılırsa düğmenin altında, sağ tıkla açılırsa imlecin yanında çıkar. */
  openMenu(event: MouseEvent, entries: MenuEntry[], header: MenuHeader | null = null) {
    event.preventDefault();
    event.stopPropagation();
    const isContextMenu = event.type === "contextmenu" && event.clientX > 0;
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    this.menu = isContextMenu
      ? { x: event.clientX, y: event.clientY, entries, header }
      : { x: box.right, y: box.bottom, entries, header };
  }
}

export const ui = new Ui();
