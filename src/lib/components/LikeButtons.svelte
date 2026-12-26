<script lang="ts">
  import { mdiThumbDown, mdiThumbDownOutline, mdiThumbUp, mdiThumbUpOutline } from "@mdi/js";
  import type { LikeStatus } from "../api";
  import { library } from "../state/library.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "../i18n";

  let { videoId, like }: { videoId: string; like: LikeStatus | null } = $props();
  const status = $derived(library.likeOf(videoId, like));
</script>

<button class="icon-button" title={t("Dislike")} aria-label={t("Dislike")} aria-pressed={status === "DISLIKE"}
  onclick={() => library.toggleLike(videoId, like, "DISLIKE")}>
  <Icon path={status === "DISLIKE" ? mdiThumbDown : mdiThumbDownOutline} />
</button>
<button class="icon-button" title={t("Like")} aria-label={t("Like")} aria-pressed={status === "LIKE"}
  onclick={() => library.toggleLike(videoId, like, "LIKE")}>
  <Icon path={status === "LIKE" ? mdiThumbUp : mdiThumbUpOutline} />
</button>
