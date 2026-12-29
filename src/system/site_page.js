// YouTube Music'in kendi sayfasında çalışır; sayfanın oynatıcısına çal, dur, sar der ve olanı bildirir.
// Reklama, yaş sorusuna ve hesaba dokunmaz: kimin neyi dinleyebileceğine site karar verir.
(function (opening) {
  "use strict";
  if (window.top !== window || window.tunebolt) return;
  const song = new URLSearchParams(location.search).get("v");
  if (song !== opening.video) return;

  const STEP_MS = 200;
  // Site kendi başlatmazsa bu kadar sonra ve bu aralıkla yeniden istenir.
  const NUDGE_AFTER_MS = 1500;
  const NUDGE_EVERY_MS = 700;
  // Site bir uyarıyı kendisi çözebilir; hemen vazgeçilmez.
  const SETTLE_MS = 1200;
  const GIVE_UP_MS = 25000;
  const CLOSE_TO_END = 0.35;
  const [UNSTARTED, OVER, PLAYING, PAUSED, WAITING, CUED] = [-1, 0, 1, 2, 3, 5];

  let state = opening.state;
  let sought = state.seek[1] > 0 ? null : state.seek[0];
  let begun = null; // duyulan kaydın kimliği
  let over = false;
  let asked = false;
  let resent = false;
  let badSince = 0;
  let nudged = 0;
  let told = "";
  const born = Date.now();

  const say = (word) => window.chrome.webview.postMessage(JSON.stringify({ token: opening.token, ...word }));
  const player = () => document.querySelector("#movie_player");
  const media = () => document.querySelector("video");
  const inAd = () => document.querySelector("ytmusic-player-queue")?.getState?.()?.player?.adPlaying === true;
  const finite = (value) => (Number.isFinite(value) ? value : 0);

  // Sayfa sesi açık başlatır; ilk andan itibaren uygulamanın düzeyi geçerli olsun.
  document.addEventListener(
    "play",
    (event) => {
      dress(event.target);
      if (!state.play) event.target.pause();
    },
    true,
  );
  function dress(element) {
    if (!(element instanceof HTMLMediaElement)) return;
    if (!begun) element.volume = Math.min(element.volume, state.volume);
    const speed = inAd() ? 1 : state.speed;
    if (element.playbackRate !== speed) element.playbackRate = speed;
    element.preservesPitch = state.keepPitch;
  }

  function end(word) {
    over = true;
    clearInterval(timer);
    player()?.pauseVideo?.();
    media()?.pause();
    say(word);
  }

  // Aynı oturumda bir kez onaylanan uyarı yeniden sorulmaz; site de böyle yapar.
  function resend() {
    const watchEndpoint = { videoId: song, racyCheckOk: true, contentCheckOk: true };
    const detail = { endpoint: { watchEndpoint } };
    document
      .querySelector("ytmusic-app")
      ?.dispatchEvent(new CustomEvent("yt-navigate", { bubbles: true, composed: true, detail }));
  }

  // Site şarkıyı vermediyse nedeni; `asks`, sayfada kullanıcının yanıtlayacağı bir soru olduğunu söyler.
  function refusal(page) {
    const answer = page.getPlayerResponse?.()?.playabilityStatus;
    if (!answer?.status || answer.status === "OK") return null;
    const error = answer.errorScreen?.playerErrorMessageRenderer;
    const text = (value) => value?.simpleText ?? value?.runs?.map((run) => run.text).join("") ?? "";
    const reason = answer.reason || text(error?.reason);
    return { status: answer.status, reason, asks: !!error?.proceedButton && answer.status !== "LOGIN_REQUIRED" };
  }

  function refused(answer, now) {
    if (answer.asks && opening.confirmed && !resent) {
      resent = true;
      return resend();
    }
    badSince ||= now;
    if (now - badSince < SETTLE_MS) return;
    if (!answer.asks) return end({ kind: "refused", status: answer.status, reason: answer.reason });
    if (!asked) {
      asked = true;
      say({ kind: "asks" });
    }
  }

  function step() {
    if (over) return;
    const page = player();
    const now = Date.now();
    if (typeof page?.getPlayerState !== "function") {
      if (now - born > GIVE_UP_MS) end({ kind: "refused", status: "LATE", reason: "" });
      return;
    }
    const answer = begun ? null : refusal(page);
    if (answer) return refused(answer, now);
    badSince = 0;

    const current = page.getVideoData?.()?.video_id;
    const mode = page.getPlayerState();
    const ad = inAd();
    const [at, of] = [finite(page.getCurrentTime()), finite(page.getDuration())];
    if (begun && !ad && current && current !== begun) return end({ kind: "ended" });
    if (begun && !ad && (mode === OVER || (mode === PLAYING && of > 0 && at >= of - CLOSE_TO_END))) {
      return end({ kind: "ended" });
    }

    const volume = state.volume > 0 ? Math.max(1, Math.round(state.volume * 100)) : 0;
    if (volume > 0 && page.isMuted?.()) page.unMute();
    if (Math.round(finite(page.getVolume?.())) !== volume) page.setVolume(volume);
    if (media()) dress(media());

    if (!ad && of > 0 && state.seek[0] !== sought) {
      sought = state.seek[0];
      page.seekTo(state.seek[1], true);
    }
    if (state.play && [UNSTARTED, PAUSED, CUED].includes(mode)) {
      const wait = begun || media()?.readyState >= HTMLMediaElement.HAVE_FUTURE_DATA ? 0 : NUDGE_AFTER_MS;
      if (now - born > wait && now - nudged > NUDGE_EVERY_MS) {
        nudged = now;
        page.playVideo();
      }
    } else if (!state.play && mode === PLAYING) {
      page.pauseVideo();
    }

    if (!begun && !ad && mode === PLAYING && at > 0) {
      begun = current || song;
      say({ kind: "started", of });
    }
    if (!begun && !ad && !asked && state.play && now - born > GIVE_UP_MS) {
      return end({ kind: "refused", status: "LATE", reason: "" });
    }
    const word = { kind: "place", at, of, ad, moving: mode === PLAYING && at > 0, waiting: mode === WAITING };
    const text = JSON.stringify(word);
    if (text !== told) {
      told = text;
      say(word);
    }
  }

  window.tunebolt = (token, next) => {
    if (token !== opening.token) return;
    state = next;
    step();
  };
  // Görünmeyen sayfada zamanlayıcı seyrekleşir; ses ilerledikçe gelen olay seyrekleşmez.
  document.addEventListener("timeupdate", step, true);
  const timer = setInterval(step, STEP_MS);
  say({ kind: "hello" });
})
