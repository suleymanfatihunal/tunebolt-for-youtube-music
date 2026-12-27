<script lang="ts">
  import { prefersReducedMotion } from "svelte/motion";
  import { fade } from "svelte/transition";
  import { blurCover, loadCover } from "../cover";

  /** Çalan şarkının kapağından pencere arka planı. Şarkı başına bir kez çizilir, sonra kıpırdamaz. */
  let { src }: { src: string | null } = $props();
  const SIZE = 64;
  let cover = $state.raw<HTMLImageElement | null>(null);
  const duration = $derived(prefersReducedMotion.current ? 0 : 800);

  $effect(() => {
    if (src) return loadCover(src, (image) => (cover = image));
    cover = null;
  });
</script>

<div aria-hidden="true">
  {#key cover}
    {#if cover}<canvas width={SIZE} height={SIZE} transition:fade={{ duration }} {@attach (canvas) => blurCover(canvas, cover!, 9)}></canvas>{/if}
  {/key}
</div>

<style>
  div { position: fixed; z-index: -1; inset: 0; background: var(--page); }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; }
  /* Beyaz kapakta da yazı okunur kalır. */
  div::after { content: ""; position: absolute; inset: 0; background: rgb(10 14 17 / 0.74); }
</style>
