<script lang="ts">
  import { iconMore, iconPlay, iconVolumeHigh } from "../icons";
  import { tick, untrack } from "svelte";
  import { getLyrics, getPage, getSyncedLyrics, getTrackTabs, type LyricLine, type Lyrics, type Page, type QueueItem } from "../api";
  import { sized } from "../format";
  import { queueMenu } from "../menus";
  import { player } from "../state/player.svelte";
  import { Reorder } from "../state/reorder.svelte";
  import { theme } from "../state/theme.svelte";
  import { ui } from "../state/ui.svelte";
  import EngineView from "./EngineView.svelte";
  import Icon from "./Icon.svelte";
  import Turntable from "./Turntable.svelte";
  import ShelfView from "./ShelfView.svelte";
  import Status from "./Status.svelte";
  import SyncedLyrics from "./SyncedLyrics.svelte";
  import { t } from "../i18n";

  type Tab = "queue" | "lyrics" | "related";
  const tabs: [Tab, string][] = [["queue", t("UP NEXT")], ["lyrics", t("LYRICS")], ["related", t("RELATED")]];
  let tab = $state<Tab>("queue");
  let lyrics = $state.raw<Lyrics | null>(null);
  let synced = $state.raw<LyricLine[] | null>(null);
  let related = $state.raw<Page | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  const reorder = new Reorder((index, to) => {
    player.send({ kind: "moveInQueue", index, to, videoId: player.queue.items[index].videoId });
  });
  let request = 0;
  let list = $state<HTMLElement>();

  const s = $derived(player.shown);
  const videoId = $derived(s.adPlaying ? null : s.videoId);

  async function loadTab(which: Tab, id: string | null) {
    const current = ++request;
    lyrics = null;
    synced = null;
    related = null;
    error = null;
    loading = which !== "queue" && !!id;
    if (which === "queue" || !id) return;
    try {
      const pages = await getTrackTabs(id);
      if (current !== request) return;
      if (which === "lyrics") {
        // Hangisi önce gelirse gösterilir; zamanlı sözler gelince düz sözlerin yerini alır.
        const timed = pages.track && getSyncedLyrics(pages.track).catch(() => null).then((found) => {
          if (current === request) synced = found;
          if (found && current === request) loading = false;
        });
        const plain = pages.lyrics && getLyrics(pages.lyrics).then((found) => {
          if (current === request) lyrics = found;
          if (found && current === request) loading = false;
        });
        await Promise.all([timed, plain]);
      } else if (which === "related" && pages.related) {
        const found = await getPage(pages.related);
        if (current === request) related = found;
      }
    } catch (cause) {
      if (current === request) error = String(cause);
    } finally {
      if (current === request) loading = false;
    }
  }

  $effect(() => {
    const [which, id] = [tab, videoId];
    untrack(() => loadTab(which, id));
  });

  $effect(() => {
    void player.queue.selected;
    if (tab === "queue") tick().then(() => list?.querySelector(".selected")?.scrollIntoView({ block: "nearest" }));
  });
</script>

{#snippet row(item: QueueItem, index: number, selected: boolean)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class={["queue-row", { selected }]} data-drop={reorder.edge(index)} oncontextmenu={(event) => ui.openMenu(event, queueMenu(item, index))}
    {...index < player.queue.items.length ? reorder.handlers(index) : {}}>
  <button class="open" aria-current={selected} onclick={() => (selected ? player.toggle() : player.playQueueItem(item, index))}>
    <span class="thumb"><img src={sized(item.thumbnail, 64)} alt="" loading="lazy" /><i><Icon path={selected && s.playing ? iconVolumeHigh : iconPlay} size={selected && s.playing ? 20 : 14} /></i></span>
    <span class="text"><b class="ellipsis">{item.title}</b><span class="ellipsis">{item.artist}</span></span>
    <span class="duration">{item.duration ?? ""}</span>
  </button>
  <button class="icon-button" aria-label={t("More actions")} onclick={(event) => ui.openMenu(event, queueMenu(item, index))}><Icon path={iconMore} size={20} /></button>
  </div>
{/snippet}

<div class={["page", "player-page", { "with-video": player.videoShown }]}>
  <div class="main">
    {#if s.canSwitch && !s.adPlaying}
      <div class="versions" role="group" aria-label={t("Version")}>
        <button aria-pressed={!s.videoMode} onclick={() => player.setVideoMode(false)}>{t("Song")}</button>
        <button aria-pressed={s.videoMode} onclick={() => player.setVideoMode(true)}>{t("Video")}</button>
      </div>
    {/if}
    <div class={["stage", { paused: !s.playing }]}>
      {#if player.videoShown}<div class="video"><EngineView /></div>
      {:else if theme.current === "vinyl"}<Turntable src={sized(s.artwork, 544) ?? undefined} label={s.title ?? ""} />
      {:else if s.artwork}<img src={sized(s.artwork, 1080)} alt={s.title ?? ""} />{/if}
    </div>
    {#if theme.designed}<p class="caption"><b class="ellipsis">{s.title}</b><span class="ellipsis">{s.artist}</span></p>{/if}
  </div>
  <aside>
    <div class="tabs" role="tablist">
      {#each tabs as [id, label] (id)}<button role="tab" aria-selected={tab === id} onclick={() => (tab = id)}>{label}</button>{/each}
    </div>
    <div class="panel" role="tabpanel" bind:this={list}>
      {#if tab === "queue"}
        {#each player.queue.items as item, i}{@render row(item, i, i === player.queue.selected)}{/each}
        {#if !player.queue.items.length && !player.queue.automix.length}<Status message={t("The queue is empty")} />{/if}
        {#if player.queue.automix.length}
          <h2>{t("Autoplay")}</h2>
          {#each player.queue.automix as item, i}{@render row(item, player.queue.items.length + i, player.queue.items.length + i === player.queue.selected)}{/each}
        {/if}
      {:else if loading}<Status loading />
      {:else if error && !synced}<Status message={error} onRetry={() => loadTab(tab, videoId)} />
      {:else if tab === "lyrics"}
        {#if synced}<SyncedLyrics lines={synced} scroller={list} /><p class="source">{t("Lyrics from {0}", "LRCLIB")}</p>
        {:else if lyrics}<p class="lyrics">{lyrics.text}</p>{#if lyrics.source}<p class="source">{lyrics.source}</p>{/if}
        {:else}<Status message={t("Lyrics not available")} />{/if}
      {:else if related?.shelves.length}<div class="related">{#each related.shelves as shelf}<ShelfView {shelf} />{/each}</div>
      {:else}<Status message={t("No related content")} />{/if}
    </div>
  </aside>
</div>

<style>
  .page { position: absolute; z-index: 2; inset: 0; display: grid; grid-template-columns: minmax(0, 1fr) clamp(275px, 36%, 520px); gap: 48px; padding: calc(var(--nav-height) + 24px) 48px 0; background: var(--panel); animation: rise 0.25s cubic-bezier(0.2, 0, 0, 1); }
  @keyframes rise { from { transform: translateY(100%); } }
  .main { display: flex; flex-direction: column; align-items: center; gap: 16px; min-height: 0; padding-bottom: 24px; }
  .versions { display: flex; flex: none; border-radius: 100px; background: rgb(var(--ink) / 0.1); }
  .versions button { height: 36px; padding: 0 16px; border-radius: 100px; color: var(--text-2); font-weight: 500; }
  .versions button:hover, .versions [aria-pressed="true"] { background: rgb(var(--ink) / 0.1); }
  .versions [aria-pressed="true"] { color: var(--text); }
  .stage { display: grid; place-items: center; flex: 1; width: 100%; min-height: 0; container-type: size; }
  .video { width: min(100cqw, 100cqh * 16 / 9); aspect-ratio: 16 / 9; background: #000; }
  .main img { max-width: 100%; max-height: 100%; min-height: 0; width: 640px; object-fit: contain; border-radius: var(--radius); }
  .caption { display: grid; flex: none; gap: 4px; width: min(100%, 640px); color: var(--text-2); font-size: 16px; text-align: center; }
  .caption b { font-size: 22px; font-weight: 700; }
  aside { display: flex; flex-direction: column; min-height: 0; }
  .tabs { display: flex; border-bottom: 1px solid var(--divider); }
  .tabs button { flex: 1; height: 48px; padding: 0 12px; border-bottom: 2px solid transparent; color: var(--text-2); font-weight: 500; white-space: nowrap; }
  .tabs [aria-selected="true"] { border-color: var(--text); color: var(--text); }
  .panel { flex: 1; min-height: 0; padding: 8px 0; overflow: hidden auto; }
  .open { display: flex; flex: 1; align-items: center; gap: 16px; min-width: 0; height: 100%; text-align: left; }
  .queue-row .icon-button { width: 32px; opacity: 0; }
  .queue-row:hover .icon-button, .queue-row .icon-button:focus-visible { opacity: 1; }
  .queue-row { display: flex; align-items: center; height: 57px; padding-left: 8px; border-bottom: 1px solid rgb(var(--ink) / 0.1); content-visibility: auto; contain-intrinsic-size: auto 57px; }
  .queue-row:hover, .queue-row.selected { background: var(--hover); }
  .thumb { position: relative; flex: none; width: 32px; height: 32px; }
  .thumb img, i { border-radius: var(--radius-thumb); }
  .thumb img { width: 100%; height: 100%; }
  i { position: absolute; inset: 0; display: grid; place-items: center; background: rgb(0 0 0 / 0.6); color: #fff; opacity: 0; }
  .queue-row:hover i, .selected i { opacity: 1; }
  .text { display: grid; flex: 1; gap: 3px; min-width: 0; color: var(--text-2); }
  b { color: var(--text); font-weight: 500; }
  .duration { color: var(--text-2); }
  h2 { padding: 24px 8px 12px; font-size: 14px; font-weight: 500; color: var(--text-2); }
  .lyrics { padding: 16px 8px; font-size: 16px; line-height: 1.6; white-space: pre-wrap; user-select: text; }
  .source { padding: 0 8px 24px; color: var(--text-3); font-size: 12px; }
  .related { --shelf-title: 20px; --card: 140px; padding: 16px 8px; }
  .related :global(.rows) { grid-auto-columns: 90%; }
  @media (max-width: 860px) { .page { grid-template-columns: 1fr; padding: calc(var(--nav-height) + 16px) 24px 0; } .main { display: none; }
    .with-video { grid-template-rows: auto minmax(0, 1fr); gap: 16px; }
    .with-video .main { display: flex; padding: 0; }
    .with-video .stage { flex: none; height: min(56.25vw, 40vh); } }
</style>
