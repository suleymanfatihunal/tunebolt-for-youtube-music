<script lang="ts">
  import { iconChevronRight, iconMore, iconPin, iconPlay } from "../icons";
  import type { Item } from "../api";
  import { sized } from "../format";
  import { itemMenu } from "../menus";
  import { player } from "../state/player.svelte";
  import { hashOf, router } from "../state/router.svelte";
  import { ui } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "../i18n";

  let { items }: { items: Item[] } = $props();
  const GAP = 16;
  const MIN_CARD = 150;
  let width = $state(0);
  const columns = $derived(Math.max(3, Math.min(6, Math.floor((width + GAP) / (MIN_CARD + GAP)))));
  const perPage = $derived(columns * (columns === 3 ? 3 : 2));
  // Her sayfa kendi içinde soldan sağa dizilir.
  const pages = $derived(Array.from({ length: Math.ceil(items.length / perPage) }, (_, i) => items.slice(i * perPage, (i + 1) * perPage)));

  function open(item: Item) {
    if (item.link) router.browse(item.link.browseId, item.link.params);
    else player.openItem(item);
  }
</script>

<div class="measure" bind:clientWidth={width}></div>
{#each pages as page}
  <div class="page" style:grid-template-columns="repeat({columns}, minmax(0, 1fr))">
    {#each page as item}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <article class="dial-tile" oncontextmenu={(event) => ui.openMenu(event, itemMenu(item))} data-prefetch={item.link ? hashOf({ name: "browse", ...item.link }) : undefined}>
        <button class="open" aria-label={item.title} onclick={() => open(item)}>
          <img src={sized(item.thumbnail, 360)} alt="" loading="lazy" decoding="async" />
          <span class="title">
            <span class="ellipsis">{item.title}</span>
            {#if item.link}<Icon path={iconChevronRight} />{/if}
          </span>
          {#if !item.link}<span class="play"><Icon path={iconPlay} size={34} /></span>{/if}
        </button>
        {#if item.link && item.playlistId}
          <button class="play-list" aria-label={t("Play {0}", item.title)} onclick={() => player.openItem(item)}><Icon path={iconPlay} size={20} /></button>
        {/if}
        {#if item.pinned}<span class="pin" title={t("Pinned")}><Icon path={iconPin} size={14} /></span>{/if}
        <button class="menu" aria-label={t("More actions")} onclick={(event) => ui.openMenu(event, itemMenu(item))}><Icon path={iconMore} /></button>
      </article>
    {/each}
  </div>
{/each}

<style>
  .measure { width: 100%; height: 0; margin-right: calc(-100% - 16px); }
  .page { display: grid; align-content: start; gap: 12px 16px; width: 100%; }
  article { position: relative; overflow: hidden; border-radius: var(--radius-tile); background: var(--surface); color: #fff; }
  .open { position: relative; z-index: 0; display: block; width: 100%; }
  img { width: 100%; aspect-ratio: 1; }
  .title { position: absolute; z-index: 1; inset: 0; display: flex; align-items: flex-end; padding: 8px; background: linear-gradient(to top, rgb(0 0 0 / 0.8), transparent 50%); font-weight: 500; line-height: 20px; }
  .title :global(svg) { flex: none; margin: 0 0 -2px -2px; }
  .play { position: absolute; inset: 0; display: grid; place-items: center; background: rgb(0 0 0 / 0.5); opacity: 0; transition: opacity 0.2s; }
  article:hover .play, .open:focus-visible .play { opacity: 1; }
  .play-list { position: absolute; inset: 0; display: grid; place-items: center; width: 48px; height: 48px; margin: auto; border-radius: 50%; background: rgb(0 0 0 / 0.6); opacity: 0; transition: opacity 0.2s; }
  article:hover .play-list, .play-list:focus-visible { opacity: 1; }
  .play-list:hover { background: #000; }
  .pin { position: absolute; top: 4px; left: 4px; display: grid; place-items: center; width: 20px; height: 20px; border-radius: 4px; background: rgb(0 0 0 / 0.6); }
  .pin :global(svg) { transform: rotate(45deg); }
  .menu { position: absolute; top: 4px; right: 4px; display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; opacity: 0; transition: opacity 0.2s; }
  article:hover .menu, .menu:focus-visible { opacity: 1; }
  .menu:hover { background: rgb(0 0 0 / 0.6); }
</style>
