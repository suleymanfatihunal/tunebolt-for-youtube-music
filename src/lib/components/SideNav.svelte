<script lang="ts">
  import { mdiBookmark, mdiBookmarkOutline, mdiCompass, mdiCompassOutline, mdiHome, mdiHomeOutline, mdiMenu } from "@mdi/js";
  import { showSignIn } from "../api";
  import { player } from "../state/player.svelte";
  import { EXPLORE, HOME, LIBRARY, router } from "../state/router.svelte";
  import Icon from "./Icon.svelte";
  import Logo from "./Logo.svelte";

  let { collapsed, onToggle }: { collapsed: boolean; onToggle: () => void } = $props();
  const entries = [
    { id: HOME, label: "Ana Sayfa", icon: mdiHomeOutline, active: mdiHome },
    { id: EXPLORE, label: "Keşfet", icon: mdiCompassOutline, active: mdiCompass },
    { id: LIBRARY, label: "Kitaplık", icon: mdiBookmarkOutline, active: mdiBookmark },
  ];
  const isActive = (id: string) => router.route.name === "browse" && router.route.browseId === id;
</script>

<nav class={{ collapsed }} aria-label="Ana menü">
  <header>
    <button class="icon-button" aria-label="Menü" onclick={onToggle}><Icon path={mdiMenu} /></button>
    <button class="logo" aria-label="Ana Sayfa" onclick={() => router.browse(HOME)}><Logo /></button>
  </header>
  {#each entries as entry (entry.id)}
    <button class={["entry", { active: isActive(entry.id) }]} aria-current={isActive(entry.id) ? "page" : undefined}
      onclick={() => router.browse(entry.id)}>
      <Icon path={isActive(entry.id) ? entry.active : entry.icon} />
      <span>{entry.label}</span>
    </button>
  {/each}
  {#if player.ready && !player.snapshot.loggedIn && !collapsed}
    <hr />
    <button class="sign-in" onclick={showSignIn}>Oturum aç</button>
    <p>Oynatma listeleri oluşturup paylaşmak, kişiselleştirilmiş öneriler almak ve daha fazlası için oturum açın.</p>
  {/if}
</nav>

<style>
  nav { width: var(--guide-width); padding: 0 8px; border-right: 1px solid var(--divider); background: var(--bg); overflow: hidden auto; }
  header { display: flex; align-items: center; gap: 4px; height: var(--nav-height); margin-bottom: 8px; padding-left: 8px; }
  .logo { display: flex; align-items: center; height: 40px; }
  .entry { display: flex; align-items: center; gap: 20px; width: 100%; height: 48px; padding: 0 16px; border-radius: 8px; font-size: 16px; font-weight: 500; }
  .entry:hover { background: var(--hover-strong); }
  .entry.active { background: var(--hover); }
  hr { margin: 24px 16px; border: 0; border-top: 1px solid var(--divider); }
  .sign-in { width: calc(100% - 32px); height: 36px; margin: 0 16px 12px; border-radius: 18px; background: rgb(255 255 255 / 0.1); font-weight: 500; }
  .sign-in:hover { background: var(--hover-strong); }
  p { margin: 0 16px; color: var(--text-3); font-size: 12px; line-height: 1.5; }
  .collapsed { width: 72px; padding: 0 4px; border-color: transparent; }
  .collapsed header { padding-left: 12px; }
  .collapsed .logo { display: none; }
  .collapsed .entry { flex-direction: column; justify-content: center; gap: 6px; height: 64px; padding: 0; font-size: 10px; font-weight: 400; }
</style>
