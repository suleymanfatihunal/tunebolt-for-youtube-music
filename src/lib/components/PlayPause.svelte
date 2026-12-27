<script lang="ts">
  /** Oynat üçgeni iki parçadan oluşur; duraklatınca her parça bir çubuğa dönüşür. */
  let { playing, size }: { playing: boolean; size: number } = $props();
</script>

<svg class={{ playing }} width={size} height={size} viewBox="0 0 24 24" aria-hidden="true"><path class="first" /><path class="second" /></svg>

<style>
  /* Köşeleri, dolguyla aynı renkteki yuvarlak birleşimli çizgi yuvarlatır. */
  path { fill: currentColor; stroke: currentColor; stroke-width: 3; stroke-linejoin: round; transition: d 0.28s cubic-bezier(0.3, 0, 0, 1); }
  .first { d: path("M6.25 4.48L12.5 8.03L12.5 15.97L6.25 19.52Z"); }
  .second { d: path("M12.5 8.03L19.47 12L19.47 12L12.5 15.97Z"); }
  .playing .first { d: path("M6.75 5L8.25 5L8.25 19L6.75 19Z"); }
  .playing .second { d: path("M15.75 5L17.25 5L17.25 19L15.75 19Z"); }
</style>
