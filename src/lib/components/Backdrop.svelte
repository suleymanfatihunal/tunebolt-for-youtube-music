<script lang="ts">
  import { sized } from "../format";

  /** Kapağın bulanık yansıması. Küçük bir tuvale bir kez çizilir; canlı bulanıklaştırma kaydırmayı yavaşlatıyordu. */
  let { src }: { src: string } = $props();
  const WIDTH = 64;
  const HEIGHT = 32;
  let canvas: HTMLCanvasElement;
  let ready = $state(false);

  $effect(() => {
    const image = new Image();
    image.onload = () => {
      const context = canvas.getContext("2d");
      if (!context) return;
      context.filter = "blur(6px) saturate(1.4)";
      // Kenarlar bulanıklıkla kararmasın diye taşarak çizilir.
      context.drawImage(image, -12, -28, WIDTH + 24, WIDTH + 24);
      ready = true;
    };
    image.src = sized(src, 60) ?? src;
    return () => (image.onload = null);
  });
</script>

<canvas bind:this={canvas} width={WIDTH} height={HEIGHT} class={{ ready }} aria-hidden="true"></canvas>
<div class="fade"></div>

<style>
  canvas, .fade { position: absolute; z-index: -1; inset: 0 0 auto; width: 100%; height: 480px; }
  canvas { opacity: 0; transition: opacity 0.3s; }
  .ready { opacity: 0.35; }
  .fade { background: linear-gradient(transparent 20%, var(--bg) 85%); }
</style>
