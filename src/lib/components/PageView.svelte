<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { getContinuation, type Chip, type Item, type Page, type PlaylistEdit, type SortOption } from "../api";
  import { append, load, recall, reload, remember, saved } from "../state/pages";
  import { library } from "../state/library.svelte";
  import { player } from "../state/player.svelte";
  import { router, type Route } from "../state/router.svelte";
  import { theme } from "../state/theme.svelte";
  import { ui } from "../state/ui.svelte";
  import Backdrop from "./Backdrop.svelte";
  import Header from "./Header.svelte";
  import ShelfView from "./ShelfView.svelte";
  import Status from "./Status.svelte";
  import { t } from "../i18n";

  let { route, onScroll }: { route: Route; onScroll: (scrolled: boolean) => void } = $props();
  const visit = untrack(() => recall(route));
  let page = $state.raw<Page | null>(visit?.page ?? null);
  /** Bilgisayarda saklanan eski hal gösteriliyor; yenisi arkada yükleniyor. */
  let stale = $state(false);
  let error = $state<string | null>(null);
  /** Gösterge yalnızca bu sırada döner; sayfanın sonunda hep dönünce boşuna çizim yapılıyordu. */
  let loadingMore = $state(false);
  let moreFailed = $state(false);
  let viewport = $state<HTMLElement>();
  let sentinel = $state<HTMLElement>();
  let alive = true;
  let scroll = visit?.scroll ?? 0;

  const isAlbum = $derived(page?.header?.kind === "album");
  const listVariant = $derived(isAlbum ? "album" : page?.header?.kind === "artist" ? "table" : "compact");
  const backdrop = $derived(page?.header?.kind === "artist" ? null : page?.header?.thumbnail ?? page?.shelves[0]?.items[0]?.thumbnail ?? null);

  async function refresh(request = load) {
    error = null;
    try {
      const loaded = await request(route);
      if (!alive) return;
      // Kaydırılmış ana sayfa gibi akışlar kullanıcının altından değişmesin; yalnızca devamı tazelenir.
      const keep = stale && page && !page.header && scroll > 200;
      page = keep && page ? { ...page, continuation: loaded.continuation } : loaded;
      stale = false;
      sorting = null;
    } catch (cause) {
      if (!alive) return;
      if (page) ui.notify(String(cause));
      else error = String(cause);
    }
  }

  if (!visit) {
    untrack(() => saved(route)).then((found) => {
      if (!alive || page || !found) return;
      page = found;
      stale = true;
    });
  }

  async function more() {
    if (!page?.continuation || loadingMore || stale) return;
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

  // Kullanıcı bir listeyi değiştirince açık sayfa yerinde yenilenir; görünen içerik bu sırada kalır.
  const openedAt = library.version;
  $effect(() => {
    if (library.version !== openedAt) untrack(() => refresh(reload));
  });

  /** Kendi listesinin satırları önce ekranda değişir; kaydedilemezse sayfa yeniden yüklenir. */
  async function editItems(items: Item[], change: PlaylistEdit) {
    const editable = page?.header?.editable;
    if (!page || !editable) return;
    page = { ...page, shelves: [{ ...page.shelves[0], items }, ...page.shelves.slice(1)] };
    const message = change.kind === "remove" ? t("Removed from playlist") : null;
    if (!(await library.edit(editable.playlistId, change, message))) await refresh(reload);
  }

  let sorting: SortOption | null = null;
  const order = $derived(page?.shelves[0]?.sorts.find((option) => option.selected));
  /** Satırlar yalnızca elle sıralanan listede taşınabilir. */
  const movable = $derived(!order?.edit || (order.edit.kind === "order" && order.edit.value === 0));

  /** Listeyi seçilen sırayla ister. Site bu seçimi hesapta saklar. */
  async function sort(option: SortOption) {
    if (option.selected) return;
    // Kendi listesi değişince sayfa zaten yeniden yüklenir.
    if (option.edit && route.name === "browse") return void library.edit(route.browseId, option.edit, null);
    if (!option.token) return;
    sorting = option;
    try {
      const { shelves, continuation, after } = await getContinuation(option.token);
      // Bu sırada başka bir sıra seçilmiş veya sayfa yenilenmiş olabilir.
      if (alive && page && sorting === option && shelves.length) page = { ...page, shelves, continuation, after };
    } catch (cause) {
      if (alive && sorting === option) ui.notify(String(cause));
    }
  }

  const editing = {
    move(from: number, to: number) {
      const items = [...(page?.shelves[0].items ?? [])];
      const [moved] = items.splice(from, 1);
      items.splice(to, 0, moved);
      const before = items[to + 1]?.setVideoId ?? null;
      if (!moved.setVideoId) return;
      // Listenin devamı yüklenmeden son satırın ardında ne olduğu bilinmez.
      if (!before && page?.continuation) return ui.notify(t("Wait for the whole playlist to load before moving a song to the end"));
      editItems(items, { kind: "move", setVideoId: moved.setVideoId, before });
    },
    remove(index: number) {
      const items = page?.shelves[0].items ?? [];
      const { videoId, setVideoId } = items[index];
      if (videoId && setVideoId) editItems(items.toSpliced(index, 1), { kind: "remove", videoId, setVideoId });
    },
  };

  /** Önerilen şarkıyı açık olan listeye ekler. */
  function addItem({ videoId }: Item) {
    const header = page?.header;
    if (videoId && header?.editable) library.edit(header.editable.playlistId, { kind: "add", videoId }, t("Saved to {0}", header.title));
  }

  // İçerik istenebilir olunca yüklenir; o zamana kadar varsa saklanan hali görünür.
  $effect(() => {
    if (player.contentReady && !visit) untrack(refresh);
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
  {#if backdrop && !theme.designed}<Backdrop src={backdrop} />{/if}
  <div class={["content", { "two-columns": isAlbum }]}>
    {#if error}
      <Status message={error} onRetry={() => refresh()} />
    {:else if !page}
      <Status loading />
    {:else}
      {#if page.header}<div class="head"><Header header={page.header} browseId={route.name === "browse" ? route.browseId : ""} /></div>{/if}
      <div class="body">
        {#if page.chips.length}
          <div class="chips" role="group" aria-label={t("Filters")}>
            {#each page.chips as chip (chip.label)}
              <button aria-pressed={isSelected(chip)} onclick={() => choose(chip)}>{chip.label}</button>
            {/each}
          </div>
        {/if}
        {#each page.shelves as shelf, i}<ShelfView {shelf} {listVariant} editing={page.header?.editable && i === 0 ? { ...editing, move: movable ? editing.move : null } : null}
          onSort={i === 0 && !stale ? sort : null}
          onAdd={page.header?.editable && i > 0 ? addItem : null} />{:else}
          {#if route.name === "search"}<Status message={t("No results found")} />{/if}
        {/each}
        {#if moreFailed}<Status message={t("Couldn't load more")} onRetry={more} />
        {:else if page.continuation}<div bind:this={sentinel}><Status loading={loadingMore || stale} /></div>{/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .viewport { position: absolute; z-index: 0; inset: calc(var(--nav-height) - var(--header-overlap)) 0 0; overflow: hidden auto; }
  .content { padding: calc(var(--header-overlap) + 8px) var(--gutter) 48px; animation: appear 0.2s; }
  @keyframes appear { from { opacity: 0; } }
  .chips { display: flex; gap: 12px; margin: 38px 0 46px; overflow-x: auto; scrollbar-width: none; }
  .head + .body .chips { margin-top: 0; }
  .chips button { flex: none; height: 36px; padding: 0 12px; border-radius: 8px; background: var(--chip); }
  .chips button:hover { background: var(--hover-strong); }
  .chips button[aria-pressed="true"] { background: var(--button); color: var(--button-text); }
  .two-columns .head { display: flex; justify-content: center; margin-bottom: 32px; }
  @media (min-width: 1150px) {
    .two-columns { display: grid; grid-template-columns: 261px minmax(0, 1fr); gap: 40px; padding-inline: 96px 82px; }
    .two-columns .head { margin-inline: -16px; position: sticky; top: calc(var(--header-overlap) + 8px); align-self: start; max-height: calc(100vh - 170px); padding-top: 56px; overflow: hidden auto; scrollbar-width: none; }
    .two-columns .body { padding-top: 56px; }
  }
</style>
