import { getSettings, type Theme } from "../api";

const KEY = "theme";
/** Koyu ve açık renkleri pencerenin teması belirler; bunlar koyunun üstüne kendi renklerini koyar. */
const COLORED: readonly string[] = ["cover", "midnight", "sunset", "forest"] satisfies Theme[];

class ThemeState {
  current = $state("dark");
  colored = $derived(COLORED.includes(this.current));

  /** Ayar gelene kadar son bilinen tema gösterilir; pencere önce başka renkte açılmaz. */
  start() {
    this.apply(localStorage.getItem(KEY) ?? this.current);
    getSettings().then(({ theme }) => this.apply(theme), () => {});
  }

  apply(theme: string) {
    this.current = theme;
    localStorage.setItem(KEY, theme);
    const root = document.documentElement;
    if (COLORED.includes(theme)) root.dataset.theme = theme;
    else delete root.dataset.theme;
  }
}

export const theme = new ThemeState();
