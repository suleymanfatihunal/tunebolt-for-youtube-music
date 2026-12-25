<script lang="ts">
  import { mdiEmoticonOutline, mdiMusicCircleOutline, mdiPodcast, mdiTrendingUp } from "@mdi/js";
  import type { Item } from "../api";
  import { hashOf, router } from "../state/router.svelte";
  import Icon from "./Icon.svelte";

  const ICONS: Record<string, string> = {
    MUSIC_NEW_RELEASE: mdiMusicCircleOutline,
    TRENDING_UP: mdiTrendingUp,
    STICKER_EMOTICON: mdiEmoticonOutline,
    BROADCAST: mdiPodcast,
  };

  /** Sayfa düğmesi: simgeli olan Keşfet'in başındadır, renkli şeritli olan ruh hali veya türdür. */
  let { item }: { item: Item } = $props();
  const icon = $derived(item.icon ? ICONS[item.icon] : null);
</script>

<button
  class={{ tile: item.icon }}
  style:border-left-color={item.color}
  data-prefetch={item.link ? hashOf({ name: "browse", ...item.link }) : undefined}
  onclick={() => item.link && router.browse(item.link.browseId, item.link.params)}
>
  {#if icon}<Icon path={icon} size={31} />{/if}
  <span>{item.title}</span>
</button>

<style>
  button { width: 100%; height: 48px; padding: 0 12px; border-left: 6px solid transparent; border-radius: 8px; background: rgb(255 255 255 / 0.15); font-weight: 500; text-align: left; }
  button:hover { background-color: rgb(255 255 255 / 0.2); }
  span { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; }
  .tile { display: flex; flex-direction: column; justify-content: space-between; gap: 18px; height: 100%; min-height: 132px; padding: 24px; border: 0; border-radius: 16px; font-size: 24px; }
  @media (max-width: 1149px) {
    .tile { gap: 12px; min-height: 103px; padding: 16px; font-size: 16px; }
    .tile > :global(svg) { width: 21px; height: 21px; }
  }
</style>
