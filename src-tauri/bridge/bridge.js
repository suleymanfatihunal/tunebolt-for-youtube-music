// Motor penceresinde, resmi music.youtube.com sayfasında çalışır.
// Yalnızca sayfanın kendi oynatıcısını kullanır; reklamlara, DRM'e ve oturuma dokunmaz.
(() => {
  "use strict";
  if (window.top !== window || location.origin !== "https://music.youtube.com" || window.__ytmBridge) return;

  const HEARTBEAT_MS = 1000;
  const STARTUP_HEARTBEAT_MS = 100;
  // Hiçbir şey çalmıyorken ve yeni komut yokken işlemciyi uyandırmamak için seyrekleşir.
  const IDLE_HEARTBEAT_MS = 5000;
  const BUSY_AFTER_COMMAND_MS = 10000;
  const READ_ENDPOINTS = new Set([
    "browse",
    "guide",
    "search",
    "next",
    "music/get_search_suggestions",
    "account/account_menu",
    "playlist/get_add_to_playlist",
  ]);
  // Hesabı değiştiren istekler; yalnızca oturum açıkken ve kullanıcının isteğiyle gönderilir.
  const WRITE_ENDPOINTS = new Set([
    "like/like",
    "like/dislike",
    "like/removelike",
    "subscription/subscribe",
    "subscription/unsubscribe",
    "playlist/create",
    "playlist/delete",
    "browse/edit_playlist",
  ]);
  const report = (payload) =>
    window.__TAURI_INTERNALS__
      ?.invoke("engine_report", { report: payload })
      .catch(() => {});

  const app = () => document.querySelector("ytmusic-app");
  const player = () => document.querySelector("#movie_player");
  const video = () => document.querySelector("video");
  const siteState = () => document.querySelector("ytmusic-player-queue")?.getState?.();
  const isAdPlaying = () => siteState()?.player?.adPlaying === true;
  const isReady = () => typeof player()?.playVideo === "function" && !!siteState();

  const isContentReady = () => typeof app()?.networkManager?.fetch === "function";
  const isLoggedIn = () => window.ytcfg?.get?.("LOGGED_IN") === true;

  // Uygulamadan verilen oylar sitenin düğmesine yansımaz; bu oturumda onlar esas alınır.
  const givenLikes = new Map();
  function likeOf(videoId) {
    if (!videoId) return null;
    if (givenLikes.has(videoId)) return givenLikes.get(videoId);
    const button = document.querySelector("ytmusic-player-bar ytmusic-like-button-renderer")?.data;
    return button?.target?.videoId === videoId ? (button.likeStatus ?? null) : null;
  }

  // Klip, ilk karesi çalana kadar yerini kapağa bırakır. İleri sarınca kapağa dönülmez.
  // Sürüm değişirken öğede bir süre eski klibin karesi kalır; o sırada duraklamış görünür.
  let staged = false;
  let picturedId = null;
  function hasPicture(videoId) {
    const media = video();
    const isPlaying = !!media?.videoWidth && !media.paused && media.currentTime > 0 && player().getDuration() > 0;
    if (isPlaying && media.readyState >= HTMLMediaElement.HAVE_CURRENT_DATA) picturedId = videoId;
    return picturedId === videoId;
  }
  // Şarkıda kapak, klipte ve reklamda video alanı görünür; hangisi olduğuna site karar verir.
  function isVideoShown() {
    const area = document.querySelector("ytmusic-player #song-video");
    const videoId = player()?.getVideoData?.()?.video_id;
    if (!staged || !area || !videoId || getComputedStyle(area).display === "none") return false;
    // Reklamın düğmeleri görüntüyü beklemez.
    return isAdPlaying() || hasPicture(videoId);
  }
  const versionSwitch = () => document.querySelector("ytmusic-av-toggle:not([toggle-disabled])");

  // Site sıradaki şarkıyı aynı ses akışına ekleyebiliyor: öğenin konumu o zaman şarkı değişince sıfırlanmaz.
  // Şarkının kendi konumunu oynatıcı bilir; reklamınki ise öğededir.
  function timing() {
    if (isAdPlaying()) return { position: video()?.currentTime, duration: video()?.duration };
    return { position: player()?.getCurrentTime?.(), duration: player()?.getDuration?.() };
  }

  function snapshot() {
    const media = video();
    const { position, duration } = timing();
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
      adPlaying: isAdPlaying(),
      position: finite(position),
      duration: finite(duration),
      muted: player()?.isMuted?.() === true,
      volume: Math.round(finite(player()?.getVolume?.())),
      ready: isReady(),
      contentReady: isContentReady(),
      loggedIn: isLoggedIn(),
      like: likeOf(data?.video_id),
      videoShown: isVideoShown(),
      canSwitch: !!versionSwitch(),
      videoMode: document.querySelector("ytmusic-player")?.getAttribute("playback-mode") === "OMV_PREFERRED",
    };
  }

  const send = () => {
    report({ snapshot: snapshot() });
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
  const PENDING_CHECK_MS = 100;
  const NUDGE_LOADED_AFTER_MS = 100;
  const NUDGE_LOADED_AGAIN_MS = 500;
  const NUDGE_AFTER_MS = 2000;
  const RETRY_AFTER_MS = 3000;
  const GIVE_UP_AFTER_MS = 15000;
  const STARTED_AFTER_MS = 1000;
  const WAITING_STATES = new Set([-1, 2, 5]); // başlamadı, duraklatıldı, sıraya alındı
  let pending = null;

  // Geç başlayan şarkıda sürenin nerede geçtiği görülsün diye tutulur. Adresler değil, yalnızca süreler yazılır.
  const NETWORK_KEPT = 50;
  const NETWORK_WAIT_MS = 1500;
  const network = [];
  new PerformanceObserver((list) => {
    for (const { name, startTime, responseStart, responseEnd } of list.getEntries()) {
      const kind = name.includes("/youtubei/v1/player?") ? "bilgi" : name.includes(".googlevideo.com/") ? "ses" : null;
      if (kind) network.push({ kind, start: startTime, reply: responseStart || responseEnd });
    }
    network.splice(0, network.length - NETWORK_KEPT);
  }).observe({ type: "resource", buffered: true });
  function describeStart(since) {
    const from = since - performance.timeOrigin;
    const info = network.find(({ kind, start }) => kind === "bilgi" && start >= from);
    const audio = network.find(({ kind, start }) => kind === "ses" && start >= (info?.reply ?? from));
    const span = (entry) => (entry ? `${Math.round(entry.start - from)}-${Math.round(entry.reply - from)}` : "?");
    return `bilgi ${span(info)}, ses ${span(audio)}`;
  }

  const loadedId = () => player()?.getVideoData?.()?.video_id || null;
  function expectPlayback(target = null, resuming = false) {
    stopWaiting();
    pending = { since: Date.now(), nudgedAt: 0, before: loadedId(), target, resuming, retried: false };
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
    if (!isReady() || isAdPlaying()) return;
    const { target, before, since } = pending;
    const state = player().getPlayerState();
    // İstenen şarkı çalmaya başladıysa izleme biter; yoksa kullanıcının sonraki duraklatması geri alınır.
    const arrived = pending.resuming || loadedId() !== before || player().getCurrentTime() * 1000 < waited;
    pending.playingSince = state === 1 && arrived ? (pending.playingSince ?? Date.now()) : null;
    if (state === 1 && loadedId() !== before && !pending.started) {
      pending.started = true;
      // Ağ kayıtları istek bitince gelir.
      setTimeout(
        () => report({ snapshot: snapshot(), notice: `şarkı ${waited} ms içinde başladı (${describeStart(since)})` }),
        NETWORK_WAIT_MS,
      );
    }
    if (pending.playingSince && Date.now() - pending.playingSince >= STARTED_AFTER_MS) return stopWaiting();
    // Site istenen şarkıdan önce başkasını (klibini) yüklemiş olabilir; o hemen başlatılmaz.
    const awaited = !target?.videoId || loadedId() === target.videoId;
    const loaded = awaited && state === -1 && video()?.readyState >= HTMLMediaElement.HAVE_FUTURE_DATA;
    if (waited < (loaded ? NUDGE_LOADED_AFTER_MS : NUDGE_AFTER_MS)) return;
    const missed = !!target?.videoId && loadedId() === before && before !== target.videoId;
    const detail = `durum ${state}, hazırlık ${video()?.readyState}, ${waited} ms`;
    if (missed) {
      if (waited < RETRY_AFTER_MS || pending.retried) return;
      pending.retried = true;
      navigate(target);
      report({ snapshot: snapshot(), notice: `şarkı açılmadı, yeniden istendi (${detail})` });
    } else if (WAITING_STATES.has(state) && Date.now() - pending.nudgedAt > (loaded ? NUDGE_LOADED_AGAIN_MS : NUDGE_AFTER_MS)) {
      pending.nudgedAt = Date.now();
      player().playVideo();
      report({ snapshot: snapshot(), notice: `çalma başlamadı, yeniden istendi (${detail})` });
    }
  }

  // Sitenin kendi gezinme olayı; kuyruk ve otomatik oynatma böylece sitede kalır.
  function navigate(target) {
    const endpoint = target.videoId ? { watchEndpoint: target } : { watchPlaylistEndpoint: target };
    app().dispatchEvent(new CustomEvent("yt-navigate", { bubbles: true, composed: true, detail: { endpoint } }));
  }

  // Site ilk sayfasını kurarken açılan şarkı çalıyor ama kuyruğu boş kalıyor; önce sayfanın oturması beklenir.
  const SETTLE_CHECK_MS = 50;
  const SETTLE_LIMIT_MS = 8000;
  const startedAt = performance.now();
  let deferredOpen;
  // Site açılışta son oturumun kuyruğunu da getirir. O gelmeden açılan şarkının kuyruğuna eski kuyruk da eklenir.
  const isRestoringQueue = ({ watchNextType, items }) =>
    watchNextType === "WATCH_NEXT_TYPE_GET_QUEUE" && !items.length;
  const isSettled = () => {
    if (performance.now() - startedAt > SETTLE_LIMIT_MS) return true;
    const queue = siteState()?.queue;
    return !!queue && !isRestoringQueue(queue) && !!document.querySelector("ytmusic-section-list-renderer #contents > *");
  };

  function open(target) {
    clearTimeout(deferredOpen);
    if (!isSettled()) {
      deferredOpen = setTimeout(open, SETTLE_CHECK_MS, target);
      return;
    }
    expectPlayback(target);
    navigate(target);
  }

  const dispatch = (type, payload) => document.querySelector("ytmusic-player-queue").dispatch({ type, payload });
  function queuePosition(index, videoId) {
    const { items, automixItems } = siteState().queue;
    const ids = [...items, ...automixItems].map((entry) => queueItem(entry).videoId);
    const position = !videoId || ids[index] === videoId ? index : ids.indexOf(videoId);
    if (position < 0) throw new Error("şarkı artık kuyrukta değil");
    return position;
  }
  // Yalnızca asıl kuyruk düzenlenebilir; otomatik oynatma listesini site yönetir.
  function editablePosition(index, videoId) {
    const position = queuePosition(index, videoId);
    if (position >= siteState().queue.items.length) throw new Error("otomatik oynatma şarkısı düzenlenemez");
    return position;
  }

  async function addToQueue({ videoId, playlistId, next }) {
    const body = videoId ? { videoIds: [videoId] } : { playlistId };
    const { queueDatas } = await app().networkManager.fetch("music/get_queue", body);
    const items = queueDatas?.map((data) => data.content).filter(Boolean) ?? [];
    if (!items.length) throw new Error("eklenecek şarkı bulunamadı");
    const queue = siteState().queue;
    const { selected } = selectedIndex(queue, loadedId());
    const index = next && selected !== null ? Math.min(selected + 1, queue.items.length) : queue.items.length;
    dispatch("ADD_ITEMS", {
      nextQueueItemId: queue.nextQueueItemId,
      index,
      items,
      shuffleEnabled: false,
      shouldAssignIds: true,
    });
    send();
  }

  // Sayfada baştan beri yalnızca sitenin oynatıcısı çizilir: arayüz onu beklemeden gösterebilir,
  // görünmeyen sayfa da işlemciyi yormaz. Reklamın kendi düğmeleri olduğu gibi kalır.
  const STAGE = "data-ytm-stage";
  const stageStyle = new CSSStyleSheet();
  stageStyle.replaceSync(`
    html[${STAGE}], html[${STAGE}] body { overflow: hidden !important; background: #000 !important; }
    html[${STAGE}] body * { visibility: hidden !important; }
    /* Çizilmeyen bölümlerin stili de hesaplanmaz; boyut değişince site bir saniyeye yakın takılıyordu.
       Kuyruk satırları görünmeden de oluşur ve düğmeleri çalışır. */
    html[${STAGE}] body > :not(ytmusic-app, svg), html[${STAGE}] ytmusic-app > :not(ytmusic-app-layout),
    html[${STAGE}] ytmusic-app-layout > :not(ytmusic-player-page), html[${STAGE}] ytmusic-player-page .side-panel {
      display: none !important;
    }
    html[${STAGE}] ytmusic-player-page {
      inset: 0 !important; width: 100vw !important; height: 100vh !important; margin: 0 !important; padding: 0 !important;
      transform: none !important; will-change: auto !important; animation: none !important; z-index: 2147483647 !important;
    }
    html[${STAGE}] ytmusic-player#player {
      position: fixed !important; inset: 0 !important; width: 100vw !important; height: 100vh !important;
      max-width: none !important; max-height: none !important; margin: 0 !important; border-radius: 0 !important;
      transform: none !important; animation: none !important; visibility: visible !important; background: #000 !important;
    }
    html[${STAGE}] #song-video.ytmusic-player { height: 100% !important; padding: 0 !important; }
    html[${STAGE}] #song-video.ytmusic-player, html[${STAGE}] #song-video.ytmusic-player * { visibility: inherit !important; }
    html[${STAGE}] .song-media-controls { display: none !important; }
    /* Site oynatıcının iç ölçüsünü geç güncelliyor; görüntü yeni alana hemen yerleşir. */
    html[${STAGE}] #movie_player, html[${STAGE}] #movie_player .html5-video-container {
      position: absolute !important; inset: 0 !important; width: 100% !important; height: 100% !important;
    }
    html[${STAGE}] #movie_player video {
      inset: 0 !important; width: 100% !important; height: 100% !important; object-fit: contain !important;
    }
  `);
  function stage() {
    if (!document.adoptedStyleSheets.includes(stageStyle)) document.adoptedStyleSheets.push(stageStyle);
    document.documentElement.toggleAttribute(STAGE, true);
    // İkinci karede yeni görünüm çizilmiştir.
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        staged = true;
        send();
      }),
    );
  }

  // Site, çalarken sayfadan ayrılınca "siteden ayrılınsın mı?" diye sorar; önce duraklatılır.
  const LEAVE_CHECK_MS = 50;
  const LEAVE_CHECKS = 20;
  async function leave(url) {
    clearTimeout(deferredOpen);
    stopWaiting();
    player()?.pauseVideo?.();
    for (let i = 0; i < LEAVE_CHECKS && player()?.getPlayerState?.() === 1; i++) {
      await new Promise((resolve) => setTimeout(resolve, LEAVE_CHECK_MS));
    }
    location.assign(url);
  }

  const commands = {
    setVideoMode: ({ video }) => {
      const button = versionSwitch()?.querySelector(video ? ".video-button" : ".song-button");
      if (!button) throw new Error("bu şarkının diğer sürümü yok");
      if (player().getPlayerState() === 1) expectPlayback();
      button.click();
    },
    addToQueue,
    removeFromQueue: ({ index, videoId }) => dispatch("REMOVE_ITEM", editablePosition(index, videoId)),
    moveInQueue: ({ index, to, videoId }) => {
      const last = siteState().queue.items.length - 1;
      dispatch("MOVE_ITEM", { fromIndex: editablePosition(index, videoId), toIndex: Math.min(to, last) });
    },
    play: () => {
      expectPlayback(null, true);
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
      const row = queuePosition(index, videoId);
      expectPlayback();
      click(queueRows()[row]?.querySelector("ytmusic-play-button-renderer"));
    },
    open: ({ videoId, playlistId, params, videoType }) => {
      // Site şarkıyı mı klibi mi çalacağına bu bilgiyle karar verir; yoksa önce klibi yükler.
      const watchEndpointMusicSupportedConfigs = videoId &&
        videoType && { watchEndpointMusicConfig: { musicVideoType: videoType } };
      const target = Object.fromEntries(
        Object.entries({ videoId, playlistId, params, watchEndpointMusicSupportedConfigs }).filter(([, value]) => value),
      );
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
    if (document.body && !document.documentElement.hasAttribute(STAGE)) stage();
    send();
    const media = video();
    const idle = isReady() && (!media || media.paused) && Date.now() > busyUntil;
    schedule(!isReady() ? STARTUP_HEARTBEAT_MS : idle ? IDLE_HEARTBEAT_MS : HEARTBEAT_MS);
  }

  // Sitede klibin üstünü kaplayan katman burada yok. O olmayınca tıklamaya hem site hem oynatıcısı yanıt veriyor
  // ve klip durup yeniden başlıyordu; tıklama yalnızca burada işlenir. Reklama yapılan tıklama reklamındır.
  const CLIP = "#movie_player, #movie_player .html5-video-container, #movie_player video";
  const PLAYING_STATES = new Set([1, 3]); // çalıyor, yükleniyor
  function onClipClick(event) {
    if (!event.isTrusted || event.button !== 0 || !isReady() || isAdPlaying() || !event.target.matches?.(CLIP)) return;
    event.stopImmediatePropagation();
    window.__ytmBridge.run({ kind: PLAYING_STATES.has(player().getPlayerState()) ? "pause" : "play" });
  }
  window.addEventListener("click", onClipClick, true);

  // "Sırala" seçeneklerinin ne isteyeceği içerikte değil, sitenin ayrı güncelleme listesinde gelir.
  function reloadTokens(updates) {
    const mutations = updates?.entityBatchUpdate?.mutations ?? [];
    return Object.fromEntries(
      mutations.flatMap(({ entityKey, payload }) => {
        const reload = payload?.commandEntity?.command?.browseSectionListReloadEndpoint?.continuation;
        const token = reload?.reloadContinuationData?.continuation;
        return token ? [[entityKey, token]] : [];
      }),
    );
  }

  Object.defineProperty(window, "__ytmBridge", {
    value: Object.freeze({
      run(command) {
        const fail = (error) =>
          report({ snapshot: snapshot(), error: `${command.kind}: ${error?.message ?? error?.status ?? "bilinmeyen hata"}` });
        try {
          busyUntil = Date.now() + BUSY_AFTER_COMMAND_MS;
          commands[command.kind]?.(command)?.catch?.(fail);
          schedule(HEARTBEAT_MS);
          setTimeout(send, 50);
        } catch (error) {
          fail(error);
        }
      },
      signIn() {
        const url = window.ytcfg?.get?.("SIGNIN_URL") ?? "";
        if (url.startsWith("https://accounts.google.com/")) leave(url);
        else report({ snapshot: snapshot(), error: "oturum açma adresi bulunamadı" });
      },
      signOut: () => leave("/logout"),
      rememberLike(videoId, status) {
        givenLikes.set(videoId, status);
        send();
      },
      // Oturumu sayfanın kendi ağ katmanı ekler.
      async request({ id, endpoint, body }) {
        const respond = (reply) =>
          window.__TAURI_INTERNALS__?.invoke("engine_response", { id, ...reply }).catch(() => {});
        try {
          const allowed = READ_ENDPOINTS.has(endpoint) || (WRITE_ENDPOINTS.has(endpoint) && isLoggedIn());
          if (!allowed) throw new Error("izin verilmeyen uç nokta");
          const { responseContext, frameworkUpdates, ...content } = await app().networkManager.fetch(endpoint, body);
          respond({ body: { ...content, reloads: reloadTokens(frameworkUpdates) } });
        } catch (error) {
          respond({ error: String(error?.message ?? error?.status ?? "bilinmeyen hata") });
        }
      },
    }),
  });

  // Ses çubuğu sürüklenirken saniyede onlarca olay gelir; kısa aralıktakiler tek bildirimde toplanır.
  const COALESCE_MS = 40;
  let soon = null;
  function sendSoon() {
    soon ??= setTimeout(() => {
      soon = null;
      send();
    }, COALESCE_MS);
  }

  // Medya olayları kabarcıklanmaz; yakalama aşamasında dinlenir, böylece video öğesi değişse de çalışır.
  for (const type of ["play", "pause", "ended", "seeked", "volumechange", "loadedmetadata"]) {
    document.addEventListener(type, sendSoon, true);
  }
  // Çalma medya tuşu gibi başka bir yoldan başlarsa sık bildirime hemen dönülür.
  document.addEventListener("play", () => schedule(HEARTBEAT_MS), true);
  document.addEventListener("canplay", ensurePlayback, true);
  document.addEventListener("playing", ensurePlayback, true);
  schedule(STARTUP_HEARTBEAT_MS);
})();
