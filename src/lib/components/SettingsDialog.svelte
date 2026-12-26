<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { getSettings, getShortcuts, saveSettings, type Settings, type ShortcutInfo } from "../api";
  import { ui } from "../state/ui.svelte";
  import { updater } from "../state/update.svelte";
  import Status from "./Status.svelte";

  type Toggle = Exclude<keyof Settings, "theme">;
  const groups: { title: string; toggles: { key: Toggle; label: string; detail: string }[] }[] = [
    {
      title: "Uygulama",
      toggles: [
        { key: "closeToTray", label: "Kapatınca arka planda çalış", detail: "Müzik sürer. Uygulama, saatin yanındaki simgesinden açılır ya da kapatılır." },
        { key: "autostart", label: "Bilgisayarla birlikte başlat", detail: "Pencere açılmaz, uygulama saatin yanında bekler." },
        { key: "alwaysOnTop", label: "Pencereyi her zaman üstte tut", detail: "Mini oynatıcı bu ayar kapalıyken de üstte kalır." },
        { key: "notifications", label: "Yeni şarkıyı bildir", detail: "Yalnızca pencere görünmüyorken bildirim gelir." },
      ],
    },
    {
      title: "Klavye",
      toggles: [{ key: "shortcuts", label: "Genel kısayollar", detail: "Başka bir programdayken de çalışır." }],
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
  <h2 id="settings-title">Ayarlar</h2>
  {#if settings}
    <div class="body">
      <h3>Görünüm</h3>
      <label class="row">
        <span><b>Tema</b></span>
        <select value={settings.theme} onchange={(event) => change({ theme: event.currentTarget.value as Settings["theme"] })}>
          <option value="dark">Koyu</option>
          <option value="light">Açık</option>
          <option value="auto">Windows ile aynı</option>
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
          <dt>{action}{#if settings.shortcuts && !active}<em>Bu tuşları başka bir program kullanıyor</em>{/if}</dt>
          <dd><kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>{key}</kbd></dd>
        {/each}
      </dl>
      <h3>Güncelleme</h3>
      <div class="row">
        <span>
          <b>YTM Desktop {version}</b>
          <span role="status">
            {#if updater.error}{updater.error}
            {:else if updater.step === "checking"}Denetleniyor…
            {:else if updater.step === "current"}En güncel sürümü kullanıyorsun.
            {:else if updater.step === "found"}Sürüm {updater.version} hazır. Kurulurken müzik durur, bitince uygulama yeniden açılır.
            {:else if updater.step === "downloading"}Sürüm {updater.version} indiriliyor: %{updater.percent}
            {:else if updater.step === "installing"}Kuruluyor…{/if}
          </span>
        </span>
        {#if updater.step === "found"}<button class="pill filled" onclick={() => updater.install()}>Güncelle</button>
        {:else}<button class="pill outlined" disabled={updater.busy} onclick={() => updater.check()}>Güncellemeleri denetle</button>{/if}
      </div>
      {#if updater.step === "found" && updater.notes}<p>{updater.notes}</p>{/if}
    </div>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  {:else if error}<Status message={error} onRetry={load} />
  {:else}<Status loading />{/if}
  <footer><button class="pill filled" onclick={close}>Kapat</button></footer>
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
