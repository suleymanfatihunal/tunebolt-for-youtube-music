//! Hata ayıklama derlemesindeki arka plan denemeleri. Başlık gibi kişisel içerik günlüğe girmez.
//!
//! - `YTM_TEST_CONTENT`: içerik isteklerini dener.
//! - `YTM_TEST_VIDEO=<kimlik>`: şarkıyı sessizce açar, sonunda duraklatıp ses düzeyini geri verir.
//! - `YTM_TEST_PLAY_SECONDS=<saniye>`: ölçüm için, duraklatmadan önce bu kadar çalar.
//! - `YTM_TEST_MEMORY=<şarkı sayısı>`: şarkı geçişlerinin ve sayfa isteklerinin süresini yazar;
//!   `YTM_TEST_MEMORY_OFF` ile bellek düzeyi hiç düşürülmez, böylece iki durum karşılaştırılır.
//! - `YTM_TEST_DESKTOP`: ayarları, temayı ve mini pencereyi dener, sonra eski haline döndürür.
//! - `YTM_TEST_CONTROLS`: ardından oynatıcı komutlarını, parça geçişini ve arayüzü dener.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use super::EngineState;
use crate::desktop::{shortcuts, window};
use crate::error::{AppError, Result};
use crate::model::content::PlayTarget;
use crate::model::{PlayerCommand, PlayerSnapshot, Queue, RepeatMode};
use crate::settings::{self, Settings, Theme};

/// Motor hazır olunca bir kez çalışır.
pub fn run_once(app: &AppHandle, ready: bool) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if !ready || STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if std::env::var_os("YTM_TEST_CONTENT").is_some() {
            crate::ytm::self_check(&app).await;
        }
        if std::env::var_os("YTM_TEST_DESKTOP").is_some()
            && let Err(error) = desktop(&app).await
        {
            tracing::error!(%error, "masaüstü denemesi yarıda kaldı");
        }
        if let Ok(video_id) = std::env::var("YTM_TEST_VIDEO")
            && let Err(error) = play(&app, &video_id).await
        {
            tracing::error!(%error, "oynatma denemesi yarıda kaldı");
        }
    });
}

async fn desktop(app: &AppHandle) -> Result<()> {
    let before = settings::current(app);
    for theme in [Theme::Light, Theme::Auto, Theme::Dark, before.theme] {
        settings::save(app, &Settings { theme, ..before.clone() })?;
        tokio::time::sleep(Duration::from_millis(500)).await;
        log(app, "tema kaydı", settings::current(app).theme == theme);
        if let Some(ui) = app.get_webview("main") {
            ui.eval_with_callback(
                "({ light: matchMedia('(prefers-color-scheme: light)').matches, \
                 background: getComputedStyle(document.body).backgroundColor })",
                move |colors| tracing::info!(?theme, %colors, "tema denemesi"),
            )?;
        }
    }

    let active = || shortcuts::list(app).into_iter().filter(|shortcut| shortcut.active).count();
    settings::save(app, &Settings { shortcuts: true, ..before.clone() })?;
    tracing::info!(shortcuts = ?shortcuts::list(app), "kısayol ayrıntısı");
    log(app, "kısayolların açılması", active() > 0);
    settings::save(app, &Settings { shortcuts: false, ..before.clone() })?;
    log(app, "kısayolların kapanması", active() == 0);

    // Kullanıcının kendi kaydı varsa ona dokunulmaz.
    if before.autostart {
        tracing::info!("otomatik başlatma zaten açık, denenmedi");
    } else {
        settings::save(app, &Settings { autostart: true, ..before.clone() })?;
        log(app, "otomatik başlatmanın açılması", settings::current(app).autostart);
        settings::save(app, &before)?;
        log(app, "otomatik başlatmanın kapanması", !settings::current(app).autostart);
    }

    let window = app.get_window("main").ok_or(AppError::EngineUnavailable)?;
    let place = || -> Result<_> { Ok((window.inner_size()?, window.outer_position()?, window.is_always_on_top()?)) };
    let normal = place()?;
    window::set_mini(app, true)?;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mini = place()?;
    window::set_mini(app, false)?;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let restored = place()?;
    tracing::info!(?normal, ?mini, ?restored, "mini pencere ayrıntısı");
    log(app, "mini pencere", mini.0.width < normal.0.width && mini.2);
    log(app, "mini pencereden dönüş", restored == normal);
    Ok(())
}

async fn play(app: &AppHandle, video_id: &str) -> Result<()> {
    let volume = app.state::<EngineState>().snapshot().volume;
    super::send(app, &PlayerCommand::SetVolume { volume: 0 })?;
    // Arayüz de tek şarkıyı kendi radyosuyla açar.
    let playlist_id = Some(format!("RDAMVM{video_id}"));
    let target = PlayTarget {
        video_id: Some(video_id.into()),
        playlist_id,
        video_type: Some("MUSIC_VIDEO_TYPE_ATV".into()),
        ..Default::default()
    };
    super::send(app, &PlayerCommand::Open { target })?;
    let opened = wait(app, 20, |s, _| s.video_id.as_deref() == Some(video_id) && s.playing && !s.ad_playing).await;
    log(app, "şarkı açma", opened);
    if opened && std::env::var_os("YTM_TEST_CONTROLS").is_some() {
        controls(app).await?;
    }
    if let Some(tracks) = std::env::var("YTM_TEST_MEMORY").ok().and_then(|value| value.parse().ok()) {
        memory(app, tracks).await?;
    }
    if let Some(seconds) = std::env::var("YTM_TEST_PLAY_SECONDS").ok().and_then(|value| value.parse().ok()) {
        tracing::info!(seconds, "ölçüm için çalmaya devam ediliyor");
        tokio::time::sleep(Duration::from_secs(seconds)).await;
    }
    super::send(app, &PlayerCommand::Pause)?;
    log(app, "son duraklatma", wait(app, 5, |s, _| !s.playing).await);
    super::send(app, &PlayerCommand::SetVolume { volume })?;
    log(app, "ses düzeyi", wait(app, 5, |s, _| s.volume == volume).await);
    tracing::info!("denemeler bitti");
    Ok(())
}

/// Bellek düzeyi düştükten sonra kullanıcının bekleyeceği süreler.
async fn memory(app: &AppHandle, tracks: u32) -> Result<()> {
    for track in 0..tracks {
        // Düzey, şarkı oturunca düşer.
        tokio::time::sleep(Duration::from_secs(12)).await;
        let started = Instant::now();
        crate::ytm::page(app, "FEmusic_home", None).await?;
        let page_ms = started.elapsed().as_millis();
        tokio::time::sleep(Duration::from_secs(5)).await;
        let previous = app.state::<EngineState>().snapshot().video_id;
        super::send(app, &PlayerCommand::Next)?;
        let started = Instant::now();
        let next = wait(app, 15, |s, _| s.video_id != previous && s.playing && s.position > 0.0).await;
        log(app, "sonraki", next);
        tracing::info!(track, page_ms, next_ms = started.elapsed().as_millis(), "bellek denemesi");
    }
    Ok(())
}

async fn controls(app: &AppHandle) -> Result<()> {
    log(app, "kuyruk", wait(app, 10, |_, q| q.selected.is_some() && q.items.len() + q.automix.len() > 3).await);

    let queue = app.state::<EngineState>().queue();
    tracing::info!(
        items = queue.items.len(),
        automix = queue.automix.len(),
        selected = queue.selected,
        "kuyruk ayrıntısı"
    );

    let muted = app.state::<EngineState>().snapshot().muted;
    super::send(app, &PlayerCommand::ToggleMute)?;
    log(app, "sessize alma", wait(app, 5, |s, _| s.muted != muted).await);
    super::send(app, &PlayerCommand::ToggleMute)?;
    log(app, "sesi geri açma", wait(app, 5, |s, _| s.muted == muted).await);

    // Üç adım tekrar ayarını, iki adım karıştırmayı başladığı hale döndürür.
    for _ in 0..3 {
        let expected = match app.state::<EngineState>().queue().repeat {
            RepeatMode::None => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::None,
        };
        super::send(app, &PlayerCommand::CycleRepeat)?;
        log(app, "tekrar", wait(app, 5, |_, q| q.repeat == expected).await);
    }
    // Asıl kuyruk boşken site karıştırmaz; arayüzde de düğme kapalıdır.
    let shuffles = if queue.items.is_empty() { 0 } else { 2 };
    for _ in 0..shuffles {
        let shuffle = app.state::<EngineState>().queue().shuffle;
        super::send(app, &PlayerCommand::ToggleShuffle)?;
        log(app, "karıştırma", wait(app, 5, |_, q| q.shuffle != shuffle).await);
    }

    super::send(app, &PlayerCommand::Pause)?;
    log(app, "duraklatma", wait(app, 5, |s, _| !s.playing).await);
    super::send(app, &PlayerCommand::Play)?;
    log(app, "sürdürme", wait(app, 5, |s, _| s.playing).await);

    // Karıştırma, kuyruğu yeniden kurdurur; şarkı kimlikleri oturmadan sıra seçilmez.
    log(app, "kuyruğun oturması", settle(app).await);
    let queue = app.state::<EngineState>().queue();
    let current = app.state::<EngineState>().snapshot().video_id;
    let found = queue
        .items
        .iter()
        .chain(&queue.automix)
        .cloned()
        .enumerate()
        .skip(queue.selected.unwrap_or(0) + 2)
        .find(|(_, item)| item.video_id != current && item.counterpart_id != current);
    if let Some((index, item)) = found {
        let is_target = |id: &Option<String>| id.is_some() && (*id == item.video_id || *id == item.counterpart_id);
        super::send(app, &PlayerCommand::PlayQueueItem { index, video_id: item.video_id.clone() })?;
        let jumped = wait(app, 15, |s, _| is_target(&s.video_id) && s.playing).await;
        log(app, "kuyrukta atlama", jumped);
        let marked = wait(app, 5, |_, q| {
            let playing = q.selected.and_then(|at| q.items.iter().chain(&q.automix).nth(at));
            playing.is_some_and(|playing| playing.video_id == item.video_id)
        });
        log(app, "çalan satırın işaretlenmesi", marked.await);
        let state = app.state::<EngineState>();
        let (current, after) = (state.snapshot().video_id, state.queue());
        tracing::info!(
            index,
            has_counterpart = item.counterpart_id.is_some(),
            played_counterpart = current.is_some() && current == item.counterpart_id,
            before = queue.items.len(),
            after = after.items.len(),
            selected = after.selected,
            "atlama ayrıntısı"
        );
    } else {
        log(app, "kuyrukta atlama", false);
    }

    video(app).await?;

    let previous = app.state::<EngineState>().snapshot().video_id;
    super::send(app, &PlayerCommand::Next)?;
    log(app, "sonraki", wait(app, 15, |s, _| s.video_id != previous && s.playing && s.duration > 0.0).await);

    // Site sıradaki şarkıyı aynı akışa ekleyebilir; konum yine de her şarkıda sıfırdan başlamalı.
    for _ in 0..2 {
        let snapshot = app.state::<EngineState>().snapshot();
        super::send(app, &PlayerCommand::Seek { seconds: snapshot.duration - 25.0 })?;
        let advanced = wait(app, 60, |s, _| s.video_id != snapshot.video_id && s.playing && s.position > 1.0).await;
        log(app, "kendiliğinden geçiş", advanced);
        let after = app.state::<EngineState>().snapshot();
        log(app, "yeni şarkının konumu", after.position < 15.0 && after.duration > after.position);
        super::webview(app)?.eval_with_callback(
            "(() => { const media = document.querySelector('video'), player = document.querySelector('#movie_player'); \
             return { media: [media.currentTime, media.duration], player: [player.getCurrentTime(), player.getDuration()] }; })()",
            |times| tracing::info!(%times, "öğenin ve oynatıcının konumu"),
        )?;
    }

    if let Some(id) = app.state::<EngineState>().snapshot().video_id {
        let tabs = crate::ytm::track_tabs(app, &id).await?;
        tracing::info!(lyrics = tabs.lyrics.is_some(), related = tabs.related.is_some(), "şarkı sekmeleri");
        if let Some(lyrics) = tabs.lyrics {
            let found = crate::ytm::lyrics(app, &lyrics).await?.is_some();
            tracing::info!(found, "şarkı sözleri");
        }
        if let Some(related) = tabs.related {
            let shelves = crate::ytm::page(app, &related, None).await?.shelves.len();
            tracing::info!(shelves, "benzer içerik");
        }
    }

    let Some(ui) = app.get_webview("main") else { return Ok(()) };
    ui.eval_with_callback(
        "(() => { const count = (selector) => document.querySelectorAll(selector).length; \
         const images = [...document.images]; \
         return { sections: count('main section'), images: images.length, \
         loaded: images.filter((image) => image.naturalWidth > 0).length, \
         failedHosts: [...new Set(images.filter((image) => image.complete && image.src && !image.naturalWidth) \
         .map((image) => new URL(image.src).host))], \
         playerBar: count('footer'), alerts: count('[role=alert]') }; })()",
        |counts| tracing::info!(%counts, "arayüz denemesi"),
    )?;
    Ok(())
}

/// Video sürümü olan bir şarkıda klibe geçer, oynatıcıyı pencereye yerleştirir ve şarkıya döner.
async fn video(app: &AppHandle) -> Result<()> {
    let queue = app.state::<EngineState>().queue();
    let Some((index, item)) = queue.items.into_iter().enumerate().find(|(_, item)| item.counterpart_id.is_some())
    else {
        tracing::info!("kuyrukta video sürümü olan şarkı yok, geçiş denenmedi");
        return Ok(());
    };
    super::send(app, &PlayerCommand::PlayQueueItem { index, video_id: item.video_id })?;
    log(app, "geçiş düğmesi", wait(app, 15, |s, _| s.can_switch && s.playing && s.position > 1.0).await);
    let before = app.state::<EngineState>().snapshot();
    // Klibin girişi şarkıda yoktur; site konumu bu eşlemeyle kaydırır.
    super::webview(app)?.eval_with_callback(
        "(() => { const { queue } = document.querySelector('ytmusic-player-queue').getState(); \
         return queue.items.map((entry) => entry.playlistPanelVideoWrapperRenderer?.counterpart?.[0]?.segmentMap?.segment) \
         .find((segments) => segments)?.slice(0, 3) ?? null; })()",
        |segments| tracing::info!(%segments, "şarkı ile klip arasındaki kayma"),
    )?;
    let video = !before.video_mode;
    super::send(app, &PlayerCommand::SetVideoMode { video })?;
    log(app, "diğer sürüme geçiş", wait(app, 15, |s, _| s.video_mode == video && s.playing).await);
    if !video {
        super::send(app, &PlayerCommand::SetVideoMode { video: true })?;
    }
    log(app, "klip görüntüsü", wait(app, 15, |s, _| s.video_shown && s.playing && s.position > 1.0).await);
    let after = app.state::<EngineState>().snapshot();
    tracing::info!(before = before.position, after = after.position, "geçişte konum");

    // Oynatıcı sayfası kapalıyken arayüz klibi sağ alttaki küçük oynatıcıda gösterir.
    let placed = || app.state::<EngineState>().lock().area.is_some();
    log(app, "klibin arayüze yerleşmesi", wait(app, 5, |_, _| placed()).await);
    super::webview(app)?.eval_with_callback(
        "(() => { const box = (selector) => { const r = document.querySelector(selector)?.getBoundingClientRect(); \
         return r && [r.x, r.y, r.width, r.height].map(Math.round); }; const video = document.querySelector('video'); \
         return { page: [innerWidth, innerHeight], player: box('#movie_player'), video: box('video'), \
         picture: [video?.videoWidth, video?.videoHeight], visible: document.visibilityState }; })()",
        |layout| tracing::info!(%layout, "yerleşim denemesi"),
    )?;
    tokio::time::sleep(Duration::from_secs(4)).await;
    super::send(app, &PlayerCommand::SetVideoMode { video: before.video_mode })?;
    log(app, "önceki sürüme dönüş", wait(app, 15, |s, _| s.video_mode == before.video_mode && s.playing).await);
    Ok(())
}

/// Kuyruk üç saniye boyunca değişmeyene kadar bekler.
async fn settle(app: &AppHandle) -> bool {
    let mut last = app.state::<EngineState>().queue();
    let mut unchanged = 0;
    for _ in 0..80 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let queue = app.state::<EngineState>().queue();
        unchanged = if queue == last { unchanged + 1 } else { 0 };
        last = queue;
        if unchanged == 12 {
            return true;
        }
    }
    false
}

async fn wait(app: &AppHandle, seconds: u32, done: impl Fn(&PlayerSnapshot, &Queue) -> bool) -> bool {
    for _ in 0..seconds * 4 {
        let state = app.state::<EngineState>();
        if done(&state.snapshot(), &state.queue()) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    false
}

fn log(app: &AppHandle, step: &str, ok: bool) {
    if ok {
        tracing::info!(step, "deneme geçti");
    } else {
        let PlayerSnapshot { playing, ad_playing, position, duration, .. } = app.state::<EngineState>().snapshot();
        tracing::error!(step, playing, ad_playing, position, duration, "deneme başarısız");
    }
}
