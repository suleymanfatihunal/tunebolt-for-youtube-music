<script lang="ts">
  import { mdiAlphaEBox, mdiPlay, mdiVolumeHigh } from "@mdi/js";
  import type { Item } from "../api";
  import { sized } from "../format";
  import { player } from "../state/player.svelte";
  import { router } from "../state/router.svelte";
  import Icon from "./Icon.svelte";
  import Runs from "./Runs.svelte";

  /** `compact`: ana sayfa ve arama (iki satır). `table`: sanatçı, albüm, liste (sütunlar). */
  let { item, variant }: { item: Item; variant: "compact" | "table" | "album" } = $props();
  const current = $derived(!!item.videoId && item.videoId === player.snapshot.videoId);

  function activate() {
    if (item.kind !== "track" && item.link) router.browse(item.link.browseId, item.link.params);
    else player.openItem(item);
  }
</script>

<div class={["row", variant, { current, artist: item.kind === "artist" }]}>
  <button class="lead" aria-label={item.videoId ? `${item.title} çal` : item.title} onclick={activate}>
    {#if item.thumbnail}<img src={sized(item.thumbnail, 120)} alt="" loading="lazy" decoding="async" />
    {:else}<span class="index">{item.index ?? ""}</span>{/if}
    <span class="overlay"><Icon path={current && player.snapshot.playing ? mdiVolumeHigh : mdiPlay} /></span>
  </button>
  <div class="text">
    <button class="title ellipsis" onclick={activate}>{item.title}</button>
    {#if variant !== "table"}
      <p class="ellipsis">
        {#if item.explicit}<span class="explicit" title="Müstehcen"><Icon path={mdiAlphaEBox} size={16} /></span>{/if}
        {#each item.columns as runs, i}{#if i}{" • "}{/if}<Runs {runs} />{/each}
      </p>
    {/if}
  </div>
  {#if variant === "table"}
    {#each item.columns as runs}<p class="column ellipsis"><Runs {runs} /></p>{/each}
  {/if}
  {#if item.duration}<span class="duration">{item.duration}</span>{/if}
</div>

<style>
  .row { display: flex; align-items: center; gap: 16px; min-width: 0; padding: 0 8px; }
  .lead { position: relative; display: grid; place-items: center; flex: none; width: 48px; height: 48px; overflow: hidden; border-radius: 2px; }
  .artist .lead { border-radius: 50%; }
  img { width: 100%; height: 100%; }
  .index { color: var(--text-3); font-size: 16px; font-weight: 500; }
  .overlay { position: absolute; inset: 0; display: grid; place-items: center; background: rgb(0 0 0 / 0.6); opacity: 0; }
  .album .overlay { background: var(--bg); }
  .row:hover .overlay, .current .overlay, .lead:focus-visible .overlay { opacity: 1; }
  .text { display: grid; flex: 1; gap: 3px; min-width: 0; justify-items: start; }
  .title { max-width: 100%; font-weight: 500; text-align: left; }
  p { max-width: 100%; color: var(--text-2); }
  .explicit { vertical-align: -3px; }
  .duration { color: var(--text-2); }
  .compact { padding: 0; }
  .table { height: 49px; border-bottom: 1px solid rgb(255 255 255 / 0.1); }
  .table .lead { width: 32px; height: 32px; }
  .table .text { flex: 1.6; }
  .column { flex: 1; }
  .album { height: 68px; border-radius: 8px; }
  .album .title { font-size: 16px; }
  .album .duration { font-size: 16px; }
  .album:hover { background: rgb(255 255 255 / 0.05); }
</style>
