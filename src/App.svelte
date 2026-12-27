<script lang="ts">
  import { iconClose } from "./lib/icons";
  import { onMount, untrack } from "svelte";
  import { reopenEngine } from "./lib/api";
  import CoverBackground from "./lib/components/CoverBackground.svelte";
  import EngineView from "./lib/components/EngineView.svelte";
  import Icon from "./lib/components/Icon.svelte";
  import Menu from "./lib/components/Menu.svelte";
  import MiniView from "./lib/components/MiniView.svelte";
  import PageView from "./lib/components/PageView.svelte";
  import PlayerBar from "./lib/components/PlayerBar.svelte";
  import PlayerPage from "./lib/components/PlayerPage.svelte";
  import PlaylistDialog from "./lib/components/PlaylistDialog.svelte";
  import SettingsDialog from "./lib/components/SettingsDialog.svelte";
  import SignInView from "./lib/components/SignInView.svelte";
  import SideNav from "./lib/components/SideNav.svelte";
  import TopBar from "./lib/components/TopBar.svelte";
  import { forgetAll, prefetch } from "./lib/state/pages";
  import { player } from "./lib/state/player.svelte";
  import { hashOf, parseHash, router } from "./lib/state/router.svelte";
  import { theme } from "./lib/state/theme.svelte";
  import { ui } from "./lib/state/ui.svelte";
  import { t } from "./lib/i18n";

  const NARROW = 936;
  let width = $state(window.innerWidth);
  let collapsedByUser = $state(localStorage.getItem("menuCollapsed") === "1");
  let scrolled = $state(false);
  let online = $state(navigator.onLine);
  let topBar = $state<TopBar>();
  let session = $state(0);
  let accountSeen: boolean | null = null;
  const collapsed = $derived(collapsedByUser || width < NARROW || theme.compactMenu);

  onMount(() => {
    player.start().catch((error) => (player.error = String(error)));
  });

  // Hesap değişince eski hesabın sayfaları atılır ve açık sayfa yeniden yüklenir.
  $effect(() => {
    if (!player.contentReady) return;
    const now = player.loggedIn;
    untrack(() => {
      if (accountSeen !== null && accountSeen !== now) {
        forgetAll();
        session += 1;
      }
      accountSeen = now;
      player.loadAccount();
    });
  });

  // Bağlantı yokken açılan site kendiliğinden yüklenmeyebilir: bağlantı gelince yeniden açılır,
  // yine de hazır olmazsa kullanıcıya söylenir.
  const RECONNECT_MS = 2000;
  const STUCK_MS = 25_000;
  let stuck = $state(false);
  let attempt = $state(0);
  let wasOffline = false;
  function reopen() {
    stuck = false;
    attempt += 1;
    reopenEngine().catch((error) => (player.error = String(error)));
  }

  $effect(() => {
    void attempt;
    const reconnected = online && wasOffline;
    wasOffline = !online;
    if (!online || player.contentReady || player.snapshot.signingIn) return;
    const retry = reconnected ? setTimeout(reopen, RECONNECT_MS) : undefined;
    const timer = setTimeout(() => (stuck = true), STUCK_MS);
    return () => {
      clearTimeout(retry);
      clearTimeout(timer);
      stuck = false;
    };
  });

  const notice = $derived(
    !online ? t("No internet connection. You can continue once you're back online.") : stuck ? t("YouTube Music couldn't be opened.") : player.error,
  );

  function toggleMenu() {
    collapsedByUser = !collapsedByUser;
    localStorage.setItem("menuCollapsed", collapsedByUser ? "1" : "0");
  }

  // Üzerinde kısa süre durulan bağlantının sayfası önceden istenir; tıklanınca hemen açılır.
  const HOVER_MS = 80;
  let hovered: Element | null = null;
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;
  function onHover(event: PointerEvent) {
    const link = (event.target as Element).closest?.('[data-prefetch], a[href^="#/"]') ?? null;
    if (link === hovered) return;
    hovered = link;
    clearTimeout(hoverTimer);
    const hash = link?.getAttribute("data-prefetch") ?? link?.getAttribute("href");
    if (hash && player.contentReady) hoverTimer = setTimeout(() => prefetch(parseHash(hash)), HOVER_MS);
  }

  function onKey(event: KeyboardEvent) {
    const target = event.target as HTMLElement;
    if (target.closest("input, textarea") || event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key === "/") {
      event.preventDefault();
      topBar?.focus();
    } else if (event.key === " " && player.active && !target.closest("button, a")) {
      event.preventDefault();
      player.toggle();
    } else if (event.key === "Escape") router.playerOpen = false;
  }
</script>

<svelte:window bind:innerWidth={width} bind:online onkeydown={onKey} onpointerover={onHover} />

{#if theme.current === "glass"}<CoverBackground src={player.shown.artwork} />{/if}
{#if ui.mini}<MiniView />
{:else}
<div class={["app", { "player-open": theme.designed && router.playerOpen && player.active }]}>
  <div class="upper">
    <SideNav {collapsed} onToggle={toggleMenu} />
    <main>
      <TopBar bind:this={topBar} scrolled={scrolled || router.playerOpen} />
      {#key `${session}${hashOf(router.route)}`}<PageView route={router.route} onScroll={(value) => (scrolled = value)} />{/key}
      {#if router.playerOpen && player.active}<PlayerPage />
      {:else if player.videoShown && player.active}<div class="mini"><EngineView /></div>{/if}
      {#if notice}
        <div class="notice" role="alert">
          <span>{notice}</span>
          {#if stuck}<button class="pill" onclick={reopen}>{t("Try again")}</button>
          {:else if online}<button class="icon-button" aria-label={t("Close")} onclick={() => (player.error = null)}><Icon path={iconClose} size={20} /></button>{/if}
        </div>
      {/if}
    </main>
  </div>
  {#if player.active}<PlayerBar />{/if}
  {#if ui.toast}<div class="notice toast" role="status">{ui.toast}</div>{/if}
</div>
{/if}
{#if player.snapshot.signingIn}<SignInView />{/if}
<Menu />
{#key ui.dialog}
  {#if ui.dialog?.kind === "settings"}<SettingsDialog />
  {:else if ui.dialog}<PlaylistDialog dialog={ui.dialog} />{/if}
{/key}

<style>
  .app { display: flex; flex-direction: column; height: 100vh; }
  .upper { display: flex; flex: 1; min-height: 0; }
  main { position: relative; flex: 1; min-width: 0; overflow: hidden; }
  /* Tasarım temalarında oynatıcı sayfası saydamdır; altındaki sayfa görünmez ve çizilmez. */
  main > :global(.viewport) { transition: opacity 0.2s, visibility 0.2s; }
  .player-open main > :global(.viewport) { visibility: hidden; opacity: 0; }
  /* Sitedeki küçük oynatıcı gibi: klip ve reklam başka sayfadayken de görünür. */
  .mini { position: absolute; z-index: 2; right: 24px; bottom: 16px; height: 180px; aspect-ratio: 16 / 9; background: #000; box-shadow: 0 4px 22px 3px rgb(0 0 0 / 0.4); }
  .notice.toast { position: fixed; z-index: 30; bottom: 88px; }
  .notice { position: absolute; z-index: 6; bottom: 16px; left: 16px; display: flex; align-items: center; gap: 8px; min-height: 48px; padding: 4px 16px; border-radius: 4px; background: var(--button); color: var(--button-text); }
</style>
