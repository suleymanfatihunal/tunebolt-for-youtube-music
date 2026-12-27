<script lang="ts">
  import { player } from "../state/player.svelte";

  /** Kapağı etiketinde taşıyan plak. Şarkı çalarken döner, kol şarkının neresindeyse orada durur. */
  let { src, label }: { src: string | undefined; label: string } = $props();
  const s = $derived(player.shown);
  const START_DEG = 19;
  const SWEEP_DEG = 20;
  // Tam derecelerle ilerler; saniyelik konum bildirimi her seferinde hareket başlatmaz.
  const angle = $derived(s.playing ? START_DEG + Math.round((s.duration ? s.position / s.duration : 0) * SWEEP_DEG) : 0);
</script>

<div class="deck">
  <div class={["disc", { playing: s.playing }]}><img {src} alt={label} /></div>
  <div class="shine"></div>
  <svg class="arm" viewBox="0 0 40 200" style:transform="rotate({angle}deg)" aria-hidden="true">
    <circle cx="20" cy="22" r="17" fill="#3a2c20" /><circle cx="20" cy="22" r="10" fill="#c9b79a" />
    <path d="M20 22V150l-6 22" fill="none" stroke="#d9c9ae" stroke-width="5" stroke-linecap="round" stroke-linejoin="round" />
    <rect x="6" y="166" width="13" height="26" rx="3" transform="rotate(15 12 178)" fill="#e8a13a" />
  </svg>
</div>

<style>
  .deck { position: relative; width: min(88cqw, 100cqh); aspect-ratio: 1; animation: drop 0.7s cubic-bezier(0.2, 0.9, 0.3, 1); }
  @keyframes drop { from { opacity: 0; transform: translateY(-40px) rotate(-24deg) scale(1.06); } }
  .disc, .shine { position: absolute; inset: 0; border-radius: 50%; }
  .disc { display: grid; place-items: center; background: radial-gradient(circle, transparent 20%, rgb(255 255 255 / 0.07) 20.4%, transparent 21%), repeating-radial-gradient(circle, #14100d 0 2px, #221b16 2.6px 3.4px); box-shadow: 0 18px 50px rgb(0 0 0 / 0.55); animation: turn 3.6s linear infinite paused; }
  .playing { animation-play-state: running; }
  @keyframes turn { to { transform: rotate(1turn); } }
  .disc img { width: 38%; height: 38%; border-radius: 50%; outline: 4px solid #0d0a08; }
  .disc::after { content: ""; position: absolute; width: 2.4%; height: 2.4%; border-radius: 50%; background: #1b130d; box-shadow: 0 0 0 2px #c9b79a; }
  /* Işık yerinde durur, plak altında döner. */
  .shine { background: conic-gradient(from 20deg, transparent 0 8%, rgb(255 240 215 / 0.16) 13%, transparent 19% 58%, rgb(255 240 215 / 0.12) 63%, transparent 69%); mask-image: radial-gradient(circle, transparent 19.5%, #000 20%); }
  .arm { position: absolute; top: -2%; right: -7%; width: 14%; height: 70%; transform-origin: 50% 11%; transition: transform 0.9s cubic-bezier(0.5, 0, 0.2, 1); filter: drop-shadow(0 6px 6px rgb(0 0 0 / 0.4)); }
</style>
