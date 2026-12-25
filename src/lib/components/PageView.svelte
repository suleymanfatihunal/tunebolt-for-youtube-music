<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { getContinuation, type Chip, type Page } from "../api";
  import { sized } from "../format";
  import { append, load, recall, remember } from "../state/pages";
  import { player } from "../state/player.svelte";
  import { router, type Route } from "../state/router.svelte";
  import Header from "./Header.svelte";
  import ShelfView from "./ShelfView.svelte";
  import Status from "./Status.svelte";

  let { route, onScroll }: { route: Route; onScroll: (scrolled: boolean) => void } = $props();
  const visit = untrack(() => recall(route));
  let page = $state.raw<Page | null>(visit?.page ?? null);
  let error = $state<string | null>(null);
  let loadingMore = $state(false);
  let moreFailed = $state(false);
  let viewport = $state<HTMLElement>();
  let sentinel = $state<HTMLElement>();
  let alive = true;
  let scroll = visit?.scroll ?? 0;

  const isAlbum = $derived(page?.header?.kind === "album");
  const listVariant = $derived(isAlbum ? "album" : page?.header?.kind === "artist" ? "table" : "compact");
  const backdrop = $derived(page?.header?.kind === "artist" ? null : page?.header?.thumbnail ?? page?.shelves[0]?.items[0]?.thumbnail ?? null);

  async function refresh() {
    error = null;
    try {
      const loaded = await load(route);
      if (alive) page = loaded;
    } catch (cause) {
      if (alive) error = String(cause);
    }
  }

  async function more() {
    if (!page?.continuation || loadingMore) return;
    loadingMore = true;
    moreFailed = false;
    try {
      const next = await getContinuation(page.continuation);
      if (alive && page) page = append(page, next);
    } catch {
      moreFailed = true;
    } finally {
      loadingMore = false;
    }
  }

  // Motor hazır olmadan istek yapılamaz; önbellekteki sayfa beklemeden gösterilir.
  $effect(() => {
    if (player.ready && !untrack(() => page)) untrack(refresh);
  });

  $effect(() => {
    if (viewport && page) untrack(() => { if (viewport && scroll && !viewport.scrollTop) viewport.scrollTop = scroll; });
  });

  $effect(() => {
    if (!sentinel || !viewport || moreFailed) return;
    void page;
    const observer = new IntersectionObserver((entries) => entries[0].isIntersecting && more(), { root: viewport, rootMargin: "800px" });
    observer.observe(sentinel);
    return () => observer.disconnect();
  });

  function onscroll() {
    scroll = viewport?.scrollTop ?? 0;
    onScroll(scroll > 8);
  }

  const isSelected = (chip: Chip) => chip.selected || chip.params === route.params;

  function choose(chip: Chip) {
    router.go({ ...route, params: isSelected(chip) ? null : chip.params });
  }

  untrack(() => onScroll(false));
  onDestroy(() => {
    alive = false;
    if (page) remember(route, page, scroll);
  });
</script>

<div class="viewport" bind:this={viewport} {onscroll}>
  {#if backdrop}<div class="backdrop" style:background-image={`url("${sized(backdrop, 60)}")`}></div>{/if}
  <div class={["content", { "two-columns": isAlbum }]}>
    {#if error}
      <Status message={error} onRetry={refresh} />
    {:else if !page}
      <Status loading />
    {:else}
      {#if page.header}<div class="head"><Header header={page.header} /></div>{/if}
      <div class="body">
        {#if page.chips.length}
          <div class="chips" role="group" aria-label="Filtreler">
            {#each page.chips as chip (chip.label)}
              <button aria-pressed={isSelected(chip)} onclick={() => choose(chip)}>{chip.label}</button>
            {/each}
          </div>
        {/if}
        {#each page.shelves as shelf}<ShelfView {shelf} {listVariant} />{:else}
          {#if route.name === "search"}<Status message="Sonuç bulunamadı" />{/if}
        {/each}
        {#if moreFailed}<Status message="Devamı yüklenemedi" onRetry={more} />
        {:else if page.continuation}<div bind:this={sentinel}><Status loading /></div>{/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .viewport { position: absolute; z-index: 0; inset: 0; overflow: hidden auto; }
  .backdrop { position: absolute; z-index: -1; inset: 0 0 auto; height: 480px; background-size: cover; background-position: center; filter: blur(80px) saturate(1.4); opacity: 0.3; mask-image: linear-gradient(#000 20%, transparent 80%); }
  .content { padding: calc(var(--nav-height) + 8px) var(--gutter) 48px; animation: appear 0.2s; }
  @keyframes appear { from { opacity: 0; } }
  .chips { display: flex; gap: 12px; margin: 38px 0 46px; overflow-x: auto; scrollbar-width: none; }
  .head + .body .chips { margin-top: 0; }
  .chips button { flex: none; height: 36px; padding: 0 12px; border-radius: 8px; background: var(--chip); }
  .chips button:hover { background: var(--hover-strong); }
  .chips button[aria-pressed="true"] { background: #fff; color: #030303; }
  .two-columns .head { display: flex; justify-content: center; margin-bottom: 32px; }
  @media (min-width: 1150px) {
    .two-columns { display: grid; grid-template-columns: 261px minmax(0, 1fr); gap: 40px; padding-inline: 60px; }
    .two-columns .head { position: sticky; top: calc(var(--nav-height) + 8px); align-self: start; max-height: calc(100vh - 170px); overflow: hidden auto; scrollbar-width: none; }
    .two-columns .body { padding-top: 56px; }
  }
</style>
