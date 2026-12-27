<script lang="ts">
  import { iconThumbDown, iconThumbDownOutline, iconThumbUp, iconThumbUpOutline } from "../icons";
  import type { LikeStatus } from "../api";
  import { tilt } from "../motion";
  import { library } from "../state/library.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "../i18n";

  let { videoId, like }: { videoId: string; like: LikeStatus | null } = $props();
  const status = $derived(library.likeOf(videoId, like));
</script>

<button class="icon-button" title={t("Dislike")} aria-label={t("Dislike")} aria-pressed={status === "DISLIKE"}
  onclick={(event) => { tilt(event); library.toggleLike(videoId, like, "DISLIKE"); }}>
  <Icon path={status === "DISLIKE" ? iconThumbDown : iconThumbDownOutline} />
</button>
<button class="icon-button" title={t("Like")} aria-label={t("Like")} aria-pressed={status === "LIKE"}
  onclick={(event) => { tilt(event); library.toggleLike(videoId, like, "LIKE"); }}>
  <Icon path={status === "LIKE" ? iconThumbUp : iconThumbUpOutline} />
</button>
