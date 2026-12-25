<script lang="ts">
  import { mdiClose } from "@mdi/js";
  import { onMount } from "svelte";
  import Icon from "./lib/components/Icon.svelte";
  import PageView from "./lib/components/PageView.svelte";
  import PlayerBar from "./lib/components/PlayerBar.svelte";
  import PlayerPage from "./lib/components/PlayerPage.svelte";
  import SideNav from "./lib/components/SideNav.svelte";
  import TopBar from "./lib/components/TopBar.svelte";
  import { forgetAll } from "./lib/state/pages";
  import { player } from "./lib/state/player.svelte";
  import { hashOf, router } from "./lib/state/router.svelte";

  const NARROW = 936;
  let width = $state(window.innerWidth);
  let collapsedByUser = $state(localStorage.getItem("menuCollapsed") === "1");
  let scrolled = $state(false);
  let online = $state(navigator.onLine);
  let topBar: TopBar;
  let session = $state(0);
  let loggedIn: boolean | null = null;
  const collapsed = $derived(collapsedByUser || width < NARROW);

  onMount(() => {
    player.start().catch((error) => (player.error = String(error)));
  });

  // Hesap değişince eski hesabın sayfaları atılır ve açık sayfa yeniden yüklenir.
  $effect(() => {
    if (!player.ready) return;
    const now = player.snapshot.loggedIn;
    if (loggedIn !== null && loggedIn !== now) {
      forgetAll();
      session += 1;
    }
    loggedIn = now;
  });

  function toggleMenu() {
    collapsedByUser = !collapsedByUser;
    localStorage.setItem("menuCollapsed", collapsedByUser ? "1" : "0");
  }

  function onKey(event: KeyboardEvent) {
    const target = event.target as HTMLElement;
    if (target.closest("input, textarea") || event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key === "/") {
      event.preventDefault();
      topBar.focus();
    } else if (event.key === " " && player.active && !target.closest("button, a")) {
      event.preventDefault();
      player.toggle();
    } else if (event.key === "Escape") router.playerOpen = false;
  }
</script>

<svelte:window bind:innerWidth={width} bind:online onkeydown={onKey} />

<div class="app">
  <div class="upper">
    <SideNav {collapsed} onToggle={toggleMenu} />
    <main>
      <TopBar bind:this={topBar} scrolled={scrolled || router.playerOpen} />
      {#key `${session}${hashOf(router.route)}`}<PageView route={router.route} onScroll={(value) => (scrolled = value)} />{/key}
      {#if router.playerOpen && player.active}<PlayerPage />{/if}
      {#if !online || player.error}
        <div class="notice" role="alert">
          <span>{online ? player.error : "İnternet bağlantısı yok. Bağlantı gelince devam edebilirsin."}</span>
          {#if online}<button class="icon-button" aria-label="Kapat" onclick={() => (player.error = null)}><Icon path={mdiClose} size={20} /></button>{/if}
        </div>
      {/if}
    </main>
  </div>
  {#if player.active}<PlayerBar />{/if}
</div>

<style>
  .app { display: flex; flex-direction: column; height: 100vh; }
  .upper { display: flex; flex: 1; min-height: 0; }
  main { position: relative; flex: 1; min-width: 0; overflow: hidden; }
  .notice { position: absolute; z-index: 6; bottom: 16px; left: 16px; display: flex; align-items: center; gap: 8px; min-height: 48px; padding: 4px 16px; border-radius: 4px; background: #f1f1f1; color: #0f0f0f; }
</style>
