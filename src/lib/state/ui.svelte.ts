/** Bütün uygulamada tek olan yüzeyler: bildirim, menü ve oynatma listesi penceresi. */
export interface MenuEntry {
  label: string;
  icon: string;
  run: () => void;
}

export type Dialog =
  | { kind: "save"; videoId: string; title: string }
  | { kind: "create"; videoId: string | null }
  | { kind: "edit"; playlistId: string; title: string; description: string; privacy: "PUBLIC" | "UNLISTED" | "PRIVATE" }
  | { kind: "delete"; playlistId: string; title: string };

const TOAST_MS = 4000;

class Ui {
  toast = $state<string | null>(null);
  menu = $state.raw<{ x: number; y: number; entries: MenuEntry[] } | null>(null);
  dialog = $state.raw<Dialog | null>(null);
  #timer: ReturnType<typeof setTimeout> | undefined;

  notify(message: string) {
    this.toast = message;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => (this.toast = null), TOAST_MS);
  }

  /** Düğmeden açılırsa düğmenin altında, sağ tıkla açılırsa imlecin yanında çıkar. */
  openMenu(event: MouseEvent, entries: MenuEntry[]) {
    event.preventDefault();
    event.stopPropagation();
    const isContextMenu = event.type === "contextmenu" && event.clientX > 0;
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    this.menu = isContextMenu
      ? { x: event.clientX, y: event.clientY, entries }
      : { x: box.right, y: box.bottom, entries };
  }
}

export const ui = new Ui();
