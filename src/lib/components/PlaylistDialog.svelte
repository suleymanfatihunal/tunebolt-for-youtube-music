<script lang="ts">
  import { mdiCheck, mdiPlus } from "@mdi/js";
  import { untrack } from "svelte";
  import { getPlaylistOptions, type PlaylistOption, type Privacy } from "../api";
  import { sized } from "../format";
  import { library } from "../state/library.svelte";
  import { ui, type Dialog } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
  import Status from "./Status.svelte";

  let { dialog }: { dialog: Dialog } = $props();
  const initial = untrack(() => dialog);
  let title = $state(initial.kind === "edit" ? initial.title : "");
  let description = $state(initial.kind === "edit" ? initial.description : "");
  let privacy = $state<Privacy>(initial.kind === "edit" ? initial.privacy : "PRIVATE");
  let options = $state.raw<PlaylistOption[] | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let element: HTMLDialogElement;

  const heading = { save: "Oynatma listesine kaydet", create: "Yeni oynatma listesi", edit: "Oynatma listesini düzenle", delete: "Oynatma listesi silinsin mi?" };
  const close = () => (ui.dialog = null);

  async function loadOptions(videoId: string) {
    error = null;
    try {
      options = await getPlaylistOptions(videoId);
    } catch (cause) {
      error = String(cause);
    }
  }

  $effect(() => {
    element.showModal();
    if (initial.kind === "save") untrack(() => loadOptions(initial.videoId));
  });

  /** Başarısız olursa pencere açık kalır; yazılanlar kaybolmaz. */
  async function finish(action: Promise<boolean>) {
    busy = true;
    if (await action) close();
    busy = false;
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (dialog.kind === "create") finish(library.create({ title, description, privacy }, dialog.videoId));
    else if (dialog.kind === "edit") finish(library.edit(dialog.playlistId, { kind: "details", title, description, privacy }, "Oynatma listesi güncellendi"));
    else if (dialog.kind === "delete") finish(library.delete(dialog.playlistId));
  }
</script>

<dialog bind:this={element} onclose={close} onclick={(event) => event.target === element && close()} aria-labelledby="dialog-title">
  <form onsubmit={submit}>
    <h2 id="dialog-title">{heading[dialog.kind]}</h2>
    {#if dialog.kind === "save"}
      <div class="options">
        {#if error}<Status message={error} onRetry={() => initial.kind === "save" && loadOptions(initial.videoId)} />
        {:else if !options}<Status loading />
        {:else}
          {#each options as option (option.playlistId)}
            <button type="button" class="option" disabled={busy || option.contains}
              onclick={() => dialog.kind === "save" && finish(library.edit(option.playlistId, { kind: "add", videoId: dialog.videoId }, `${option.title} listesine kaydedildi`))}>
              {#if option.thumbnail}<img src={sized(option.thumbnail, 96)} alt="" />{:else}<span class="blank"></span>{/if}
              <span class="text"><b class="ellipsis">{option.title}</b>{#if option.detail}<span class="ellipsis">{option.detail}</span>{/if}</span>
              {#if option.contains}<Icon path={mdiCheck} />{/if}
            </button>
          {:else}<Status message="Henüz oynatma listen yok" />{/each}
        {/if}
      </div>
      <footer>
        <button type="button" class="pill filled" onclick={() => dialog.kind === "save" && (ui.dialog = { kind: "create", videoId: dialog.videoId })}>
          <Icon path={mdiPlus} size={20} /> Yeni oynatma listesi
        </button>
      </footer>
    {:else}
      {#if dialog.kind === "delete"}
        <p>“{dialog.title}” listesi YouTube hesabından kalıcı olarak silinir. Bu işlem geri alınamaz.</p>
      {:else}
        <!-- svelte-ignore a11y_autofocus -->
        <label>Başlık <input bind:value={title} required maxlength="150" autofocus /></label>
        <label>Açıklama <textarea bind:value={description} rows="3" maxlength="5000"></textarea></label>
        <label>Gizlilik
          <select bind:value={privacy}>
            <option value="PUBLIC">Herkese açık</option>
            <option value="UNLISTED">Liste dışı</option>
            <option value="PRIVATE">Gizli</option>
          </select>
        </label>
      {/if}
      <footer>
        <button type="button" class="pill" onclick={close}>İptal</button>
        <button class="pill filled" disabled={busy || (dialog.kind !== "delete" && !title.trim())}>
          {{ create: "Oluştur", edit: "Kaydet", delete: "Sil" }[dialog.kind]}
        </button>
      </footer>
    {/if}
  </form>
</dialog>

<style>
  dialog { width: min(480px, calc(100vw - 32px)); padding: 24px; border: 0; border-radius: 12px; background: var(--bar); color: var(--text); box-shadow: 0 8px 40px rgb(0 0 0 / 0.6); }
  dialog::backdrop { background: rgb(0 0 0 / 0.6); }
  h2 { margin-bottom: 20px; font-size: 20px; }
  p { color: var(--text-2); line-height: 1.5; }
  label { display: grid; gap: 6px; margin-bottom: 16px; color: var(--text-2); font-size: 12px; }
  input, textarea, select { width: 100%; padding: 10px 12px; border: 1px solid var(--outline); border-radius: 4px; background: var(--bg); color: var(--text); font: inherit; font-size: 14px; resize: none; user-select: text; }
  footer { display: flex; justify-content: flex-end; gap: 8px; margin-top: 24px; }
  .options { max-height: 50vh; margin: 0 -12px; overflow: hidden auto; }
  .option { display: flex; align-items: center; gap: 16px; width: 100%; padding: 8px 12px; border-radius: 8px; text-align: left; }
  .option:hover:not(:disabled) { background: var(--hover); }
  .option:disabled { opacity: 0.6; }
  .option img, .blank { width: 48px; height: 48px; border-radius: 2px; background: var(--surface); }
  .text { display: grid; flex: 1; gap: 3px; min-width: 0; color: var(--text-2); }
  b { color: var(--text); font-weight: 500; }
</style>
