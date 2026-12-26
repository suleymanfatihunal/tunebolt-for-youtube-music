<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { getSettings, getShortcuts, saveSettings, type Settings, type ShortcutInfo } from "../api";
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
      <label class="row">
        <span><b>{t("Theme")}</b></span>
        <select value={settings.theme} onchange={(event) => change({ theme: event.currentTarget.value as Settings["theme"] })}>
          <option value="dark">{t("Dark")}</option>
          <option value="light">{t("Light")}</option>
          <option value="auto">{t("Same as Windows")}</option>
        </select>
      </label>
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
  select { padding: 8px 12px; border: 1px solid var(--outline); border-radius: 4px; background: var(--bg); color: var(--text); font: inherit; }
  input { position: relative; flex: none; width: 36px; height: 14px; margin: 3px 0; border-radius: 7px; background: rgb(var(--ink) / 0.3); appearance: none; cursor: pointer; transition: background 0.15s; }
  input::after { content: ""; position: absolute; top: -3px; left: 0; width: 20px; height: 20px; border-radius: 50%; background: #bdbdbd; box-shadow: 0 1px 4px rgb(0 0 0 / 0.4); transition: transform 0.15s, background 0.15s; }
  input:checked { background: rgb(62 166 255 / 0.5); }
  input:checked::after { background: #3ea6ff; transform: translateX(16px); }
  dl { display: grid; grid-template-columns: 1fr auto; gap: 8px; margin: 4px 0 0; color: var(--text-2); }
  .off { opacity: 0.5; }
  dd { margin: 0; }
  em { display: block; margin-top: 2px; color: var(--text); font-size: 12px; font-style: normal; }
  kbd { padding: 2px 6px; border: 1px solid var(--outline); border-radius: 4px; font: inherit; font-size: 12px; }
  p { padding: 4px 0 0; color: var(--text-2); line-height: 1.4; white-space: pre-line; }
  .error { padding-top: 16px; color: var(--text); }
  footer { display: flex; justify-content: flex-end; margin-top: 16px; }
</style>
