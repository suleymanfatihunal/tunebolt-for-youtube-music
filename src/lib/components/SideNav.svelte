<script lang="ts">
  import { iconAdd, iconBookmark, iconBookmarkOutline, iconCompass, iconCompassOutline, iconHome, iconHomeOutline, iconMenu, iconPin, iconPlay } from "../icons";
  import { untrack } from "svelte";
  import { getPage, getSavedPage, type Item, type Page } from "../api";
  import { library } from "../state/library.svelte";
  import { player } from "../state/player.svelte";
  import { EXPLORE, HOME, LIBRARY, hashOf, router } from "../state/router.svelte";
  import { ui } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
  import Logo from "./Logo.svelte";
  import { t } from "../i18n";

  let { collapsed, onToggle }: { collapsed: boolean; onToggle: () => void } = $props();
  const entries = [
    { id: HOME, label: t("Home"), icon: iconHomeOutline, active: iconHome },
    { id: EXPLORE, label: t("Explore"), icon: iconCompassOutline, active: iconCompass },
    { id: LIBRARY, label: t("Library"), icon: iconBookmarkOutline, active: iconBookmark },
  ];
  let playlists = $state.raw<Item[]>([]);
  const PLAYLISTS = "guide";
  const signedIn = $derived(player.contentReady && player.loggedIn);
  const signedOut = $derived(player.ready && !player.loggedIn);
  const show = (page: Page) => (playlists = page.shelves.flatMap((shelf) => shelf.items));

  // Listeler alınamazsa menü yine çalışır; aynı içerik ve hata Kitaplık sayfasında görünür.
  $effect(() => {
    void library.version;
    if (signedOut) playlists = [];
    else if (signedIn) untrack(() => getPage(PLAYLISTS)).then(show, () => {});
  });
  getSavedPage(PLAYLISTS).then((page) => page && !playlists.length && show(page), () => {});

  const isActive = (id: string) => router.route.name === "browse" && router.route.browseId === id;
</script>

<nav class={["guide", { collapsed }]} aria-label={t("Main menu")}>
  <header>
    <button class="icon-button" aria-label={t("Menu")} onclick={onToggle}><Icon path={iconMenu} /></button>
    <button class="logo" aria-label={t("Home")} onclick={() => router.browse(HOME)}><Logo /></button>
  </header>
  {#each entries as entry (entry.id)}
    <button class={["entry", { active: isActive(entry.id) }]} aria-current={isActive(entry.id) ? "page" : undefined}
      data-prefetch={hashOf({ name: "browse", browseId: entry.id, params: null })} onclick={() => router.browse(entry.id)}>
      <Icon path={isActive(entry.id) ? entry.active : entry.icon} />
      <span>{entry.label}</span>
    </button>
  {/each}
  {#if !signedOut && (signedIn || playlists.length) && !collapsed}
    <hr />
    <button class="sign-in" onclick={() => (ui.dialog = { kind: "create", videoId: null })}><Icon path={iconAdd} size={20} /> {t("New playlist")}</button>
    {#each playlists as playlist (playlist.link?.browseId)}
      <div class="playlist-row">
        <button data-prefetch={hashOf({ name: "browse", ...playlist.link! })} class={["playlist", { active: isActive(playlist.link!.browseId) }]} onclick={() => router.browse(playlist.link!.browseId)}>
          <span class="ellipsis">{playlist.title}</span>
          <span class="detail ellipsis">{#if playlist.pinned}<Icon path={iconPin} size={12} />{/if}{playlist.columns.flat().map((run) => run.text).join("")}</span>
        </button>
        {#if playlist.playlistId}
          <button class="play" aria-label={t("Play {0}", playlist.title)} onclick={() => player.openItem(playlist)}><Icon path={iconPlay} size={13} /></button>
        {/if}
      </div>
    {/each}
  {:else if signedOut && !collapsed}
    <hr />
    <button class="sign-in" onclick={() => player.signIn()}>{t("Sign in")}</button>
    <p>{t("Sign in to create & share playlists, get personalized recommendations, and more.")}</p>
  {/if}
</nav>

<style>
  nav { width: var(--guide-width); padding: 0 8px; border-right: 1px solid var(--divider); background: var(--panel); overflow: hidden auto; }
  header { display: flex; align-items: center; gap: 4px; height: var(--nav-height); margin-bottom: 8px; padding-left: 8px; }
  .logo { display: flex; align-items: center; height: 40px; }
  .entry { display: flex; align-items: center; gap: 20px; width: 100%; height: 48px; padding: 0 16px; border-radius: 8px; font-size: 16px; font-weight: 500; }
  .entry:hover { background: var(--hover-strong); }
  .entry.active { background: var(--hover); }
  hr { margin: 24px 16px; border: 0; border-top: 1px solid var(--divider); }
  .playlist { display: grid; gap: 3px; width: 100%; padding: 8px 16px; border-radius: 8px; font-weight: 500; text-align: left; }
  .playlist-row { position: relative; }
  .playlist-row:hover .playlist, .playlist-row:focus-within .playlist { padding-right: 52px; }
  .play { position: absolute; top: 50%; right: 16px; display: grid; place-items: center; width: 24px; height: 24px; border-radius: 50%; background: var(--button); color: var(--button-text); opacity: 0; transform: translateY(-50%); }
  .playlist-row:hover .play, .play:focus-visible { opacity: 1; }
  .playlist:hover { background: var(--hover-strong); }
  .playlist.active { background: var(--hover); }
  .detail { color: var(--text-2); font-size: 12px; font-weight: 400; }
  .detail :global(svg) { margin-right: 6px; vertical-align: -2px; transform: rotate(45deg); }
  .sign-in { display: flex; align-items: center; justify-content: center; gap: 8px; width: calc(100% - 32px); height: 36px; margin: 0 16px 12px; border-radius: 18px; background: rgb(var(--ink) / 0.1); font-weight: 500; }
  .sign-in:hover { background: var(--hover-strong); }
  p { margin: 0 16px; color: var(--text-3); font-size: 12px; line-height: 1.5; }
  .collapsed { width: 72px; padding: 0 4px; border-color: transparent; }
  .collapsed header { padding-left: 12px; }
  .collapsed .logo { display: none; }
  .collapsed .entry { flex-direction: column; justify-content: center; gap: 6px; height: 64px; padding: 0; font-size: 10px; font-weight: 400; }
</style>
