// Motor penceresinde, resmi music.youtube.com sayfasında çalışır.
// Yalnızca sayfanın kendi oynatıcısını kullanır; reklamlara, DRM'e ve oturuma dokunmaz.
(() => {
  "use strict";
  if (window.top !== window || location.origin !== "https://music.youtube.com" || window.__ytmBridge) return;

  const HEARTBEAT_MS = 1000;
  const READ_ENDPOINTS = new Set(["browse", "search", "next", "music/get_search_suggestions"]);
  const report = (payload) => window.__TAURI_INTERNALS__?.invoke("engine_report", { report: payload }).catch(() => {});

  const app = () => document.querySelector("ytmusic-app");
  const player = () => document.querySelector("#movie_player");
  const video = () => document.querySelector("video");
  const siteState = () => document.querySelector("ytmusic-player-queue")?.getState?.();
  const isReady = () => typeof player()?.playVideo === "function" && !!siteState();

  function snapshot() {
    const media = video();
    const data = player()?.getVideoData?.();
    const meta = navigator.mediaSession?.metadata;
    const artwork = meta?.artwork;
    const finite = (n) => (Number.isFinite(n) ? n : 0);
    return {
      videoId: data?.video_id || null,
      title: meta?.title || data?.title || null,
      artist: meta?.artist || data?.author || null,
      artwork: artwork?.length ? artwork[artwork.length - 1].src : null,
      playing: !!media && !media.paused && !media.ended,
      adPlaying: siteState()?.player?.adPlaying === true,
      position: finite(media?.currentTime),
      duration: finite(media?.duration),
      muted: player()?.isMuted?.() === true,
      volume: Math.round(finite(player()?.getVolume?.())),
      loggedIn: window.ytcfg?.get?.("LOGGED_IN") === true,
    };
  }

  const send = () => {
    report({ ready: isReady(), snapshot: snapshot() });
    sendQueue();
  };

  // Şarkı ve video sürümü olan parçalar, içinde iki satır bulunan bir sarmalayıcıyla gösterilir;
  // sıra numaraları şaşmasın diye yalnızca asıl sürümün satırı sayılır.
  const ROW = "ytmusic-player-queue-item";
  const queueRows = () =>
    ["#contents", "#automix-contents"].flatMap((list) =>
      [...document.querySelectorAll(`ytmusic-player-queue ${list} ${ROW}`)].filter(
        (row) => !row.closest("#counterpart-renderer"),
      ),
    );
  const isSelected = (row) =>
    row.hasAttribute("selected") ||
    !!row.closest("ytmusic-playlist-panel-video-wrapper-renderer")?.querySelector(`${ROW}[selected]`);
  const text = (value) => value?.runs?.map((run) => run.text).join("") ?? "";

  function queueItem(entry) {
    const item =
      entry.playlistPanelVideoRenderer ??
      entry.playlistPanelVideoWrapperRenderer?.primaryRenderer?.playlistPanelVideoRenderer;
    const thumbnails = item?.thumbnail?.thumbnails;
    return {
      videoId: item?.videoId ?? null,
      title: text(item?.title),
      artist: text(item?.shortBylineText),
      thumbnail: (thumbnails?.[1] ?? thumbnails?.[0])?.url ?? null,
      duration: text(item?.lengthText) || null,
    };
  }

  // Kuyruk büyük olabilir; yalnızca değişince gönderilir. Sitenin durum nesneleri yerinde değiştirilmez.
  let lastQueue = [];
  function sendQueue() {
    const queue = siteState()?.queue;
    if (!queue) return;
    const marked = queueRows().findIndex(isSelected);
    const selected = marked >= 0 && marked < queue.items.length ? marked : null;
    const current = [queue.items, queue.automixItems, selected, queue.repeatMode, queue.shuffleEnabled];
    if (current.every((value, i) => value === lastQueue[i])) return;
    lastQueue = current;
    const payload = {
      items: queue.items.map(queueItem),
      automix: queue.automixItems.map(queueItem),
      selected,
      repeat: queue.repeatMode ?? "NONE",
      shuffle: queue.shuffleEnabled === true,
    };
    window.__TAURI_INTERNALS__?.invoke("engine_queue", { queue: payload }).catch(() => {});
  }

  // Öğe yoksa hata sessizce yutulmaz, `run` tarafından bildirilir.
  function click(element) {
    if (!element) throw new Error("sayfada düğme bulunamadı");
    element.click();
  }
  const clickBar = (selector) => click(document.querySelector(`ytmusic-player-bar ${selector}`));

  const commands = {
    play: () => player().playVideo(),
    pause: () => player().pauseVideo(),
    next: () => clickBar(".next-button"),
    previous: () => clickBar(".previous-button"),
    seek: ({ seconds }) => player().seekTo(seconds, true),
    setVolume: ({ volume }) => player().setVolume(volume),
    toggleMute: () => (player().isMuted() ? player().unMute() : player().mute()),
    toggleShuffle: () => clickBar(".shuffle"),
    cycleRepeat: () => clickBar(".repeat"),
    playQueueItem: ({ index }) => click(queueRows()[index]?.querySelector("ytmusic-play-button-renderer")),
    // Sitenin kendi gezinme olayı; kuyruk ve otomatik oynatma böylece sitede kalır.
    open: ({ videoId, playlistId, params }) => {
      const target = Object.fromEntries(Object.entries({ videoId, playlistId, params }).filter(([, value]) => value));
      const endpoint = videoId ? { watchEndpoint: target } : { watchPlaylistEndpoint: target };
      app().dispatchEvent(new CustomEvent("yt-navigate", { bubbles: true, composed: true, detail: { endpoint } }));
    },
  };

  Object.defineProperty(window, "__ytmBridge", {
    value: Object.freeze({
      run(command) {
        try {
          commands[command.kind]?.(command);
          setTimeout(send, 50);
        } catch (error) {
          report({ ready: isReady(), snapshot: snapshot(), error: `${command.kind}: ${error}` });
        }
      },
      // Yalnızca okuma uç noktaları. Oturumu sayfanın kendi ağ katmanı ekler.
      async request({ id, endpoint, body }) {
        const respond = (reply) =>
          window.__TAURI_INTERNALS__?.invoke("engine_response", { id, ...reply }).catch(() => {});
        try {
          if (!READ_ENDPOINTS.has(endpoint)) throw new Error("izin verilmeyen uç nokta");
          const { responseContext, frameworkUpdates, ...content } = await app().networkManager.fetch(endpoint, body);
          respond({ body: content });
        } catch (error) {
          respond({ error: String(error?.message ?? error?.status ?? "bilinmeyen hata") });
        }
      },
    }),
  });

  // Medya olayları kabarcıklanmaz; yakalama aşamasında dinlenir, böylece video öğesi değişse de çalışır.
  for (const type of ["play", "pause", "ended", "seeked", "volumechange", "loadedmetadata"]) {
    document.addEventListener(type, send, true);
  }
  setInterval(send, HEARTBEAT_MS);
})();
