<script lang="ts">
  import {
    iconChevronUp, iconMiniplayer, iconMore, iconRepeat, iconRepeatOne, iconShuffle, iconSkipNext,
    iconSkipPrevious, iconVolumeHigh, iconVolumeOff,
  } from "../icons";
  import { sized, time } from "../format";
  import { currentMenu } from "../menus";
  import { pop, turn } from "../motion";
  import { player } from "../state/player.svelte";
  import { router } from "../state/router.svelte";
  import { ui } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
  import LikeButtons from "./LikeButtons.svelte";
  import PlayPause from "./PlayPause.svelte";
  import SeekBar from "./SeekBar.svelte";
  import { t } from "../i18n";

  let dragging = $state<number | null>(null);
  const s = $derived(player.shown);
  const position = $derived(Math.min(dragging ?? s.position, s.duration || 0));
  const repeatLabel = $derived({ NONE: t("Repeat off"), ALL: t("Repeat all"), ONE: t("Repeat one") }[player.queue.repeat]);

  // Site, otomatik oynatma listesini karıştırmıyor; asıl kuyruk boşken düğme işe yaramaz.
  const canShuffle = $derived(player.queue.items.length > 0);
</script>

<footer class="player-bar" aria-label={t("Player")}>
  <SeekBar bind:dragging />
  <div class="left">
    <button class="icon-button back" aria-label={t("Previous")} onclick={() => player.send({ kind: "previous" })}><Icon path={iconSkipPrevious} /></button>
    <button class="icon-button play" aria-label={s.playing ? t("Pause") : t("Play")} onclick={() => player.toggle()}>{#if player.pending}<span class="spinner"></span>{:else}<PlayPause playing={s.playing} size={32} />{/if}</button>
    <button class="icon-button forward" aria-label={t("Next")} onclick={() => player.send({ kind: "next" })}><Icon path={iconSkipNext} /></button>
    <span class="time">{time(position)} / {time(s.duration)}</span>
  </div>
  <div class="middle">
  <button class="now" aria-label={t("Open or close the player page")} onclick={() => (router.playerOpen = !router.playerOpen)}>
    {#if s.artwork}<img src={sized(s.artwork, 120)} alt="" />{/if}
    <span class="info"><span class="title ellipsis">{s.title}</span><span class="artist ellipsis">{s.adPlaying ? `${t("Sponsored")} • ` : ""}{s.artist}</span></span>
  </button>
  {#if s.videoId && !s.adPlaying && !player.pending}
    <LikeButtons videoId={s.videoId} like={s.like} />
    <button class="icon-button" aria-label={t("More actions")} onclick={(event) => ui.openMenu(event, currentMenu())}><Icon path={iconMore} /></button>
  {/if}
  </div>
  <div class="right">
    <div class="volume">
      <input class="range" type="range" min="0" max="100" value={s.muted ? 0 : s.volume} style:--fill={`${s.muted ? 0 : s.volume}%`} aria-label={t("Volume")}
        oninput={(e) => player.setVolume(Number(e.currentTarget.value))} />
      <button class="icon-button" aria-label={s.muted ? t("Unmute") : t("Mute")} onclick={(event) => { pop(event); player.send({ kind: "toggleMute" }); }}><Icon path={s.muted ? iconVolumeOff : iconVolumeHigh} /></button>
    </div>
    <button class={["icon-button", { on: player.queue.repeat !== "NONE" }]} title={repeatLabel} aria-label={repeatLabel}
      onclick={(event) => { turn(event); player.send({ kind: "cycleRepeat" }); }}><Icon path={player.queue.repeat === "ONE" ? iconRepeatOne : iconRepeat} /></button>
    <button class={["icon-button", { on: player.queue.shuffle }]} title={canShuffle ? t("Shuffle") : t("Autoplay can't be shuffled")} aria-label={t("Shuffle")} disabled={!canShuffle} aria-pressed={player.queue.shuffle}
      onclick={(event) => { pop(event); player.send({ kind: "toggleShuffle" }); }}><Icon path={iconShuffle} /></button>
    <button class="icon-button" title={t("Open miniplayer")} aria-label={t("Open miniplayer")} onclick={() => ui.setMini(true)}><Icon path={iconMiniplayer} /></button>
    <button class={["icon-button", "toggle", { open: router.playerOpen }]} aria-label={router.playerOpen ? t("Close player page") : t("Open player page")}
      onclick={() => (router.playerOpen = !router.playerOpen)}><Icon path={iconChevronUp} size={28} /></button>
  </div>
</footer>

<style>
  footer { position: relative; z-index: 5; display: grid; grid-template-columns: minmax(max-content, 1fr) minmax(0, 2fr) minmax(max-content, 1fr); align-items: center; height: var(--player-height); padding: 0 8px; background: var(--player); }
  .left, .right { display: flex; align-items: center; }
  .right { justify-content: flex-end; color: var(--text-3); }
  .right .on, .right .icon-button:hover { color: var(--text); }
  .play { width: 56px; height: 56px; }
  .toggle.open :global(svg) { transform: rotate(180deg); }
  .spinner { width: 32px; height: 32px; border: 3px solid var(--outline); border-top-color: var(--text); border-radius: 50%; animation: spin 0.9s linear infinite; }
  @keyframes spin { to { transform: rotate(1turn); } }
  .time { margin-left: 8px; color: var(--text-soft); font-size: 12px; font-variant-numeric: tabular-nums; }
  .middle { display: flex; align-items: center; justify-content: center; min-width: 0; height: 100%; padding: 0 16px; }
  .now { display: flex; align-items: center; gap: 16px; min-width: 0; height: 100%; margin-right: 16px; text-align: left; }
  .now img { width: 40px; height: 40px; border-radius: var(--radius-thumb); }
  .info { display: grid; gap: 4px; min-width: 0; }
  .title { font-weight: 500; }
  .artist { color: var(--text-2); }

  .volume { display: flex; align-items: center; }
  .volume input { width: 0; opacity: 0; transition: width 0.15s, opacity 0.15s; }
  .volume:hover input, .volume:focus-within input { width: 80px; opacity: 1; }
  @media (max-width: 760px) { .time { display: none; } }
</style>
