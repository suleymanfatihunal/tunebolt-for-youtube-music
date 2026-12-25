<script lang="ts">
  import type { TextRun } from "../api";
  import { hashOf } from "../state/router.svelte";
  let { runs }: { runs: TextRun[] } = $props();
</script>

{#each runs as run}{#if run.browseId}<a
      href={hashOf({ name: "browse", browseId: run.browseId, params: null })}
      onclick={(event) => event.stopPropagation()}>{run.text}</a
    >{:else}{run.text}{/if}{/each}
