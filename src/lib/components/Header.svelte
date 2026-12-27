<script lang="ts">
  import { iconBookmark, iconBookmarkOutline, iconEdit, iconMix, iconMore, iconPlay, iconShare, iconShuffle } from "../icons";
  import type { PageHeader } from "../api";
  import { sized } from "../format";
  import { headerMenu } from "../menus";
  import { pop } from "../motion";
  import { library } from "../state/library.svelte";
  import { player } from "../state/player.svelte";
  import { ui } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";
  import Runs from "./Runs.svelte";
  import { t } from "../i18n";

  let { header, browseId }: { header: PageHeader; browseId: string } = $props();
  // Sayfadaki ilk durumdan başlar, kullanıcı değiştirdikçe burada güncellenir.
  let saved = $derived(header.library?.saved ?? false);
  let subscribed = $derived(header.subscription?.subscribed ?? false);

  async function toggleSaved(playlistId: string) {
    saved = !saved;
    if (!(await library.setSaved(playlistId, saved))) saved = !saved;
  }

  async function toggleSubscribed(channelId: string) {
    subscribed = !subscribed;
    if (!(await library.setSubscribed(channelId, subscribed))) subscribed = !subscribed;
  }
  let expanded = $state(false);
  const long = $derived((header.description?.length ?? 0) > 140);
</script>

{#snippet description()}
  {#if header.description}
    <p class={["description", { expanded }]}>{header.description}</p>
    {#if long}<button class="more" onclick={() => (expanded = !expanded)}>{expanded ? t("LESS") : t("MORE")}</button>{/if}
  {/if}
{/snippet}

{#if header.kind === "artist"}
  <div class="artist">
    {#if header.thumbnail}<img class="hero" src={sized(header.thumbnail, 1600, 667)} alt="" />{/if}
    <h1>{header.title}</h1>
    <p class="secondary"><Runs runs={header.subtitle} /></p>
    {@render description()}
    <div class="actions">
      {#if header.shuffle}<button class="pill filled" onclick={() => player.open(header.shuffle!)}><Icon path={iconShuffle} /> {t("Shuffle")}</button>{/if}
      {#if header.radio}<button class="pill filled" onclick={() => player.open(header.radio!)}><Icon path={iconMix} /> {t("Mix")}</button>{/if}
      {#if header.subscription}
        <button class={["pill", "outlined", { subscribe: !subscribed }]} aria-pressed={subscribed} onclick={() => toggleSubscribed(header.subscription!.channelId)}>
          {subscribed ? t("Subscribed") : t("Subscribe")} {header.subscription.count ?? ""}
        </button>
      {/if}
      <button class="icon-button" aria-label={t("More actions")} onclick={(event) => ui.openMenu(event, headerMenu(header, browseId))}><Icon path={iconMore} /></button>
    </div>
  </div>
{:else if header.kind === "album"}
  <div class="album">
    {#if header.strapline.length}<p class="strapline"><Runs runs={header.strapline} /></p>{/if}
    {#if header.thumbnail}<img class="cover" src={sized(header.thumbnail, 544)} alt="" />{/if}
    <h1>{header.title}</h1>
    {#if header.owner}
      <p class="owner">{#if header.owner.photo}<img src={header.owner.photo} alt="" />{/if}<Runs runs={[{ text: header.owner.name, browseId: header.owner.browseId ?? undefined }]} /></p>
    {/if}
    <p class="secondary"><Runs runs={header.subtitle} /><br /><Runs runs={header.secondSubtitle} /></p>
    {@render description()}
    <div class={["actions", { many: header.editable }]}>
      {#if header.editable}
        <button class="round" title={t("Edit")} aria-label={t("Edit playlist")}
          onclick={() => (ui.dialog = { kind: "edit", title: header.title, description: header.description ?? "", ...header.editable! })}><Icon path={iconEdit} /></button>
      {:else if header.library}
        <button class="round" title={saved ? t("Remove from library") : t("Save to library")} aria-label={t("Save to library")} aria-pressed={saved}
          onclick={(event) => { pop(event); toggleSaved(header.library!.playlistId); }}><Icon path={saved ? iconBookmark : iconBookmarkOutline} /></button>
      {/if}
      {#if header.editable && header.shuffle}
        <button class="round" title={t("Shuffle")} aria-label={t("Shuffle")} onclick={() => player.open(header.shuffle!)}><Icon path={iconShuffle} /></button>
      {/if}
      {#if header.play}<button class="round big" title={t("Play")} aria-label={t("Play")} onclick={() => player.open(header.play!)}><Icon path={iconPlay} size={28} /></button>{/if}
      {#if header.editable}
        <button class="round" title={t("Share")} aria-label={t("Share")} onclick={() => library.share({ link: { browseId, params: null } })}><Icon path={iconShare} /></button>
      {/if}
      <button class="round" title={t("More actions")} aria-label={t("More actions")} onclick={(event) => ui.openMenu(event, headerMenu(header, browseId))}><Icon path={iconMore} /></button>
    </div>
  </div>
{:else}
  <h1 class="plain">{header.title}</h1>
{/if}

<style>
  h1 { font-size: 28px; font-weight: 700; line-height: 1.35; }
  .plain { margin-bottom: 32px; font-size: 34px; }
  .secondary { color: var(--text-2); }
  .description { display: -webkit-box; overflow: hidden; line-height: 20px; white-space: pre-line; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; user-select: text; }
  .description.expanded { display: block; }
  .more { margin-top: 8px; font-weight: 500; }
  .actions { display: flex; align-items: center; gap: 8px; }

  .artist { display: flex; flex-direction: column; align-items: flex-start; justify-content: flex-end; min-height: 359px; padding-bottom: 8px; margin-bottom: 64px; }
  .hero { position: absolute; z-index: -1; inset: 0 0 auto; width: 100%; height: 423px; object-position: top; mask-image: linear-gradient(#000, transparent); opacity: 0.9; }
  /* Tasarım temalarında görsel üst çubuğun altından geçmez; üst kenarı da zemine karışır. */
  :global([data-design]) .hero { mask-image: linear-gradient(transparent, #000 30%, transparent); }
  .artist .secondary { margin: 4px 0 16px; }
  .artist .description { max-width: 660px; }
  .artist .actions { margin-top: 20px; }
  .subscribe { color: rgb(255 85 119); }
  .artist .pill { min-width: 136px; }

  .album { display: flex; flex-direction: column; align-items: center; width: 261px; text-align: center; }
  .strapline { margin: 8px 0 16px; }
  .cover { width: 245px; height: 245px; border-radius: 12px; }
  .album h1 { display: -webkit-box; margin-top: 16px; overflow: hidden; line-height: 1.2; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .album .secondary, .album .description { color: var(--text-2); font-size: 16px; line-height: 19.2px; }
  .album .secondary { margin-top: 12px; }
  .album .description { margin-top: 8px; }
  .owner { display: flex; align-items: center; gap: 8px; margin-top: 12px; font-size: 12px; }
  .owner img { width: 24px; height: 24px; border-radius: 50%; }
  .album .actions { gap: 32px; margin: 16px 0 24px; }
  .album .actions.many { gap: 16px; }
  .round { display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; background: var(--chip); }
  .round:hover { background: var(--hover-strong); }
  .round.big { width: 64px; height: 64px; background: var(--button); color: var(--button-text); }
  .round.big:hover { transform: scale(1.04); }
</style>
