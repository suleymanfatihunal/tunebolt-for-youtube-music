// Motor penceresinde, resmi music.youtube.com sayfasında çalışır.
// Yalnızca sayfanın kendi oynatıcısını kullanır; reklamlara, DRM'e ve oturuma dokunmaz.
(() => {
  "use strict";
  if (window.top !== window || location.origin !== "https://music.youtube.com" || window.__ytmBridge) return;

  const HEARTBEAT_MS = 1000;
  // Hiçbir şey çalmıyorken ve yeni komut yokken işlemciyi uyandırmamak için seyrekleşir.
  const IDLE_HEARTBEAT_MS = 5000;
  const BUSY_AFTER_COMMAND_MS = 10000;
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
    const counterpart =
      entry.playlistPanelVideoWrapperRenderer?.counterpart?.[0]?.counterpartRenderer?.playlistPanelVideoRenderer;
    const thumbnails = item?.thumbnail?.thumbnails;
    return {
      videoId: item?.videoId ?? null,
      counterpartId: counterpart?.videoId ?? null,
      title: text(item?.title),
      artist: text(item?.shortBylineText),
      thumbnail: (thumbnails?.[1] ?? thumbnails?.[0])?.url ?? null,
      duration: text(item?.lengthText) || null,
    };
  }

  // Satır işareti şarkı değişince geç güncelleniyor; çalan şarkı başka sıradaysa o esas alınır.
  function selectedIndex(queue, playing) {
    const marked = queueRows().findIndex(isSelected);
    const entries = [...queue.items, ...queue.automixItems].map(queueItem);
    const isPlaying = (item) => !!playing && (item?.videoId === playing || item?.counterpartId === playing);
    if (isPlaying(entries[marked])) return { selected: marked, certain: true };
    const found = entries.findIndex(isPlaying);
    if (found >= 0) return { selected: found, certain: false };
    return { selected: marked >= 0 ? marked : null, certain: false };
  }

  // Kuyruk büyük olabilir; yalnızca değişince gönderilir. Sitenin durum nesneleri yerinde değiştirilmez.
  let lastQueue = [];
  let lastChecked = [];
  function sendQueue() {
    const queue = siteState()?.queue;
    if (!queue) return;
    // Satırları taramak pahalı; çalan satır kesinse ve hiçbir şey değişmediyse atlanır.
    const playing = player()?.getVideoData?.()?.video_id;
    const checked = [queue.items, queue.automixItems, queue.selectedItemIndex, playing, queue.repeatMode, queue.shuffleEnabled];
    if (checked.every((value, i) => value === lastChecked[i])) return;
    const { selected, certain } = selectedIndex(queue, playing);
    lastChecked = certain ? checked : [];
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

  // Pencere gizliyken site bazen şarkıyı yükleyip başlatmıyor ya da gezinme olayını kaçırıyor.
  // Kullanıcı çalma istediyse kısa bir süre izlenir ve gerekirse sitenin oynatıcısına yeniden söylenir.
  const PENDING_CHECK_MS = 250;
  const NUDGE_LOADED_AFTER_MS = 800;
  const NUDGE_AFTER_MS = 2000;
  const RETRY_AFTER_MS = 5000;
  const GIVE_UP_AFTER_MS = 15000;
  const WAITING_STATES = new Set([-1, 2, 5]); // başlamadı, duraklatıldı, sıraya alındı
  let pending = null;

  const loadedId = () => player()?.getVideoData?.()?.video_id || null;
  function expectPlayback(target = null) {
    stopWaiting();
    pending = { since: Date.now(), nudgedAt: 0, before: loadedId(), target, retried: false };
    ensurePlayback();
  }

  function stopWaiting() {
    clearTimeout(pending?.timer);
    pending = null;
  }

  function ensurePlayback() {
    if (!pending) return;
    clearTimeout(pending.timer);
    pending.timer = setTimeout(ensurePlayback, PENDING_CHECK_MS);
    const waited = Date.now() - pending.since;
    if (waited > GIVE_UP_AFTER_MS) return stopWaiting();
    // Reklam sırasında oynatıcıya dokunulmaz.
    if (!isReady() || siteState()?.player?.adPlaying) return;
    const state = player().getPlayerState();
    const loaded = state === -1 && video()?.readyState >= HTMLMediaElement.HAVE_FUTURE_DATA;
    if (waited < (loaded ? NUDGE_LOADED_AFTER_MS : NUDGE_AFTER_MS)) return;
    const { target, before } = pending;
    const missed = !!target?.videoId && loadedId() === before && before !== target.videoId;
    const detail = `durum ${state}, hazırlık ${video()?.readyState}, ${waited} ms`;
    if (missed) {
      if (waited < RETRY_AFTER_MS || pending.retried) return;
      pending.retried = true;
      navigate(target);
      report({ ready: true, snapshot: snapshot(), error: `şarkı açılmadı, yeniden istendi (${detail})` });
    } else if (WAITING_STATES.has(state) && Date.now() - pending.nudgedAt > NUDGE_AFTER_MS) {
      pending.nudgedAt = Date.now();
      player().playVideo();
      report({ ready: true, snapshot: snapshot(), error: `çalma başlamadı, yeniden istendi (${detail})` });
    }
  }

  // Sitenin kendi gezinme olayı; kuyruk ve otomatik oynatma böylece sitede kalır.
  function navigate(target) {
    const endpoint = target.videoId ? { watchEndpoint: target } : { watchPlaylistEndpoint: target };
    app().dispatchEvent(new CustomEvent("yt-navigate", { bubbles: true, composed: true, detail: { endpoint } }));
  }

  // Site ilk sayfasını kurarken açılan şarkı çalıyor ama kuyruğu boş kalıyor; önce sayfanın oturması beklenir.
  const SETTLE_CHECK_MS = 100;
  const SETTLE_LIMIT_MS = 8000;
  const startedAt = performance.now();
  let deferredOpen;
  const isSettled = () =>
    performance.now() - startedAt > SETTLE_LIMIT_MS ||
    (document.readyState === "complete" &&
      !!document.querySelector("ytmusic-section-list-renderer #contents > *") &&
      !!siteState());

  function open(target) {
    clearTimeout(deferredOpen);
    if (!isSettled()) {
      deferredOpen = setTimeout(open, SETTLE_CHECK_MS, target);
      return;
    }
    expectPlayback(target);
    navigate(target);
  }

  const commands = {
    play: () => {
      expectPlayback();
      player().playVideo();
    },
    pause: () => {
      clearTimeout(deferredOpen);
      stopWaiting();
      player().pauseVideo();
    },
    next: () => {
      expectPlayback();
      clickBar(".next-button");
    },
    previous: () => {
      expectPlayback();
      clickBar(".previous-button");
    },
    seek: ({ seconds }) => player().seekTo(seconds, true),
    setVolume: ({ volume }) => player().setVolume(volume),
    toggleMute: () => (player().isMuted() ? player().unMute() : player().mute()),
    toggleShuffle: () => clickBar(".shuffle"),
    cycleRepeat: () => clickBar(".repeat"),
    // Kuyruk, arayüz gösterdikten sonra değişmiş olabilir; seçilen şarkı kimliğiyle bulunur.
    playQueueItem: ({ index, videoId }) => {
      const { items, automixItems } = siteState().queue;
      const ids = [...items, ...automixItems].map((entry) => queueItem(entry).videoId);
      const row = !videoId || ids[index] === videoId ? index : ids.indexOf(videoId);
      if (row < 0) throw new Error("şarkı artık kuyrukta değil");
      expectPlayback();
      click(queueRows()[row]?.querySelector("ytmusic-play-button-renderer"));
    },
    open: ({ videoId, playlistId, params }) => {
      const target = Object.fromEntries(Object.entries({ videoId, playlistId, params }).filter(([, value]) => value));
      open(target);
    },
  };

  let busyUntil = 0;
  let heartbeat;
  function schedule(delay) {
    clearTimeout(heartbeat);
    heartbeat = setTimeout(beat, delay);
  }
  function beat() {
    send();
    const media = video();
    const idle = isReady() && (!media || media.paused) && Date.now() > busyUntil;
    schedule(idle ? IDLE_HEARTBEAT_MS : HEARTBEAT_MS);
  }

  Object.defineProperty(window, "__ytmBridge", {
    value: Object.freeze({
      run(command) {
        try {
          busyUntil = Date.now() + BUSY_AFTER_COMMAND_MS;
          commands[command.kind]?.(command);
          schedule(HEARTBEAT_MS);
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
  // Çalma medya tuşu gibi başka bir yoldan başlarsa sık bildirime hemen dönülür.
  document.addEventListener("play", () => schedule(HEARTBEAT_MS), true);
  schedule(HEARTBEAT_MS);
})();
