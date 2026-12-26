<script lang="ts">
  import { t } from "../i18n";
  let { loading = false, message = null, onRetry }: { loading?: boolean; message?: string | null; onRetry?: () => void } = $props();
</script>

<div role="status">
  {#if loading}<span class="spinner" aria-label={t("Loading")}></span>{/if}
  {#if message}<p>{message}</p>{/if}
  {#if onRetry}<button class="pill filled" onclick={onRetry}>{t("Try again")}</button>{/if}
</div>

<style>
  div { display: grid; place-items: center; gap: 16px; min-height: 160px; padding: 48px 0; color: var(--text-2); font-size: 16px; text-align: center; }
  .spinner { width: 40px; height: 40px; border: 4px solid var(--outline); border-top-color: var(--text); border-radius: 50%; animation: spin 0.9s linear infinite, late 0.2s 0.15s backwards; }
  /* Hemen gelen yanıtlarda gösterge yanıp sönmesin. */
  @keyframes late { from { opacity: 0; } }
  @keyframes spin { to { transform: rotate(1turn); } }
</style>
