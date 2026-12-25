// Motor penceresinde, resmi music.youtube.com sayfasında çalışır.
// Yalnızca sayfanın kendi oynatıcısını kullanır; reklamlara, DRM'e ve oturuma dokunmaz.
(() => {
  "use strict";
  if (window.top !== window || location.origin !== "https://music.youtube.com" || window.__ytmBridge) return;

  const HEARTBEAT_MS = 1000;
  const READ_ENDPOINTS = new Set(["browse", "search", "music/get_search_suggestions"]);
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
      volume: Math.round(finite(player()?.getVolume?.())),
      loggedIn: window.ytcfg?.get?.("LOGGED_IN") === true,
    };
  }

  const send = () => report({ ready: isReady(), snapshot: snapshot() });

  const commands = {
    play: () => player().playVideo(),
    pause: () => player().pauseVideo(),
    next: () => document.querySelector("ytmusic-player-bar .next-button")?.click(),
    previous: () => document.querySelector("ytmusic-player-bar .previous-button")?.click(),
    seek: ({ seconds }) => player().seekTo(seconds, true),
    setVolume: ({ volume }) => player().setVolume(volume),
    // Sitenin kendi gezinme olayı; kuyruk ve otomatik oynatma böylece sitede kalır.
    open: ({ videoId }) =>
      app().dispatchEvent(
        new CustomEvent("yt-navigate", { bubbles: true, composed: true, detail: { endpoint: { watchEndpoint: { videoId } } } }),
      ),
  };

  Object.defineProperty(window, "__ytmBridge", {
    value: Object.freeze({
      run(command) {
        try {
          commands[command.kind]?.(command);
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
