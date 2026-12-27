<script lang="ts">
  import type { Theme } from "../api";

  /** Temanın yerleşimini gösteren küçük pencere. */
  let { id }: { id: Theme } = $props();
</script>

<span class="sample {id}" aria-hidden="true"><i class="nav"></i><i class="cover"></i><i class="cover two"></i><i class="cover three"></i><i class="bar"></i></span>

<style>
  .sample { --page: #030303; --shape: rgb(255 255 255 / 0.3); --nav: #1a1a1a; --bar: #2a2a2a; --accent: #f03; position: relative; display: block; width: 100%; height: 76px; overflow: hidden; border-radius: 10px; background: var(--page); }
  i { position: absolute; }
  .nav { inset: 0 auto 0 0; width: 20%; background: var(--nav); }
  .cover { top: 14px; left: 28%; width: 18%; aspect-ratio: 1; border-radius: 3px; background: var(--shape); }
  .two { left: 51%; }
  .three { left: 74%; }
  .bar { inset: auto 0 0; height: 14px; border-top: 2px solid var(--accent); background: var(--bar); }

  .light { --page: #fff; --shape: rgb(0 0 0 / 0.18); --nav: #ededed; --bar: #e2e2e2; }
  .auto { --page: linear-gradient(115deg, #030303 50%, #fff 50.5%); --shape: rgb(128 128 128 / 0.5); --bar: linear-gradient(115deg, #2a2a2a 50%, #e2e2e2 50.5%); }

  .glass { --page: radial-gradient(circle at 0 100%, #7a4a3c, transparent 65%), radial-gradient(circle at 100% 0, #3f7f8c, transparent 70%), #24343a; --nav: rgb(255 255 255 / 0.16); --bar: rgb(0 0 0 / 0.45); --shape: rgb(255 255 255 / 0.4); }
  .glass .nav { inset: 5px auto 22px 5px; border-radius: 6px; }
  .glass .cover { border-radius: 6px; }
  .glass .bar { inset: auto 5px 5px; height: 13px; border: 0; border-radius: 7px; }

  .vinyl { --page: #2a1c12; --nav: #1b130d; --bar: #120c08; --accent: transparent; --shape: #e8d3ab; }
  .vinyl .nav { width: 10%; }
  .vinyl .cover { left: 18%; }
  .vinyl .two { left: 44%; }
  .vinyl .three { left: 70%; width: 24%; top: 9px; border-radius: 50%; background: radial-gradient(circle, #e8a13a 26%, #0d0a08 28% 40%, #2b221b 42%, #0d0a08 46%); }

  .magazine { --page: #f4efe6; --nav: #14110f; --bar: #f4efe6; --accent: #14110f; --shape: #bdb3a2; }
  .magazine .nav { inset: 9px 8% auto; width: auto; height: 2px; box-shadow: 0 46px #c8102e; clip-path: inset(0); }
  .magazine .cover { top: 17px; left: 8%; width: 36%; height: 36px; aspect-ratio: auto; border-radius: 0; background: #c8102e; }
  .magazine .two { left: 50%; width: 19%; height: 22px; background: var(--shape); }
  .magazine .three { left: 73%; width: 19%; height: 22px; background: var(--shape); }

  .stereo { --page: #17181a; --nav: #232529; --bar: #2b1a03; --accent: #ffb02e; --shape: #4a4e55; }
  .stereo .bar { inset: 5px 5px auto; height: 18px; border: 1px solid #000; background: repeating-linear-gradient(90deg, #ffb02e 0 4px, transparent 4px 6px) 6px 50% / 45% 5px no-repeat, var(--bar); }
  .stereo .nav { inset: 28px auto 5px 5px; }
  .stereo .cover { top: 34px; border-radius: 0; box-shadow: 2px 2px #000; }
</style>
