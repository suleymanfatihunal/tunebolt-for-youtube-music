//! Windows medya oturumu: medya tuşları, ses paneli ve kilit ekranı.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri::{AppHandle, WebviewWindow};
use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, factory};

use crate::engine;
use crate::error::Result;
use crate::model::{PlayerCommand, PlayerSnapshot};

/// Windows zaman çizelgesini kendisi ilerletir; bu sıklıkta düzeltmek yeterli.
const TIMELINE_INTERVAL: Duration = Duration::from_secs(5);
/// Süre beklenenden bu kadar saniye saparsa şarkı sarılmıştır; çizelge hemen düzeltilir.
const SEEK_THRESHOLD: f64 = 1.5;
/// `TimeSpan` birimi 100 nanosaniyedir.
const TICKS_PER_SECOND: f64 = 10_000_000.0;

pub struct MediaControls {
    controls: SystemMediaTransportControls,
    last: Mutex<Option<(PlayerSnapshot, Instant)>>,
}

impl MediaControls {
    pub fn new(app: &AppHandle, window: &WebviewWindow) -> Result<Self> {
        let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let hwnd = window.hwnd()?;
        // SAFETY: pencere tutamacı, uygulama boyunca yaşayan ana pencereye ait.
        #[allow(unsafe_code)]
        let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd)? };
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        // İlk şarkıya kadar boş bir oturum gösterilmez.
        controls.SetIsEnabled(false)?;

        // Dinleyici olmadan Windows, şarkıyı sarma isteklerini uygulamaya hiç iletmez.
        let seeker = app.clone();
        controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<'_, PlaybackPositionChangeRequestedEventArgs>| {
                if let Some(args) = args.as_ref() {
                    let seconds = args.RequestedPlaybackPosition()?.Duration as f64 / TICKS_PER_SECOND;
                    apply(&seeker, &PlayerCommand::Seek { seconds });
                }
                Ok(())
            },
        ))?;
        let app = app.clone();
        controls.ButtonPressed(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<'_, SystemMediaTransportControlsButtonPressedEventArgs>| {
                if let Some(args) = args.as_ref() {
                    let command = match args.Button()? {
                        SystemMediaTransportControlsButton::Play => Some(PlayerCommand::Play),
                        SystemMediaTransportControlsButton::Pause => Some(PlayerCommand::Pause),
                        SystemMediaTransportControlsButton::Next => Some(PlayerCommand::Next),
                        SystemMediaTransportControlsButton::Previous => Some(PlayerCommand::Previous),
                        _ => None,
                    };
                    if let Some(command) = command {
                        apply(&app, &command);
                    }
                }
                Ok(())
            },
        ))?;
        Ok(Self { controls, last: Mutex::new(None) })
    }

    /// Medya oturumu hatası çalmayı durdurmamalı; yalnızca kaydedilir.
    pub fn update(&self, snapshot: &PlayerSnapshot) {
        if snapshot.video_id.is_none() || snapshot.title.is_none() {
            return;
        }
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let previous = last.as_ref().map(|(snapshot, _)| snapshot);
        let track_changed = previous.is_none_or(|p| {
            (&p.title, &p.artist, &p.artwork) != (&snapshot.title, &snapshot.artist, &snapshot.artwork)
        });
        let status_changed = previous.is_none_or(|p| p.playing != snapshot.playing);
        let timeline_due = last.as_ref().is_none_or(|(p, at)| {
            let expected = p.position + if p.playing { at.elapsed().as_secs_f64() } else { 0.0 };
            at.elapsed() >= TIMELINE_INTERVAL || (snapshot.position - expected).abs() > SEEK_THRESHOLD
        });
        if !(track_changed || status_changed || timeline_due) {
            return;
        }
        let result = (|| -> windows::core::Result<()> {
            if track_changed {
                self.set_track(snapshot)?;
            }
            self.controls.SetPlaybackStatus(if snapshot.playing {
                MediaPlaybackStatus::Playing
            } else {
                MediaPlaybackStatus::Paused
            })?;
            self.set_timeline(snapshot)
        })();
        if let Err(error) = result {
            tracing::warn!(%error, "medya oturumu güncellenemedi");
        }
        *last = Some((snapshot.clone(), Instant::now()));
    }

    fn set_track(&self, snapshot: &PlayerSnapshot) -> windows::core::Result<()> {
        self.controls.SetIsEnabled(true)?;
        let updater = self.controls.DisplayUpdater()?;
        updater.ClearAll()?;
        updater.SetType(MediaPlaybackType::Music)?;
        let music = updater.MusicProperties()?;
        music.SetTitle(&HSTRING::from(snapshot.title.as_deref().unwrap_or_default()))?;
        music.SetArtist(&HSTRING::from(snapshot.artist.as_deref().unwrap_or_default()))?;
        // Kapağı Windows'un kendisi indirir; `file:` gibi adresler bilgisayardaki ya da ağdaki dosyalara gitmesin.
        if let Some(artwork) = snapshot.artwork.as_ref().filter(|artwork| artwork.starts_with("https://")) {
            let uri = Uri::CreateUri(&HSTRING::from(artwork))?;
            updater.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&uri)?)?;
        }
        updater.Update()
    }

    fn set_timeline(&self, snapshot: &PlayerSnapshot) -> windows::core::Result<()> {
        let span = |seconds: f64| TimeSpan { Duration: (seconds.max(0.0) * TICKS_PER_SECOND) as i64 };
        let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
        timeline.SetStartTime(span(0.0))?;
        timeline.SetMinSeekTime(span(0.0))?;
        timeline.SetEndTime(span(snapshot.duration))?;
        timeline.SetMaxSeekTime(span(snapshot.duration))?;
        timeline.SetPosition(span(snapshot.position.min(snapshot.duration)))?;
        self.controls.UpdateTimelineProperties(&timeline)
    }
}

fn apply(app: &AppHandle, command: &PlayerCommand) {
    tracing::info!(?command, "medya denetimi");
    if let Err(error) = engine::send(app, command) {
        tracing::warn!(%error, "medya denetimi uygulanamadı");
    }
}
