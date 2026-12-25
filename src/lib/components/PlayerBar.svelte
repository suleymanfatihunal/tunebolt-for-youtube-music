<script lang="ts">
  import {
    mdiDotsVertical, mdiMenuDown, mdiMenuUp, mdiPause, mdiPlay, mdiRepeat, mdiRepeatOnce, mdiShuffle, mdiSkipNext, mdiSkipPrevious,
    mdiVolumeHigh, mdiVolumeOff,
  } from "@mdi/js";
  import { sized, time } from "../format";
  import { currentMenu } from "../menus";
  import { player } from "../state/player.svelte";
  import { router } from "../state/router.svelte";
  import { ui } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
  import LikeButtons from "./LikeButtons.svelte";

  let dragging = $state<number | null>(null);
  const s = $derived(player.shown);
  const position = $derived(Math.min(dragging ?? s.position, s.duration || 0));
  const percent = $derived(s.duration ? (position / s.duration) * 100 : 0);
  const repeatLabel = $derived({ NONE: "Tekrar kapalı", ALL: "Tümünü tekrarla", ONE: "Birini tekrarla" }[player.queue.repeat]);

  // Site, otomatik oynatma listesini karıştırmıyor; asıl kuyruk boşken düğme işe yaramaz.
  const canShuffle = $derived(player.queue.items.length > 0);

  function commit() {
    if (dragging !== null) player.seek(dragging);
    dragging = null;
  }
</script>

<footer aria-label="Oynatıcı">
  <input class="progress" type="range" min="0" max={s.duration || 1} step="1" value={position} style:--fill={`${percent}%`}
    aria-label="Konum" aria-valuetext={`${time(position)} / ${time(s.duration)}`} disabled={s.adPlaying}
    oninput={(e) => (dragging = Number(e.currentTarget.value))} onchange={commit} />
  <div class="left">
    <button class="icon-button" aria-label="Önceki" onclick={() => player.send({ kind: "previous" })}><Icon path={mdiSkipPrevious} size={28} /></button>
    <button class="icon-button play" aria-label={s.playing ? "Duraklat" : "Oynat"} onclick={() => player.toggle()}>{#if player.pending}<span class="spinner"></span>{:else}<Icon path={s.playing ? mdiPause : mdiPlay} size={44} />{/if}</button>
    <button class="icon-button" aria-label="Sonraki" onclick={() => player.send({ kind: "next" })}><Icon path={mdiSkipNext} size={28} /></button>
    <span class="time">{time(position)} / {time(s.duration)}</span>
  </div>
  <div class="middle">
  <button class="now" aria-label="Oynatıcı sayfasını aç veya kapat" onclick={() => (router.playerOpen = !router.playerOpen)}>
    {#if s.artwork}<img src={sized(s.artwork, 120)} alt="" />{/if}
    <span class="info"><span class="title ellipsis">{s.title}</span><span class="artist ellipsis">{s.adPlaying ? "Sponsorlu • " : ""}{s.artist}</span></span>
  </button>
  {#if s.videoId && !s.adPlaying && !player.pending}
    <LikeButtons videoId={s.videoId} like={s.like} />
    <button class="icon-button" aria-label="İşlem menüsü" onclick={(event) => ui.openMenu(event, currentMenu())}><Icon path={mdiDotsVertical} /></button>
  {/if}
  </div>
  <div class="right">
    <div class="volume">
      <input type="range" min="0" max="100" value={s.muted ? 0 : s.volume} style:--fill={`${s.muted ? 0 : s.volume}%`} aria-label="Ses düzeyi"
        oninput={(e) => player.setVolume(Number(e.currentTarget.value))} />
      <button class="icon-button" aria-label={s.muted ? "Sesi aç" : "Sesi kapat"} onclick={() => player.send({ kind: "toggleMute" })}><Icon path={s.muted ? mdiVolumeOff : mdiVolumeHigh} /></button>
    </div>
    <button class={["icon-button", { on: player.queue.repeat !== "NONE" }]} title={repeatLabel} aria-label={repeatLabel}
      onclick={() => player.send({ kind: "cycleRepeat" })}><Icon path={player.queue.repeat === "ONE" ? mdiRepeatOnce : mdiRepeat} /></button>
    <button class={["icon-button", { on: player.queue.shuffle }]} title={canShuffle ? "Karıştır" : "Otomatik oynatma karıştırılamaz"} aria-label="Karıştır" disabled={!canShuffle} aria-pressed={player.queue.shuffle}
      onclick={() => player.send({ kind: "toggleShuffle" })}><Icon path={mdiShuffle} /></button>
    <button class="icon-button" aria-label={router.playerOpen ? "Oynatıcı sayfasını kapat" : "Oynatıcı sayfasını aç"}
      onclick={() => (router.playerOpen = !router.playerOpen)}><Icon path={router.playerOpen ? mdiMenuDown : mdiMenuUp} size={36} /></button>
  </div>
</footer>

<style>
  footer { position: relative; z-index: 5; display: grid; grid-template-columns: minmax(max-content, 1fr) minmax(0, 2fr) minmax(max-content, 1fr); align-items: center; height: var(--player-height); padding: 0 8px; background: var(--bar); }
  .left, .right { display: flex; align-items: center; }
  .right { justify-content: flex-end; color: #909090; }
  .right .on, .right .icon-button:hover { color: var(--text); }
  .play { width: 56px; height: 56px; }
  .spinner { width: 32px; height: 32px; border: 3px solid var(--outline); border-top-color: var(--text); border-radius: 50%; animation: spin 0.9s linear infinite; }
  @keyframes spin { to { transform: rotate(1turn); } }
  .time { margin-left: 8px; color: #aaa; font-size: 12px; font-variant-numeric: tabular-nums; }
  .middle { display: flex; align-items: center; justify-content: center; min-width: 0; height: 100%; padding: 0 16px; }
  .now { display: flex; align-items: center; gap: 16px; min-width: 0; height: 100%; margin-right: 16px; text-align: left; }
  .now img { width: 40px; height: 40px; border-radius: 2px; }
  .info { display: grid; gap: 4px; min-width: 0; }
  .title { font-weight: 500; }
  .artist { color: var(--text-2); }

  input[type="range"] { height: 16px; margin: 0; background: none; appearance: none; cursor: pointer; }
  input::-webkit-slider-runnable-track { height: 2px; background: linear-gradient(to right, var(--accent, #fff) var(--fill), rgb(255 255 255 / 0.2) var(--fill)); }
  input::-webkit-slider-thumb { width: 12px; height: 12px; margin-top: -5px; border-radius: 50%; background: var(--accent, #fff); appearance: none; opacity: 0; }
  input:hover::-webkit-slider-thumb, input:focus-visible::-webkit-slider-thumb { opacity: 1; }
  .progress { --accent: var(--red); position: absolute; top: -8px; left: 0; width: 100%; }
  .progress:hover::-webkit-slider-runnable-track { height: 4px; }
  .progress:hover::-webkit-slider-thumb { margin-top: -4px; }
  .volume { display: flex; align-items: center; }
  .volume input { width: 0; opacity: 0; transition: width 0.15s, opacity 0.15s; }
  .volume:hover input, .volume:focus-within input { width: 80px; opacity: 1; }
  @media (max-width: 760px) { .time { display: none; } }
</style>
