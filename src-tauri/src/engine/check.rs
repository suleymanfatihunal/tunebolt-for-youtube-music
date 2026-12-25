//! Hata ayıklama derlemesindeki arka plan denemeleri. Başlık gibi kişisel içerik günlüğe girmez.
//!
//! - `YTM_TEST_CONTENT`: içerik isteklerini dener.
//! - `YTM_TEST_VIDEO=<kimlik>`: şarkıyı sessizce açar, sonunda duraklatıp ses düzeyini geri verir.
//! - `YTM_TEST_CONTROLS`: ardından oynatıcı komutlarını, parça geçişini ve arayüzü dener.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Manager};

use super::EngineState;
use crate::error::Result;
use crate::model::content::PlayTarget;
use crate::model::{PlayerCommand, PlayerSnapshot, Queue, RepeatMode};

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
        if let Ok(video_id) = std::env::var("YTM_TEST_VIDEO")
            && let Err(error) = play(&app, &video_id).await
        {
            tracing::error!(%error, "oynatma denemesi yarıda kaldı");
        }
    });
}

async fn play(app: &AppHandle, video_id: &str) -> Result<()> {
    let volume = app.state::<EngineState>().snapshot().volume;
    super::send(app, &PlayerCommand::SetVolume { volume: 0 })?;
    let target = PlayTarget { video_id: Some(video_id.into()), ..Default::default() };
    super::send(app, &PlayerCommand::Open { target })?;
    let opened = wait(app, 20, |s, _| s.video_id.as_deref() == Some(video_id) && s.playing && !s.ad_playing).await;
    log(app, "şarkı açma", opened);
    if opened && std::env::var_os("YTM_TEST_CONTROLS").is_some() {
        controls(app).await?;
    }
    super::send(app, &PlayerCommand::Pause)?;
    log(app, "son duraklatma", wait(app, 5, |s, _| !s.playing).await);
    super::send(app, &PlayerCommand::SetVolume { volume })?;
    log(app, "ses düzeyi", wait(app, 5, |s, _| s.volume == volume).await);
    tracing::info!("denemeler bitti");
    Ok(())
}

async fn controls(app: &AppHandle) -> Result<()> {
    log(app, "kuyruk", wait(app, 10, |_, q| q.selected.is_some() && q.items.len() + q.automix.len() > 3).await);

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
    for _ in 0..2 {
        let shuffle = app.state::<EngineState>().queue().shuffle;
        super::send(app, &PlayerCommand::ToggleShuffle)?;
        log(app, "karıştırma", wait(app, 5, |_, q| q.shuffle != shuffle).await);
    }

    super::send(app, &PlayerCommand::Pause)?;
    log(app, "duraklatma", wait(app, 5, |s, _| !s.playing).await);
    super::send(app, &PlayerCommand::Play)?;
    log(app, "sürdürme", wait(app, 5, |s, _| s.playing).await);

    let queue = app.state::<EngineState>().queue();
    let index = queue.selected.unwrap_or(0) + 2;
    let expected = queue.items.iter().chain(&queue.automix).nth(index).and_then(|item| item.video_id.clone());
    super::send(app, &PlayerCommand::PlayQueueItem { index, video_id: expected.clone() })?;
    let jumped = expected.is_some() && wait(app, 15, |s, _| s.video_id == expected && s.playing).await;
    log(app, "kuyrukta atlama", jumped);
    if !jumped {
        let state = app.state::<EngineState>();
        let (current, queue) = (state.snapshot().video_id, state.queue());
        let landed = queue.items.iter().chain(&queue.automix).position(|item| item.video_id == current);
        tracing::warn!(index, ?landed, selected = queue.selected, had_target = expected.is_some(), "atlanan yer");
    }

    let previous = app.state::<EngineState>().snapshot().video_id;
    super::send(app, &PlayerCommand::Next)?;
    log(app, "sonraki", wait(app, 15, |s, _| s.video_id != previous && s.playing && s.duration > 0.0).await);

    let snapshot = app.state::<EngineState>().snapshot();
    super::send(app, &PlayerCommand::Seek { seconds: snapshot.duration - 8.0 })?;
    let advanced = wait(app, 40, |s, _| s.video_id != snapshot.video_id && s.playing && s.position > 1.0).await;
    log(app, "kendiliğinden geçiş", advanced);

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

    let Some(ui) = app.get_webview_window("main") else { return Ok(()) };
    ui.eval_with_callback(
        "(() => { const count = (selector) => document.querySelectorAll(selector).length; \
         const images = [...document.images]; \
         return { sections: count('main section'), images: images.length, \
         loaded: images.filter((image) => image.naturalWidth > 0).length, \
         playerBar: count('footer'), alerts: count('[role=alert]') }; })()",
        |counts| tracing::info!(%counts, "arayüz denemesi"),
    )?;
    Ok(())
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
