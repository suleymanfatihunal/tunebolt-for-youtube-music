<script lang="ts">
  import { mdiAccountCircle, mdiArrowLeft, mdiClose, mdiDotsVertical, mdiHistory, mdiMagnify } from "@mdi/js";
  import { removeSearch, searchHistory, searchSuggestions } from "../api";
  import { sized } from "../format";
  import { accountMenu, appMenu } from "../menus";
  import { player } from "../state/player.svelte";
  import { router } from "../state/router.svelte";
  import { ui } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "../i18n";

  let { scrolled }: { scrolled: boolean } = $props();
  let input: HTMLInputElement;
  let query = $state("");
  let focused = $state(false);
  let suggestions = $state.raw<string[]>([]);
  let history = $state.raw<string[]>([]);
  let highlighted = $state(-1);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let latest = 0;

  const fromHistory = $derived(!query.trim());
  const options = $derived(fromHistory ? history : suggestions);
  const open = $derived(focused && options.length > 0);

  $effect(() => {
    if (router.route.name === "search") query = router.route.query;
  });

  $effect(() => {
    ui.searching = open;
  });

  // Google'ın sayfası yüklenene kadar düğme bekler; açılmazsa yeniden denenebilir.
  const SIGN_IN_WAIT_MS = 10_000;
  let openingSignIn = $state(false);
  function signIn() {
    openingSignIn = true;
    setTimeout(() => (openingSignIn = false), SIGN_IN_WAIT_MS);
    player.signIn();
  }
  $effect(() => {
    if (player.snapshot.signingIn || player.error) openingSignIn = false;
  });

  function openAccountMenu(event: MouseEvent) {
    const { account } = player;
    ui.openMenu(event, accountMenu(), account && { title: account.name, detail: account.detail, image: account.photo });
  }

  export function focus() {
    input.focus();
    input.select();
  }

  async function onFocus() {
    focused = true;
    highlighted = -1;
    history = await searchHistory().catch(() => []);
  }

  function onInput() {
    highlighted = -1;
    clearTimeout(timer);
    const text = query.trim();
    const request = ++latest;
    if (!text) return;
    timer = setTimeout(async () => {
      // Öneri isteğe bağlıdır; alınamazsa arama yine çalışır.
      const found = await searchSuggestions(text).catch(() => []);
      if (request === latest) suggestions = found;
    }, 150);
  }

  function submit(text: string) {
    const value = text.trim();
    if (!value) return;
    latest++;
    clearTimeout(timer);
    query = value;
    input.blur();
    router.go({ name: "search", query: value, params: null });
  }

  function onKey(event: KeyboardEvent) {
    if (event.key === "Enter") submit(options[highlighted] ?? query);
    else if (event.key === "Escape") input.blur();
    else if (open && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      highlighted = ((highlighted + 1 + step + options.length + 1) % (options.length + 1)) - 1;
    }
  }

  async function forget(text: string) {
    await removeSearch(text).catch(() => {});
    history = history.filter((entry) => entry !== text);
  }
</script>

<header class={{ scrolled }}>
  <button class="icon-button back" aria-label={t("Back")} onclick={() => window.history.back()}><Icon path={mdiArrowLeft} /></button>
  <div class={["box", { open }]}>
    <Icon path={mdiMagnify} />
    <input bind:this={input} bind:value={query} type="text" spellcheck="false" autocomplete="off"
      placeholder={t("Search songs, albums, artists, podcasts")} aria-label={t("Search")} role="combobox" aria-expanded={open} aria-controls="search-options"
      onfocus={onFocus} onblur={() => (focused = false)} oninput={onInput} onkeydown={onKey} />
    {#if query}
      <button class="icon-button" aria-label={t("Clear search")} onmousedown={(e) => e.preventDefault()}
        onclick={() => { query = ""; input.focus(); }}><Icon path={mdiClose} /></button>
    {/if}
    {#if open}
      <ul id="search-options" role="listbox">
        {#each options as option, i (option)}
          <li role="option" aria-selected={i === highlighted} class={{ highlighted: i === highlighted }}>
            <button class="option" tabindex="-1" onmousedown={(e) => e.preventDefault()} onclick={() => submit(option)}>
              <Icon path={fromHistory ? mdiHistory : mdiMagnify} /><span class="ellipsis">{option}</span>
            </button>
            {#if fromHistory}
              <button class="icon-button" tabindex="-1" aria-label={t("Remove from history")} onmousedown={(e) => e.preventDefault()}
                onclick={() => forget(option)}><Icon path={mdiClose} size={20} /></button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
  {#if !player.loggedIn}
    <div class="signed-out">
      <button class="icon-button" title={t("Settings")} aria-label={t("Settings")} aria-haspopup="menu" onclick={(event) => ui.openMenu(event, appMenu())}><Icon path={mdiDotsVertical} /></button>
      {#if player.ready}<button class="pill filled" disabled={openingSignIn} onclick={signIn}>{openingSignIn ? t("Opening…") : t("Sign in")}</button>{/if}
    </div>
  {:else}
    <button class="icon-button account" aria-label={t("Account")} aria-haspopup="menu" onclick={openAccountMenu}>
      {#if player.account?.photo}<img src={sized(player.account.photo, 64)} alt="" />
      {:else if !player.account && !player.accountMissing}<span class="blank"></span>
      {:else}<Icon path={mdiAccountCircle} size={32} />{/if}
    </button>
  {/if}
</header>

<style>
  header { position: absolute; z-index: 3; inset: 0 12px auto 0; display: flex; align-items: center; justify-content: space-between; gap: 16px; height: var(--nav-height); padding: 0 var(--gutter); transition: background 0.2s; }
  .scrolled { background: var(--bg); box-shadow: 0 1px var(--divider); }
  .back { position: absolute; left: calc((var(--gutter) - 40px) / 2); }
  .box { position: relative; display: flex; align-items: center; width: min(480px, 100%); height: 42px; padding-left: 16px; border: 1px solid var(--outline); border-radius: 8px; background: rgb(var(--ink) / 0.15); color: var(--text-2); }
  .box:focus-within { background: var(--surface); }
  .box.open { border-radius: 8px 8px 0 0; }
  input { flex: 1; min-width: 0; height: 100%; padding: 0 16px; border: 0; outline: 0; background: none; color: var(--text); font: inherit; font-size: 16px; user-select: text; }
  input::placeholder { color: rgb(var(--ink) / 0.5); }
  .signed-out { display: flex; align-items: center; gap: 8px; }
  .account { width: 40px; height: 40px; }
  .account img, .blank { width: 32px; height: 32px; border-radius: 50%; background: var(--surface); }
  ul { position: absolute; top: 100%; left: -1px; right: -1px; margin: 0; padding: 8px 0; list-style: none; border: 1px solid var(--outline); border-top: 0; border-radius: 0 0 8px 8px; background: var(--surface); }
  li { display: flex; align-items: center; padding-right: 8px; color: var(--text); }
  li:hover, .highlighted { background: var(--hover); }
  .option { display: flex; flex: 1; align-items: center; gap: 16px; min-width: 0; height: 40px; padding: 0 16px; font-size: 16px; text-align: left; }
</style>
