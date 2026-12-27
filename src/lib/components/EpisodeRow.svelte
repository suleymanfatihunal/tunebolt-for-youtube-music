<script lang="ts">
  import { iconMore, iconPlay, iconVolumeHigh } from "../icons";
  import type { Item } from "../api";
  import { sized } from "../format";
  import { itemMenu } from "../menus";
  import { player } from "../state/player.svelte";
  import { ui } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
  import Runs from "./Runs.svelte";
  import { t } from "../i18n";

  /** Podcast bölümü. `card`: raflarda büyük kapaklı, değilse podcast sayfasında açıklamalı satır. */
  let { item, card = false }: { item: Item; card?: boolean } = $props();
  const current = $derived(!!item.videoId && item.videoId === player.videoId);
  const [meta, detail] = $derived([item.columns[0] ?? [], item.columns[1] ?? []]);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class={["episode", { card, current }]} oncontextmenu={(event) => ui.openMenu(event, itemMenu(item))}>
  <button class="lead" aria-label={t("Play {0}", item.title)} onclick={() => player.openItem(item)}>
    <img src={sized(item.thumbnail, 240)} alt="" loading="lazy" decoding="async" />
    <span class="overlay">{#if current && player.playing}<Icon path={iconVolumeHigh} />{:else}<Icon path={iconPlay} size={18} />{/if}</span>
  </button>
  <button class="title" onclick={() => player.openItem(item)}>{item.title}</button>
  <p class="detail"><Runs runs={detail} /></p>
  <p class="meta"><span class="ellipsis"><Runs runs={meta} /></span>{#if item.duration}<span class="duration">{meta.length ? " • " : ""}{item.duration}</span>{/if}</p>
  <button class="menu icon-button" aria-label={t("More actions")} onclick={(event) => ui.openMenu(event, itemMenu(item))}><Icon path={iconMore} /></button>
</div>

<style>
  .episode { position: relative; display: grid; grid-template: "lead title" auto "detail detail" auto "meta meta" auto / 48px 1fr; column-gap: 16px; padding: 16px 8px 20px; border-bottom: 1px solid rgb(var(--ink) / 0.1); }
  .lead { position: relative; grid-area: lead; width: 48px; height: 48px; overflow: hidden; border-radius: 2px; }
  img { width: 100%; height: 100%; object-fit: cover; }
  .overlay { position: absolute; inset: 0; display: grid; place-items: center; background: rgb(0 0 0 / 0.6); color: #fff; opacity: 0; }
  .episode:hover .overlay, .current .overlay, .lead:focus-visible .overlay { opacity: 1; }
  .title, .detail { display: -webkit-box; overflow: hidden; font-size: 16px; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .title { grid-area: title; align-self: center; font-weight: 500; text-align: left; }
  .detail { grid-area: detail; margin-top: 8px; color: var(--text-2); }
  .meta { display: flex; grid-area: meta; min-width: 0; margin-top: 16px; color: var(--text-soft); line-height: 1.4; }
  .duration { flex: none; white-space: pre; }
  .menu { position: absolute; top: 20px; right: 8px; background: var(--bg); opacity: 0; }
  .episode:hover .menu, .menu:focus-visible { opacity: 1; }
  .card { grid-template: "lead ." 1fr "lead meta" max-content "lead title" max-content "lead detail" max-content "lead ." 1fr / 120px 1fr; height: 120px; padding: 0 8px; border: 0; }
  .card .lead { width: 120px; height: 120px; }
  .card .meta { margin: 0 0 2px; }
  .card .detail { margin-top: 2px; -webkit-line-clamp: 1; line-clamp: 1; }
  .card .menu { top: 40px; }
</style>
