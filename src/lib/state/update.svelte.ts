import { checkUpdate, installUpdate } from "../api";

type Step = "idle" | "checking" | "current" | "found" | "downloading" | "installing";

/** Güncelleme; Ayarlar penceresi kapansa da indirme sürdüğü için uygulama boyunca tek nesnedir. */
class Updater {
  step = $state<Step>("idle");
  version = $state("");
  notes = $state<string | null>(null);
  percent = $state(0);
  error = $state<string | null>(null);
  busy = $derived(this.step === "checking" || this.step === "downloading" || this.step === "installing");

  async check() {
    this.error = null;
    this.step = "checking";
    try {
      const found = await checkUpdate();
      this.version = found?.version ?? "";
      this.notes = found?.notes ?? null;
      this.step = found ? "found" : "current";
    } catch (cause) {
      this.error = String(cause);
      this.step = "idle";
    }
  }

  /** Kurulum başlayınca uygulama kapanır; buraya yalnızca hata olursa dönülür. */
  async install() {
    this.error = null;
    this.percent = 0;
    this.step = "downloading";
    try {
      await installUpdate((percent) => {
        this.percent = percent;
        if (percent === 100) this.step = "installing";
      });
    } catch (cause) {
      this.error = String(cause);
      this.step = "found";
    }
  }
}

export const updater = new Updater();
