<script lang="ts">
  import { mdiBookmark, mdiBookmarkOutline, mdiDotsVertical, mdiPencil, mdiPlay, mdiRadioTower, mdiShuffle } from "@mdi/js";
  import type { PageHeader } from "../api";
  import { sized } from "../format";
  import { headerMenu } from "../menus";
  import { library } from "../state/library.svelte";
  import { player } from "../state/player.svelte";
  import { ui } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
  import Runs from "./Runs.svelte";

  let { header, browseId }: { header: PageHeader; browseId: string } = $props();
  // Sayfadaki ilk durumdan başlar, kullanıcı değiştirdikçe burada güncellenir.
  let saved = $derived(header.library?.saved ?? false);
  let subscribed = $derived(header.subscription?.subscribed ?? false);

  async function toggleSaved(playlistId: string) {
    saved = !saved;
    if (!(await library.setSaved(playlistId, saved))) saved = !saved;
  }

  async function toggleSubscribed(channelId: string) {
    subscribed = !subscribed;
    if (!(await library.setSubscribed(channelId, subscribed))) subscribed = !subscribed;
  }
  let expanded = $state(false);
  const long = $derived((header.description?.length ?? 0) > 140);
</script>

{#snippet description()}
  {#if header.description}
    <p class={["description", { expanded }]}>{header.description}</p>
    {#if long}<button class="more" onclick={() => (expanded = !expanded)}>{expanded ? "DAHA AZ" : "DAHA FAZLA"}</button>{/if}
  {/if}
{/snippet}

{#if header.kind === "artist"}
  <div class="artist">
    {#if header.thumbnail}<img class="hero" src={sized(header.thumbnail, 1600, 667)} alt="" />{/if}
    <h1>{header.title}</h1>
    <p class="secondary"><Runs runs={header.subtitle} /></p>
    {@render description()}
    <div class="actions">
      {#if header.shuffle}<button class="pill filled" onclick={() => player.open(header.shuffle!)}><Icon path={mdiShuffle} /> Karıştır</button>{/if}
      {#if header.radio}<button class="pill filled" onclick={() => player.open(header.radio!)}><Icon path={mdiRadioTower} /> Mix</button>{/if}
      {#if header.subscription}
        <button class={["pill", "outlined", { subscribe: !subscribed }]} aria-pressed={subscribed} onclick={() => toggleSubscribed(header.subscription!.channelId)}>
          {subscribed ? "Abone olundu" : "Abone ol"} {header.subscription.count ?? ""}
        </button>
      {/if}
      <button class="icon-button" aria-label="İşlem menüsü" onclick={(event) => ui.openMenu(event, headerMenu(header, browseId))}><Icon path={mdiDotsVertical} /></button>
    </div>
  </div>
{:else if header.kind === "album"}
  <div class="album">
    {#if header.strapline.length}<p class="strapline"><Runs runs={header.strapline} /></p>{/if}
    {#if header.thumbnail}<img class="cover" src={sized(header.thumbnail, 544)} alt="" />{/if}
    <h1>{header.title}</h1>
    <p class="secondary"><Runs runs={header.subtitle} /><br /><Runs runs={header.secondSubtitle} /></p>
    <div class="actions">
      {#if header.editable}
        <button class="round" title="Düzenle" aria-label="Oynatma listesini düzenle"
          onclick={() => (ui.dialog = { kind: "edit", title: header.title, description: header.description ?? "", ...header.editable! })}><Icon path={mdiPencil} /></button>
      {:else if header.library}
        <button class="round" title={saved ? "Kitaplıktan kaldır" : "Kitaplığa kaydet"} aria-label="Kitaplığa kaydet" aria-pressed={saved}
          onclick={() => toggleSaved(header.library!.playlistId)}><Icon path={saved ? mdiBookmark : mdiBookmarkOutline} /></button>
      {/if}
      {#if header.play}<button class="round big" title="Oynat" aria-label="Oynat" onclick={() => player.open(header.play!)}><Icon path={mdiPlay} size={36} /></button>{/if}
      <button class="round" title="İşlem menüsü" aria-label="İşlem menüsü" onclick={(event) => ui.openMenu(event, headerMenu(header, browseId))}><Icon path={mdiDotsVertical} /></button>
    </div>
    {@render description()}
  </div>
{:else}
  <h1 class="plain">{header.title}</h1>
{/if}

<style>
  h1 { font-size: 28px; font-weight: 700; line-height: 1.35; }
  .plain { margin-bottom: 32px; font-size: 34px; }
  .secondary { color: var(--text-2); }
  .description { display: -webkit-box; overflow: hidden; line-height: 20px; white-space: pre-line; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; user-select: text; }
  .description.expanded { display: block; }
  .more { margin-top: 8px; font-weight: 500; }
  .actions { display: flex; align-items: center; gap: 8px; }

  .artist { display: flex; flex-direction: column; align-items: flex-start; justify-content: flex-end; min-height: 359px; padding-bottom: 8px; margin-bottom: 64px; }
  .hero { position: absolute; z-index: -1; inset: 0 0 auto; width: 100%; height: 423px; object-position: top; mask-image: linear-gradient(#000, transparent); opacity: 0.9; }
  .artist .secondary { margin: 4px 0 16px; }
  .artist .description { max-width: 660px; }
  .artist .actions { margin-top: 20px; }
  .subscribe { color: rgb(255 85 119); }
  .artist .pill { min-width: 136px; }

  .album { display: flex; flex-direction: column; align-items: center; width: 261px; text-align: center; }
  .strapline { margin: 8px 0 16px; }
  .cover { width: 245px; height: 245px; border-radius: 12px; }
  .album h1 { margin-top: 16px; font-size: 20px; }
  .album .secondary { margin-top: 8px; line-height: 1.35; }
  .album .actions { gap: 32px; margin: 24px 0; }
  .round { display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; background: var(--chip); }
  .round:hover { background: var(--hover-strong); }
  .round.big { width: 64px; height: 64px; background: var(--button); color: var(--button-text); }
  .round.big:hover { transform: scale(1.04); }
</style>
