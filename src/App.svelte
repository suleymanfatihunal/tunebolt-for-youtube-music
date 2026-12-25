<script lang="ts">
  import { onMount } from "svelte";
  import {
    getHealth, getSnapshot, onSnapshot, playerCommand, setEngineVisible,
    type EngineHealth, type PlayerCommand, type PlayerSnapshot,
  } from "./lib/api";

  // Aşama 2a deneme ekranı. Aşama 3'te gerçek arayüzle değiştirilecek.
  let snapshot = $state<PlayerSnapshot | null>(null);
  let health = $state<EngineHealth | null>(null);
  let videoId = $state("OW666AK0_YA");
  let error = $state<string | null>(null);

  async function run(action: () => Promise<void>) {
    try {
      error = null;
      await action();
    } catch (e) {
      error = String(e);
    }
  }
  const send = (command: PlayerCommand) => run(() => playerCommand(command));
  const time = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

  onMount(() => {
    const unlisten = onSnapshot((s) => (snapshot = s));
    getSnapshot().then((s) => (snapshot ??= s), (e) => (error = String(e)));
    const timer = setInterval(() => getHealth().then((h) => (health = h), (e) => (error = String(e))), 1000);
    return () => {
      clearInterval(timer);
      unlisten.then((stop) => stop());
    };
  });
</script>

<main>
  <h1>Motor denemesi</h1>
  <p>
    Motor: {health?.ready ? "hazır" : "yükleniyor"} · Oturum: {snapshot?.loggedIn ? "açık" : "kapalı"}
    · Sinyal: {health?.heartbeats ?? 0} · En uzun boşluk: {health?.longestGapMs ?? 0} ms · Takılma: {health?.stalledMs ?? 0} ms
  </p>
  <section>
    <button onclick={() => run(() => setEngineVisible(true))}>Motoru göster (oturum aç)</button>
    <button onclick={() => run(() => setEngineVisible(false))}>Motoru gizle</button>
  </section>
  <section>
    <input bind:value={videoId} aria-label="Video kimliği" />
    <button disabled={!health?.ready} onclick={() => send({ kind: "open", videoId })}>Aç ve çal</button>
  </section>
  {#if snapshot?.videoId}
    <h2>{snapshot.adPlaying ? "Reklam" : snapshot.title}</h2>
    <p>{snapshot.artist} · {time(snapshot.position)} / {time(snapshot.duration)}</p>
    <section>
      <button onclick={() => send({ kind: "previous" })}>Önceki</button>
      <button onclick={() => send({ kind: snapshot?.playing ? "pause" : "play" })}>{snapshot.playing ? "Duraklat" : "Çal"}</button>
      <button onclick={() => send({ kind: "next" })}>Sonraki</button>
      <input type="range" min="0" max="100" value={snapshot.volume} aria-label="Ses"
        onchange={(e) => send({ kind: "setVolume", volume: Number(e.currentTarget.value) })} />
    </section>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
</main>

<style>
  :global(body) { margin: 0; background: #030303; color: #fff; font: 14px Roboto, Arial, sans-serif; }
  main { padding: 24px; }
  section { display: flex; gap: 8px; margin: 12px 0; }
  p { color: rgb(255 255 255 / 0.7); }
</style>
