<script lang="ts" module>
  /** Alanı en son isteyen görünüm; kapanan eski görünüm yenisini gizlemesin. */
  let owner: symbol | null = null;
</script>

<script lang="ts">
  import { onDestroy } from "svelte";
  import { placeEngine, type Area } from "../api";
  import { player } from "../state/player.svelte";
  import { ui } from "../state/ui.svelte";

  /** Resmi oynatıcının bu öğenin üstüne yerleştirildiği boş alan. */
  let element: HTMLElement;
  const me = Symbol();

  function place(area: Area | null) {
    if (area) owner = me;
    else if (owner !== me) return;
    placeEngine(area).catch((error) => (player.error = String(error)));
  }

  function measure() {
    const { x, y, width, height } = element.getBoundingClientRect();
    place(width >= 1 && height >= 1 ? { x, y, width, height } : null);
  }

  $effect(() => {
    if (ui.covered) return place(null);
    let alive = true;
    const observer = new ResizeObserver(measure);
    // Sayfa açılırken kayıyor; yer, hareket bitince ölçülür.
    const moving = document.getAnimations().filter(({ effect }) =>
      effect instanceof KeyframeEffect && effect.target?.contains(element) && effect.getTiming().iterations === 1);
    Promise.allSettled(moving.map((animation) => animation.finished)).then(() => {
      if (!alive) return;
      observer.observe(element);
      observer.observe(document.body);
    });
    return () => {
      alive = false;
      observer.disconnect();
    };
  });

  onDestroy(() => place(null));
</script>

<div bind:this={element}></div>

<style>
  div { width: 100%; height: 100%; }
</style>
