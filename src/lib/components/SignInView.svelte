<script lang="ts">
  import { iconArrowLeft } from "../icons";
  import { player } from "../state/player.svelte";
  import EngineView from "./EngineView.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "../i18n";
</script>

<svelte:window onkeydown={(event) => event.key === "Escape" && player.cancelSignIn()} />

<div class="view">
  <header>
    <button class="icon-button" aria-label={t("Cancel sign-in")} onclick={player.cancelSignIn}><Icon path={iconArrowLeft} /></button>
    <h1>{t("Sign in with Google")}</h1>
  </header>
  <div class="page"><EngineView /></div>
</div>

<style>
  .view { position: fixed; z-index: 40; inset: 0; display: flex; flex-direction: column; background: var(--bg); }
  header { display: flex; align-items: center; gap: 12px; flex: none; height: var(--nav-height); padding: 0 16px; border-bottom: 1px solid var(--divider); }
  h1 { margin: 0; font-size: 16px; font-weight: 500; }
  .page { flex: 1; min-height: 0; }
</style>
