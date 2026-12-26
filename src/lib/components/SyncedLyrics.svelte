<script lang="ts">
  import { untrack } from "svelte";
  import type { LyricLine } from "../api";
  import { player } from "../state/player.svelte";

  let { lines, scroller }: { lines: LyricLine[]; scroller: HTMLElement | undefined } = $props();

  /** Konum bildirimi birkaç yüz milisaniye oynayabilir; satır bu yüzden geri atlamasın. */
  const JITTER_S = 0.3;
  /** Kullanıcı sözleri kendisi kaydırınca bu kadar süre çalan satıra dönülmez. */
  const BROWSING_MS = 4000;

  let active = $state(-1);
  let browsing = $state(false);
  let browsingTimer: ReturnType<typeof setTimeout> | undefined;
  let list: HTMLElement;

  /** Konum saniyede bir bildirilir; aradaki satır değişimleri için bir sonraki satırın zamanı kurulur. */
  $effect(() => {
    const { snapshot } = player;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const update = () => {
      const position = player.positionNow();
      const next = lines.findIndex((line) => line.start > position);
      const found = (next < 0 ? lines.length : next) - 1;
      const isJitter = found === active - 1 && lines[active].start - position < JITTER_S;
      if (!isJitter) active = found;
      if (snapshot.playing && next >= 0) timer = setTimeout(update, Math.max(20, (lines[next].start - position) * 1000));
    };
    untrack(update);
    return () => clearTimeout(timer);
  });

  function browse() {
    browsing = true;
    clearTimeout(browsingTimer);
    browsingTimer = setTimeout(() => (browsing = false), BROWSING_MS);
  }

  function open(line: LyricLine) {
    clearTimeout(browsingTimer);
    browsing = false;
    player.seek(line.start);
  }

  let placed = false;
  $effect(() => {
    if (!scroller || browsing) return;
    const row = list.children[Math.max(active, 0)] as HTMLElement;
    const [box, target] = [scroller.getBoundingClientRect(), row.getBoundingClientRect()];
    const top = scroller.scrollTop + target.top - box.top - (box.height - target.height) * 0.4;
    // Sekme açılınca çalan satır kaymadan yerinde görünür.
    const calm = !placed || matchMedia("(prefers-reduced-motion: reduce)").matches;
    placed = true;
    scroller.scrollTo({ top, behavior: calm ? "instant" : "smooth" });
  });

  $effect(() => {
    scroller?.addEventListener("wheel", browse, { passive: true });
    scroller?.addEventListener("pointerdown", browse);
    return () => {
      scroller?.removeEventListener("wheel", browse);
      scroller?.removeEventListener("pointerdown", browse);
      clearTimeout(browsingTimer);
    };
  });
</script>

<div class="lines" bind:this={list}>
  {#each lines as line, i (i)}
    <button class={{ active: i === active }} aria-current={i === active} onclick={() => open(line)}>{line.text || "♪"}</button>
  {/each}
</div>

<style>
  .lines { display: grid; gap: 4px; padding: 16px 0; }
  button { padding: 8px; border-radius: 8px; color: var(--text-2); font-size: 22px; font-weight: 700; line-height: 1.3; text-align: left; overflow-wrap: anywhere; opacity: 0.6; transition: color 0.25s, opacity 0.25s; }
  button:hover { opacity: 1; }
  .active { color: var(--text); opacity: 1; }
</style>
