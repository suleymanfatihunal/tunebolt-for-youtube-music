<script lang="ts">
  import { time } from "../format";
  import { player } from "../state/player.svelte";
  import { t } from "../i18n";

  /** Sürüklenirken seçilen saniye; bırakılınca şarkı oraya atlar. */
  let { dragging = $bindable(null) }: { dragging?: number | null } = $props();
  const s = $derived(player.shown);
  const position = $derived(Math.min(dragging ?? s.position, s.duration || 0));
  const percent = $derived(s.duration ? (position / s.duration) * 100 : 0);

  function commit() {
    if (dragging !== null) player.seek(dragging);
    dragging = null;
  }
</script>

<input class="range" type="range" min="0" max={s.duration || 1} step="1" value={position} style:--fill={`${percent}%`}
  aria-label={t("Seek")} aria-valuetext={`${time(position)} / ${time(s.duration)}`} disabled={s.adPlaying}
  oninput={(e) => (dragging = Number(e.currentTarget.value))} onchange={commit} />

<style>
  input { --accent: var(--progress); position: absolute; top: -8px; left: 0; width: 100%; }
  input:hover::-webkit-slider-runnable-track { height: 4px; }
  input:hover::-webkit-slider-thumb { margin-top: -4px; }
</style>
