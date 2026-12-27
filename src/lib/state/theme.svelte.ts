import { getSettings, type Theme } from "../api";

const KEY = "theme";
/** Kendi yerleşimi, yazısı ve hareketi olan temalar; her biri `styles/themes` içinde bir dosyadır. */
const DESIGNED: readonly string[] = ["glass", "vinyl", "magazine", "stereo"] satisfies Theme[];

class ThemeState {
  current = $state("dark");
  designed = $derived(DESIGNED.includes(this.current));
  /** Yan menü yalnızca üç ana sayfayı gösterir; listeler Kitaplık'tadır. */
  compactMenu = $derived(this.current === "vinyl" || this.current === "magazine");

  /** Ayar gelene kadar son bilinen tema gösterilir; pencere önce başka renkte açılmaz. */
  start() {
    this.apply(localStorage.getItem(KEY) ?? this.current);
    getSettings().then(({ theme }) => this.apply(theme), () => {});
  }

  apply(theme: string) {
    this.current = theme;
    localStorage.setItem(KEY, theme);
    const root = document.documentElement;
    if (DESIGNED.includes(theme)) root.dataset.design = theme;
    else delete root.dataset.design;
  }
}

export const theme = new ThemeState();
