<script lang="ts">
  import { iconExplicit, iconMore, iconPlay, iconPlaylistPlus, iconVolumeHigh } from "../icons";
  import type { Item } from "../api";
  import { sized } from "../format";
  import { itemMenu, type RowActions } from "../menus";
  import { player } from "../state/player.svelte";
  import { router } from "../state/router.svelte";
  import { ui } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
  import LikeButtons from "./LikeButtons.svelte";
  import Runs from "./Runs.svelte";
  import { t } from "../i18n";

  /** `compact`: ana sayfa ve arama (iki satır). `table`: sanatçı, albüm, liste (sütunlar). */
  let { item, variant, actions = null, onAdd = null }:
    { item: Item; variant: "compact" | "table" | "album"; actions?: RowActions | null; onAdd?: ((item: Item) => void) | null } = $props();
  const current = $derived(!!item.videoId && item.videoId === player.videoId);

  function activate() {
    if (item.kind !== "track" && item.link) router.browse(item.link.browseId, item.link.params);
    else player.openItem(item);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div oncontextmenu={(event) => ui.openMenu(event, itemMenu(item, actions))} class={["row", variant, { current, artist: item.kind === "artist" }]}>
  <button class="lead" aria-label={item.videoId ? t("Play {0}", item.title) : item.title} onclick={activate}>
    {#if item.thumbnail}<img src={sized(item.thumbnail, 120)} alt="" loading="lazy" decoding="async" />
    {:else}<span class="index">{item.index ?? ""}</span>{/if}
    <span class="overlay">{#if current && player.playing}<Icon path={iconVolumeHigh} />{:else}<Icon path={iconPlay} size={18} />{/if}</span>
  </button>
  {#if item.thumbnail && item.index}<span class="index rank">{item.index}</span>{/if}
  <div class="text">
    <button class="title ellipsis" onclick={activate}>{item.title}</button>
    {#if variant !== "table"}
      <p class="ellipsis">
        {#if item.explicit}<span class="explicit" title={t("Explicit")}><Icon path={iconExplicit} size={16} /></span>{/if}
        {#each item.columns as runs, i}{#if i}{" • "}{/if}<Runs {runs} />{/each}
      </p>
    {/if}
  </div>
  {#if variant === "table"}
    {#each item.columns as runs}<p class="column ellipsis"><Runs {runs} /></p>{/each}
  {/if}
  <div class="tools">
    {#if item.videoId && variant !== "compact"}<LikeButtons videoId={item.videoId} like={item.like} />{/if}
    <button class="icon-button" aria-label={t("More actions")} onclick={(event) => ui.openMenu(event, itemMenu(item, actions))}><Icon path={iconMore} /></button>
  </div>
  {#if item.duration}<span class="duration">{item.duration}</span>{/if}
  {#if onAdd && item.videoId}
    <button class="icon-button" title={t("Add to playlist")} aria-label={t("Add {0} to playlist", item.title)} onclick={() => onAdd(item)}><Icon path={iconPlaylistPlus} /></button>
  {/if}
</div>

<style>
  .row { display: flex; align-items: center; gap: 16px; min-width: 0; padding: 0 8px; }
  .lead { position: relative; display: grid; place-items: center; flex: none; width: 48px; height: 48px; overflow: hidden; border-radius: var(--radius-thumb); }
  .artist .lead { border-radius: 50%; }
  img { width: 100%; height: 100%; }
  .index { color: var(--text-3); font-size: 16px; font-weight: 500; }
  .rank { flex: none; width: 40px; color: var(--text); text-align: center; }
  .overlay { position: absolute; inset: 0; display: grid; place-items: center; background: rgb(0 0 0 / 0.6); color: #fff; opacity: 0; }
  /* Kapağı olmayan satırda simge, sıra numarasının yerine geçer. */
  .index + .overlay { background: none; color: var(--text); }
  .row:hover .lead .index, .current .lead .index, .lead:focus-visible .index { visibility: hidden; }
  .row:hover .overlay, .current .overlay, .lead:focus-visible .overlay { opacity: 1; }
  .text { display: grid; flex: 1; gap: 3px; min-width: 0; justify-items: start; }
  .title { max-width: 100%; font-weight: 500; text-align: left; }
  p { max-width: 100%; color: var(--text-2); }
  .explicit { vertical-align: -3px; }
  .tools { display: flex; flex: none; }
  /* Verilen oy her zaman, diğer düğmeler satırın üstüne gelince görünür. */
  .tools :global(button:not([aria-pressed="true"])) { opacity: 0; }
  .compact .tools { width: 0; overflow: hidden; }
  .row:hover .tools, .tools:focus-within { width: auto; }
  .row:hover .tools :global(button), .tools:focus-within :global(button) { opacity: 1; }
  .duration { color: var(--text-2); }
  .compact { padding: 0; }
  .table { height: 49px; border-bottom: 1px solid rgb(var(--ink) / 0.1); }
  .table .lead { width: 32px; height: 32px; }
  .table .text { flex: 1.6; }
  .column { flex: 1; }
  .album { height: 68px; border-radius: 8px; }
  .album .text { gap: 8px; }
  .album .title, .album p { font-size: 16px; line-height: 19.2px; }
  .album .duration { font-size: 16px; }
  .album:hover { background: rgb(var(--ink) / 0.05); }
</style>
