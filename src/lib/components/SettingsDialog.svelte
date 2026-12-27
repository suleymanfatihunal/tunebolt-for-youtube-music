<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { getSettings, getShortcuts, saveSettings, type Settings, type ShortcutInfo, type Theme } from "../api";
  import { theme } from "../state/theme.svelte";
  import { ui } from "../state/ui.svelte";
  import { updater } from "../state/update.svelte";
  import Status from "./Status.svelte";
  import { t } from "../i18n";

  type Toggle = Exclude<keyof Settings, "theme">;
  const groups: { title: string; toggles: { key: Toggle; label: string; detail: string }[] }[] = [
    {
      title: t("App"),
      toggles: [
        { key: "closeToTray", label: t("Keep running when closed"), detail: t("Music keeps playing. Open or quit the app from its icon next to the clock.") },
        { key: "autostart", label: t("Start with Windows"), detail: t("The window stays hidden and the app waits next to the clock.") },
        { key: "alwaysOnTop", label: t("Always on top"), detail: t("The miniplayer stays on top even when this is off.") },
        { key: "notifications", label: t("Song notifications"), detail: t("Shown only while the window is out of sight.") },
      ],
    },
    {
      title: t("Player"),
      toggles: [{ key: "syncedLyrics", label: t("Synced lyrics"), detail: t("The playing song's title, artist and length are looked up on lrclib.net.") }],
    },
    {
      title: t("Keyboard"),
      toggles: [{ key: "shortcuts", label: t("Global shortcuts"), detail: t("They also work while you are using another app.") }],
    },
  ];

  const themes: [Theme, string][] = [
    ["dark", t("Dark")], ["light", t("Light")], ["auto", t("Same as Windows")],
    ["cover", t("Song cover")], ["midnight", t("Midnight")], ["sunset", t("Sunset")], ["forest", t("Forest")],
  ];

  let settings = $state.raw<Settings | null>(null);
  let shortcuts = $state.raw<ShortcutInfo[]>([]);
  let version = $state("");
  let error = $state<string | null>(null);
  let element: HTMLDialogElement;
  const close = () => (ui.dialog = null);

  async function load() {
    error = null;
    try {
      [settings, shortcuts, version] = await Promise.all([getSettings(), getShortcuts(), getVersion()]);
    } catch (cause) {
      error = String(cause);
    }
  }

  /** Uygulanamayan ayar eski haline döner. */
  async function change(part: Partial<Settings>) {
    if (!settings) return;
    const before = settings;
    settings = { ...settings, ...part };
    error = null;
    try {
      await saveSettings(settings);
      if (part.theme) theme.apply(part.theme);
      if ("shortcuts" in part) shortcuts = await getShortcuts();
    } catch (cause) {
      settings = before;
      error = String(cause);
    }
  }

  $effect(() => {
    element.showModal();
    load();
  });
</script>

<dialog bind:this={element} onclose={close} onclick={(event) => event.target === element && close()} aria-labelledby="settings-title">
  <h2 id="settings-title">{t("Settings")}</h2>
  {#if settings}
    <div class="body">
      <h3>{t("Appearance")}</h3>
      <div class="themes" role="radiogroup" aria-label={t("Theme")}>
        {#each themes as [id, label] (id)}
          <label>
            <input type="radio" name="theme" value={id} checked={settings.theme === id} onchange={() => change({ theme: id })} />
            <span class="sample {id}" data-theme={id}></span>
            {label}
          </label>
        {/each}
      </div>
      {#each groups as { title, toggles } (title)}
        <h3>{title}</h3>
        {#each toggles as { key, label, detail } (key)}
          <label class="row">
            <span><b>{label}</b><span>{detail}</span></span>
            <input type="checkbox" role="switch" checked={settings[key]} onchange={(event) => change({ [key]: event.currentTarget.checked })} />
          </label>
        {/each}
      {/each}
      <dl class={{ off: !settings.shortcuts }}>
        {#each shortcuts as { action, key, active } (key)}
          <dt>{action}{#if settings.shortcuts && !active}<em>{t("Another app is using these keys")}</em>{/if}</dt>
          <dd><kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>{key}</kbd></dd>
        {/each}
      </dl>
      <h3>{t("Updates")}</h3>
      <div class="row">
        <span>
          <b>TuneBolt {version}</b>
          <span role="status">
            {#if updater.error}{updater.error}
            {:else if updater.step === "checking"}{t("Checking…")}
            {:else if updater.step === "current"}{t("You have the latest version.")}
            {:else if updater.step === "found"}{t("Version {0} is ready. Music stops while it installs, then the app reopens.", updater.version)}
            {:else if updater.step === "downloading"}{t("Downloading version {0}: {1}%", updater.version, updater.percent)}
            {:else if updater.step === "installing"}{t("Installing…")}{/if}
          </span>
        </span>
        {#if updater.step === "found"}<button class="pill filled" onclick={() => updater.install()}>{t("Update")}</button>
        {:else}<button class="pill outlined" disabled={updater.busy} onclick={() => updater.check()}>{t("Check for updates")}</button>{/if}
      </div>
      {#if updater.step === "found" && updater.notes}<p>{updater.notes}</p>{/if}
    </div>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  {:else if error}<Status message={error} onRetry={load} />
  {:else}<Status loading />{/if}
  <footer><button class="pill filled" onclick={close}>{t("Close")}</button></footer>
</dialog>

<style>
  dialog { width: min(560px, calc(100vw - 32px)); }
  .body { max-height: calc(100vh - 220px); margin: 0 -12px; padding: 0 12px; overflow: hidden auto; }
  h3 { padding: 16px 0 4px; color: var(--text-2); font-size: 14px; font-weight: 500; }
  h3:first-child { padding-top: 0; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 24px; min-height: 48px; padding: 8px 0; }
  .row > span { display: grid; gap: 4px; color: var(--text-2); line-height: 1.3; }
  b { color: var(--text); font-weight: 500; }
  .themes { display: grid; grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 16px 12px; padding: 8px 0; }
  .themes label { position: relative; display: grid; gap: 8px; justify-items: center; color: var(--text-2); font-size: 12px; text-align: center; cursor: pointer; }
  .themes label:has(:checked) { color: var(--text); font-weight: 500; }
  .themes input { position: absolute; opacity: 0; }
  /* Küçük pencere: sayfanın zemini, iki kapak ve altta oynatıcı. */
  .sample { position: relative; width: 100%; height: 64px; overflow: hidden; border-radius: 10px; background: var(--page); box-shadow: 0 0 0 1px rgb(var(--ink) / 0.15); transition: box-shadow 0.2s, transform 0.25s cubic-bezier(0.34, 1.56, 0.64, 1); }
  .sample::before { content: ""; position: absolute; top: 14px; left: 14px; width: 18px; height: 18px; border-radius: 4px; background: var(--shape); box-shadow: 26px 0 var(--shape), 52px 0 var(--shape); }
  .sample::after { content: ""; position: absolute; inset: auto 0 0; height: 14px; border-top: 2px solid var(--progress); background: var(--player); }
  .sample { --shape: rgb(255 255 255 / 0.28); }
  .sample.dark { --page: #030303; --player: #212121; --progress: #f03; }
  .sample.light { --page: #fff; --player: #f2f2f2; --progress: #f03; --shape: rgb(0 0 0 / 0.16); }
  .sample.auto { --page: linear-gradient(115deg, #030303 50%, #fff 50.5%); --player: linear-gradient(115deg, #212121 50%, #f2f2f2 50.5%); --progress: #f03; --shape: rgb(128 128 128 / 0.5); }
  .themes label:hover .sample { box-shadow: 0 0 0 1px rgb(var(--ink) / 0.4); }
  .themes label:active .sample { transform: scale(0.96); }
  .themes :checked + .sample { box-shadow: 0 0 0 2px var(--bar), 0 0 0 4px var(--text); }
  .themes :focus-visible + .sample { outline: 2px solid var(--text); outline-offset: 6px; }
  [role="switch"] { position: relative; flex: none; width: 36px; height: 14px; margin: 3px 0; border-radius: 7px; background: rgb(var(--ink) / 0.3); appearance: none; cursor: pointer; transition: background 0.15s; }
  [role="switch"]::after { content: ""; position: absolute; top: -3px; left: 0; width: 20px; height: 20px; border-radius: 50%; background: #bdbdbd; box-shadow: 0 1px 4px rgb(0 0 0 / 0.4); transition: transform 0.15s, background 0.15s; }
  [role="switch"]:checked { background: rgb(62 166 255 / 0.5); }
  [role="switch"]:checked::after { background: #3ea6ff; transform: translateX(16px); }
  dl { display: grid; grid-template-columns: 1fr auto; gap: 8px; margin: 4px 0 0; color: var(--text-2); }
  .off { opacity: 0.5; }
  dd { margin: 0; }
  em { display: block; margin-top: 2px; color: var(--text); font-size: 12px; font-style: normal; }
  kbd { padding: 2px 6px; border: 1px solid var(--outline); border-radius: 4px; font: inherit; font-size: 12px; }
  p { padding: 4px 0 0; color: var(--text-2); line-height: 1.4; white-space: pre-line; }
  .error { padding-top: 16px; color: var(--text); }
  footer { display: flex; justify-content: flex-end; margin-top: 16px; }
</style>
