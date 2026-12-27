<script lang="ts">
  import { blurCover, loadCover } from "../cover";

  /** Sayfanın başındaki kapağın bulanık yansıması. */
  let { src }: { src: string } = $props();
  const WIDTH = 64;
  const HEIGHT = 32;
  let canvas: HTMLCanvasElement;
  let ready = $state(false);

  $effect(() =>
    loadCover(src, (image) => {
      blurCover(canvas, image, 6);
      ready = true;
    }),
  );
</script>

<canvas bind:this={canvas} width={WIDTH} height={HEIGHT} class={{ ready }} aria-hidden="true"></canvas>
<div class="fade"></div>

<style>
  canvas, .fade { position: absolute; z-index: -1; inset: 0 0 auto; width: 100%; height: 480px; }
  canvas { opacity: 0; transition: opacity 0.3s; }
  .ready { opacity: 0.35; }
  .fade { background: linear-gradient(transparent 20%, var(--bg) 85%); }
</style>
