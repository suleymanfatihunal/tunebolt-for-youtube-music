<script lang="ts">
  import { iconExpand, iconSkipNext, iconSkipPrevious } from "../icons";
  import { sized } from "../format";
  import { player } from "../state/player.svelte";
  import { ui } from "../state/ui.svelte";
  import EngineView from "./EngineView.svelte";
  import Icon from "./Icon.svelte";
  import LikeButtons from "./LikeButtons.svelte";
  import PlayPause from "./PlayPause.svelte";
  import SeekBar from "./SeekBar.svelte";
  import { t } from "../i18n";

  const s = $derived(player.shown);
</script>

<div class="mini">
  <div class="stage">
    {#if player.videoShown}<div class="video"><EngineView /></div>
    {:else if s.artwork}<img src={sized(s.artwork, 640)} alt="" />{/if}
  </div>
  <div class="bar">
    <SeekBar />
    {#if player.error}<p class="error" role="alert">{player.error}</p>
    {:else}
      <div class="info"><b class="ellipsis">{s.title ?? t("Nothing is playing")}</b><span class="ellipsis">{s.adPlaying ? `${t("Sponsored")} • ` : ""}{s.artist}</span></div>
    {/if}
    <div class="controls">
      <span class="side">{#if s.videoId && !s.adPlaying && !player.pending}<LikeButtons videoId={s.videoId} like={s.like} />{/if}</span>
      <button class="icon-button back" aria-label={t("Previous")} onclick={() => player.send({ kind: "previous" })}><Icon path={iconSkipPrevious} /></button>
      <button class="icon-button play" aria-label={s.playing ? t("Pause") : t("Play")} onclick={() => player.toggle()}><PlayPause playing={s.playing} size={30} /></button>
      <button class="icon-button forward" aria-label={t("Next")} onclick={() => player.send({ kind: "next" })}><Icon path={iconSkipNext} /></button>
      <span class="side end"><button class="icon-button" title={t("Close miniplayer")} aria-label={t("Close miniplayer")} onclick={() => ui.setMini(false)}><Icon path={iconExpand} /></button></span>
    </div>
  </div>
</div>

<style>
  .mini { display: flex; flex-direction: column; height: 100vh; background: var(--player); }
  .stage { display: grid; place-items: center; flex: 1; min-height: 0; background: #000; }
  .stage img { width: 100%; height: 100%; min-height: 0; }
  .video { width: 100%; aspect-ratio: 16 / 9; }
  .bar { position: relative; padding: 16px 8px 8px; }
  .info { display: grid; gap: 4px; padding: 0 8px 8px; text-align: center; color: var(--text-2); }
  .error { padding: 0 8px 8px; text-align: center; }
  b { color: var(--text); font-size: 16px; font-weight: 500; }
  .controls { display: flex; align-items: center; justify-content: center; }
  .play { width: 56px; height: 56px; }
  .side { display: flex; flex: 1; }
  .end { justify-content: flex-end; }
</style>
