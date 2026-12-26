<script lang="ts">
  import { mdiChevronLeft, mdiChevronRight, mdiSortVariant } from "@mdi/js";
  import type { Item, Shelf, SortOption } from "../api";
  import { sized } from "../format";
  import type { RowActions } from "../menus";
  import { player } from "../state/player.svelte";
  import { Reorder } from "../state/reorder.svelte";
  import { router } from "../state/router.svelte";
  import { ui } from "../state/ui.svelte";
  import Card from "./Card.svelte";
  import EpisodeRow from "./EpisodeRow.svelte";
  import Icon from "./Icon.svelte";
  import NavButton from "./NavButton.svelte";
  import Runs from "./Runs.svelte";
  import SpeedDial from "./SpeedDial.svelte";
  import TrackRow from "./TrackRow.svelte";
  import { t } from "../i18n";

  /** Kullanıcının kendi listesinde satırlar sıralanabilir ve kaldırılabilir. */
  interface Editing {
    /** Yalnızca elle sıralanan listede doludur. */
    move: ((from: number, to: number) => void) | null;
    remove: (index: number) => void;
  }

  interface Props {
    shelf: Shelf;
    listVariant?: "compact" | "table" | "album";
    editing?: Editing | null;
    onAdd?: ((item: Item) => void) | null;
    onSort?: ((option: SortOption) => void) | null;
  }

  let { shelf, listVariant = "compact", editing = null, onAdd = null, onSort = null }: Props = $props();
  const reorder = new Reorder((from, to) => editing?.move?.(from, to));
  let scroller = $state<HTMLDivElement>();
  let atStart = $state(true);
  let atEnd = $state(false);

  const rows = $derived(shelf.layout === "rowCarousel");
  const dial = $derived(shelf.layout === "speedDial");
  const carousel = $derived(rows || dial || shelf.layout === "carousel");

  function rowActions(index: number): RowActions | null {
    if (!editing || !shelf.items[index].setVideoId) return null;
    const { move, remove } = editing;
    return {
      remove: () => remove(index),
      moveUp: move && index > 0 ? () => move(index, index - 1) : null,
      moveDown: move && index < shelf.items.length - 1 ? () => move(index, index + 1) : null,
    };
  }

  const top = $derived(shelf.items.at(0));
  const buttons = $derived(top?.kind === "button");
  const episodes = $derived(top?.kind === "episode");

  function openSorts(event: MouseEvent) {
    ui.openOptions(event.currentTarget as HTMLElement, shelf.sorts.map((option) => ({ ...option, run: () => onSort?.(option) })));
  }

  function update() {
    if (!scroller) return;
    atStart = scroller.scrollLeft < 2;
    atEnd = scroller.scrollLeft + scroller.clientWidth > scroller.scrollWidth - 2;
  }
  const page = (direction: 1 | -1) => scroller?.scrollBy({ left: direction * scroller.clientWidth, behavior: "smooth" });

  $effect(() => {
    if (!scroller) return;
    const observer = new ResizeObserver(update);
    observer.observe(scroller);
    return () => observer.disconnect();
  });
</script>

<section>
  {#if shelf.title}
    <header class={{ small: shelf.layout === "grid" }}>
      <div>
        {#if shelf.strapline}<p class="strapline">{shelf.strapline}</p>{/if}
        <h2>{shelf.title}</h2>
      </div>
      {#if shelf.playAll}
        <button class="pill outlined" onclick={() => player.open(shelf.playAll!)}>{shelf.moreLabel ?? t("Play all")}</button>
      {:else if shelf.more && carousel}
        <button class="pill outlined" onclick={() => router.browse(shelf.more!.browseId, shelf.more!.params)}>{shelf.moreLabel ?? t("More")}</button>
      {/if}
      {#if carousel && !(atStart && atEnd)}
        <button class="arrow" aria-label={t("Previous")} disabled={atStart} onclick={() => page(-1)}><Icon path={mdiChevronLeft} /></button>
        <button class="arrow" aria-label={t("Next")} disabled={atEnd} onclick={() => page(1)}><Icon path={mdiChevronRight} /></button>
      {/if}
    </header>
  {/if}

  {#if carousel}
    <div class={["scroller", { rows, buttons, episodes, dial }]} bind:this={scroller} onscroll={update}>
      {#if dial}<SpeedDial items={shelf.items} />{:else}{#each shelf.items as item}
        {#if rows}<TrackRow {item} variant="compact" />{:else if buttons}<NavButton {item} />{:else if episodes}<EpisodeRow {item} card />{:else}<Card {item} />{/if}
      {/each}{/if}
    </div>
  {:else if shelf.layout === "grid"}
    <div class={["grid", { buttons, tiles: top?.icon }]}>{#each shelf.items as item}{#if buttons}<NavButton {item} />{:else}<Card {item} />{/if}{/each}</div>
  {:else if shelf.layout === "topResult" && top}
    <div class="top">
      <div class={["top-main", { artist: top.kind === "artist" }]}>
        <button aria-label={top.title} onclick={() => top.link && router.browse(top.link.browseId, top.link.params)}>
          <img src={sized(top.thumbnail, 240)} alt="" />
        </button>
        <div>
          <h3>{top.title}</h3>
          <p>{#each top.columns as runs}<Runs {runs} />{/each}</p>
        </div>
      </div>
      {#each shelf.items.slice(1) as item}<TrackRow {item} variant="compact" />{/each}
    </div>
  {:else if episodes}
    {#each shelf.items as item}<EpisodeRow {item} />{/each}
  {:else}
    {#if onSort && shelf.sorts.length}<button class="sort" aria-haspopup="menu" onclick={openSorts}><Icon path={mdiSortVariant} />{t("Sort")}</button>{/if}
    <div class="list {listVariant}" role="list">{#each shelf.items as item, i}<div class="slot" role="listitem" data-drop={reorder.edge(i)} {...editing?.move ? reorder.handlers(i) : {}}><TrackRow {item} variant={listVariant} actions={rowActions(i)} {onAdd} /></div>{/each}</div>
    {#if shelf.more && shelf.title}
      <button class="pill outlined all" onclick={() => router.browse(shelf.more!.browseId, shelf.more!.params)}>{t("Show all")}</button>
    {/if}
  {/if}
</section>

<style>
  section { margin-bottom: 56px; }
  header { display: flex; align-items: flex-end; gap: 16px; margin-bottom: 16px; }
  header > div { flex: 1; min-width: 0; }
  h2 { font-size: var(--shelf-title); font-weight: 700; line-height: 1.2; }
  .small h2 { font-size: 22px; }
  .strapline { margin-bottom: 2px; color: var(--text-soft); }
  .arrow { display: grid; place-items: center; flex: none; width: 36px; height: 36px; border: 1px solid var(--outline); border-radius: 50%; }
  .arrow:hover:not(:disabled) { background: var(--hover); }
  .scroller { display: flex; gap: 24px; overflow-x: auto; scrollbar-width: none; scroll-snap-type: x proximity; }
  .scroller > :global(*) { flex: none; scroll-snap-align: start; }
  .scroller > :global(article) { width: var(--card); }
  .scroller > :global(article.video) { width: calc(var(--card) * 16 / 9); }
  .scroller.buttons { display: grid; grid-template-rows: repeat(4, 48px); grid-auto-flow: column; grid-auto-columns: var(--card); row-gap: 16px; }
  .scroller.episodes { display: grid; grid-template-rows: repeat(3, 120px); grid-auto-flow: column; grid-auto-columns: calc((100% - 48px) / 3); row-gap: 16px; }
  .scroller.dial { gap: 16px; scroll-snap-type: x mandatory; }
  .rows { display: grid; grid-template-rows: repeat(4, 48px); grid-auto-flow: column; grid-auto-columns: calc((100% - 50px) / 3); gap: 16px 25px; }
  @media (max-width: 1149px) {
    .rows { grid-auto-columns: calc((100% - 25px) / 1.5); }
    .scroller.episodes { grid-auto-columns: calc((100% - 16px) / 1.5); }
  }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, var(--card)); justify-content: space-between; gap: 32px 24px; }
  .grid.buttons { grid-template-columns: repeat(4, 1fr); gap: 16px; }
  .grid.tiles { gap: 24px; }
  @media (max-width: 1149px) { .grid.tiles { gap: 16px; } }
  .slot { content-visibility: auto; contain-intrinsic-size: auto 64px; }
  .list.compact .slot { padding: 8px 0; }
  .list.table .slot { contain-intrinsic-size: auto 49px; }
  .list.album .slot { padding-bottom: 8px; contain-intrinsic-size: auto 76px; }
  .sort { display: flex; align-items: center; gap: 8px; height: 24px; margin-bottom: 18px; font-weight: 500; }
  .all { margin-top: 16px; }
  .top { display: grid; gap: 16px; padding-bottom: 16px; border-radius: 8px; background: rgb(var(--ink) / 0.08); }
  .top > :global(.row) { padding: 0 16px; }
  .top-main { display: flex; align-items: center; gap: 16px; padding: 24px 16px 16px; border-radius: 8px 8px 0 0; background: rgb(var(--ink) / 0.1); }
  .top-main img { width: 100px; height: 100px; border-radius: 4px; }
  .top-main.artist img { border-radius: 50%; }
  .top-main h3 { margin-bottom: 6px; font-size: 20px; font-weight: 700; }
  .top-main p { color: var(--text-2); }
</style>
