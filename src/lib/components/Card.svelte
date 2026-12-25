<script lang="ts">
  import { mdiDotsVertical, mdiPlay } from "@mdi/js";
  import type { Item } from "../api";
  import { sized } from "../format";
  import { itemMenu } from "../menus";
  import { player } from "../state/player.svelte";
  import { hashOf, router } from "../state/router.svelte";
  import { ui } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
  import Runs from "./Runs.svelte";

  let { item }: { item: Item } = $props();
  const playable = $derived(!!(item.videoId || item.playlistId));
  const isVideo = $derived(!!item.thumbnail?.includes("i.ytimg.com"));

  function open() {
    if (item.link) router.browse(item.link.browseId, item.link.params);
    else if (playable) player.openItem(item);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<article oncontextmenu={(event) => ui.openMenu(event, itemMenu(item))} class={{ artist: item.kind === "artist", video: isVideo }}>
  <div class="cover" data-prefetch={item.link ? hashOf({ name: "browse", ...item.link }) : undefined}>
    <button class="open" aria-label={item.title} onclick={open}>
      <img src={sized(item.thumbnail, 360)} alt="" loading="lazy" decoding="async" />
    </button>
    {#if playable && item.kind !== "artist"}
      <button class="play" aria-label={`${item.title} çal`} onclick={() => player.openItem(item)}><Icon path={mdiPlay} size={28} /></button>
    {/if}
    <button class="menu" aria-label="İşlem menüsü" onclick={(event) => ui.openMenu(event, itemMenu(item))}><Icon path={mdiDotsVertical} /></button>
  </div>
  <button class="title" onclick={open}>{item.title}</button>
  <p>{#each item.columns as runs}<Runs {runs} />{/each}</p>
</article>

<style>
  article { width: var(--card); }
  .video { width: calc(var(--card) * 16 / 9); }
  .cover { position: relative; overflow: hidden; border-radius: 4px; background: var(--surface); }
  .artist .cover { border-radius: 50%; }
  .open { display: block; width: 100%; }
  img { width: 100%; aspect-ratio: 1; }
  .video img { aspect-ratio: 16 / 9; }
  .open::after { content: ""; position: absolute; inset: 0; background: linear-gradient(rgb(0 0 0 / 0.6), transparent); opacity: 0; transition: opacity 0.2s; }
  .cover:hover .open::after { opacity: 1; }
  .play { position: absolute; right: 12px; bottom: 12px; display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; background: rgb(0 0 0 / 0.6); opacity: 0; transition: opacity 0.2s, transform 0.1s; }
  .cover:hover .play, .play:focus-visible { opacity: 1; }
  .menu { position: absolute; top: 4px; right: 4px; display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; opacity: 0; transition: opacity 0.2s; }
  .artist .menu { inset: 0 0 auto; margin: 8px auto; }
  .cover:hover .menu, .menu:focus-visible { opacity: 1; }
  .menu:hover { background: rgb(0 0 0 / 0.6); }
  .play:hover { background: #000; transform: scale(1.1); }
  .title { display: -webkit-box; margin-top: 16px; overflow: hidden; font-weight: 500; text-align: left; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .title:hover { text-decoration: underline; }
  p { display: -webkit-box; margin-top: 3px; overflow: hidden; color: var(--text-2); -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .artist { text-align: center; }
  .artist .title { width: 100%; text-align: center; }
</style>
