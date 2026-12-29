//! Şarkı ile klibi arasında geçiş: klibi bulma, görüntüyü başlatma ve ekrana verme.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::{ComponentHandle, Image};

use super::{Core, core, pages};
use crate::net;
use crate::video::{self, Clip};
use crate::youtube::content::QueueTrack;
use crate::youtube::stream::{self, Stream};
use crate::{App, Shell, VideoState, lang, youtube};

/// Aramada yalnızca videoları getiren süzgeç; sitenin "Videolar" düğmesinin değeri.
const VIDEOS: &str = "EgWKAQIQAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D";

#[derive(Default)]
pub struct ClipState {
    /// Kullanıcı videoyu seçti; sonraki şarkıların da klibi açılır.
    on: bool,
    /// Klibi aranmış son şarkı
    searched: String,
    playing: Option<(u64, Clip)>,
}

pub fn connect(ui: &App) {
    ui.global::<crate::Now>().on_choose_video(|on| core(|core| core.choose_video(on)));
}

impl Core {
    pub fn video_on(&self) -> bool {
        self.clip.on
    }

    pub fn choose_video(&mut self, on: bool) {
        if self.asks_room(|| None) {
            return;
        }
        let Some(entry) = self.playback.queue.current_mut() else { return };
        let song = entry.track.is_song();
        if on && song && entry.track.counterpart.is_none() {
            // Klip henüz aranmadıysa bulununca kendiliğinden açılır.
            if self.clip.searched == entry.track.video_id && self.now().get_video_state() == VideoState::None {
                self.toast(lang::t("This song has no video"));
            } else {
                self.clip.on = true;
                self.look_for_clip();
            }
            return;
        }
        self.clip.on = on;
        let swapped = on == song && self.playback.queue.current_mut().is_some_and(|entry| entry.track.swap());
        self.now().set_video(on);
        if swapped {
            // Klibin sesi ayrı bir kayıttır; aynı yerden onunla sürer.
            self.continue_here();
        } else {
            self.follow_clip();
        }
        self.look_for_clip();
    }

    /// Sıradaki şarkının klibi biliniyorsa ve video açıksa klibi çalınır.
    pub fn prefer_clip(&mut self, id: u64) {
        // Birlikte dinlerken odanın kaydı çalınır.
        if self.visiting() {
            return;
        }
        if self.clip.on
            && let Some(entry) = self.playback.queue.get_mut(id)
            && entry.track.is_song()
        {
            entry.track.swap();
        }
    }

    /// Yalnızca klibi yaş sınırlıysa şarkının kendisine dönülür.
    pub fn drop_clip(&mut self) -> bool {
        let Some(entry) = self.playback.queue.current_mut().filter(|_| self.clip.on) else { return false };
        let song = !entry.track.is_song() && entry.track.counterpart.as_ref().is_some_and(|other| other.is_song());
        if song && entry.track.swap() {
            self.clip.on = false;
            self.now().set_video(false);
            self.toast(lang::t("The video can't be shown"));
            return true;
        }
        false
    }

    /// Klip düğmesinin durumu. Sıra bilgisinde klip yoksa bir kez aranır.
    pub fn look_for_clip(&mut self) {
        let Some(track) = self.playback.queue.current().map(|entry| entry.track.clone()) else { return };
        if !track.is_song() || track.counterpart.is_some() {
            return self.now().set_video_state(VideoState::Ready);
        }
        if self.clip.searched == track.video_id {
            return;
        }
        self.clip.searched.clone_from(&track.video_id);
        self.now().set_video_state(VideoState::Searching);
        self.api.ask(
            move || (find(&track), track.video_id),
            |(found, id)| {
                core(|core| core.clip_found(&id, found));
            },
        );
    }

    fn clip_found(&mut self, id: &str, found: net::Result<Option<QueueTrack>>) {
        let found = found.unwrap_or_else(|error| {
            log::info!("klip aranamadı: {error}");
            None
        });
        let Some(entry) = self.playback.queue.current_mut().filter(|entry| entry.track.video_id == id) else { return };
        let state = if found.is_some() { VideoState::Ready } else { VideoState::None };
        entry.track.counterpart = found.map(Box::new);
        self.now().set_video_state(state);
        if state == VideoState::Ready && self.clip.on {
            self.choose_video(true);
        }
    }

    /// Duyulan şarkı klipse ve video açıksa görüntüyü başlatır, değilse durdurur.
    pub fn follow_clip(&mut self) {
        let track = self.playback.queue.current().map(|entry| &entry.track);
        // YouTube'un oynatıcısındaki şarkının görüntüsü alınamaz.
        let wanted = self.clip.on && !self.player.on_site() && track.is_some_and(|track| !track.is_song());
        self.now().set_video(wanted);
        let Some(token) = self.playback.token_now().filter(|_| wanted) else {
            self.clip.playing = None;
            self.now().set_frame(Image::default());
            self.ui.global::<Shell>().set_full(false);
            return;
        };
        if self.clip.playing.as_ref().is_some_and(|(playing, _)| *playing == token) {
            return;
        }
        self.clip.playing = None;
        self.now().set_frame(Image::default());
        let Some(video_id) = track.map(|track| track.video_id.clone()) else { return };
        // Ses için az önce alınan adres saklıdır, yeniden sorulmaz.
        let wanted = self.playback.still_wanted();
        self.playback.streams.ask(
            move || stream::resolve(&video_id, wanted),
            move |result| {
                if let Ok(stream) = result {
                    core(|core| core.start_clip(token, &stream));
                }
            },
        );
    }

    fn start_clip(&mut self, token: u64, stream: &Stream) {
        if self.playback.token_now() != Some(token) || !self.clip.on {
            return;
        }
        let Some(source) = video::choose(&stream.video) else {
            self.toast(lang::t("The video can't be shown"));
            return;
        };
        // Arayüz yetişemezse kare biriktirilmez.
        let busy = Arc::new(AtomicBool::new(false));
        let clip = Clip::start(source, self.player.motor(), token, move |frame| {
            if busy.swap(true, Ordering::AcqRel) {
                return;
            }
            let busy = Arc::clone(&busy);
            let _ = slint::invoke_from_event_loop(move || {
                busy.store(false, Ordering::Release);
                core(|core| core.show_frame(token, Image::from_rgba8(frame)));
            });
        });
        self.clip.playing = Some((token, clip));
        self.update_clip_visibility();
    }

    fn show_frame(&self, token: u64, frame: Image) {
        if self.clip.playing.as_ref().is_some_and(|(playing, _)| *playing == token) {
            self.now().set_frame(frame);
        }
    }

    /// Görünmeyen klip işlemciyi ve ağı meşgul etmez.
    pub fn update_clip_visibility(&self) {
        if let Some((_, clip)) = &self.clip.playing {
            let window = self.ui.window();
            let page = window.is_visible() && !window.is_minimized() && self.ui.global::<Shell>().get_player_open();
            clip.set_shown(self.mini_open() || page);
        }
    }
}

fn find(song: &QueueTrack) -> net::Result<Option<QueueTrack>> {
    let page = youtube::search(&format!("{} {}", song.title, song.artist_line()), Some(VIDEOS))?;
    let items = page.shelves.iter().flat_map(|shelf| &shelf.items);
    Ok(items.filter_map(|item| pages::track_of(item, None)).find(|video| same_song(song, video)))
}

/// Yanlış klip göstermektense hiç göstermemek iyidir: ad, sanatçı ve süre uyuşmalıdır.
fn same_song(song: &QueueTrack, video: &QueueTrack) -> bool {
    let plain = |text: &str| -> String { text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() };
    let short = song.title.split(['(', '[']).next().unwrap_or_default();
    let title = plain(if short.trim().is_empty() { &song.title } else { short });
    let whole = plain(&format!("{} {}", video.title, video.artist_line()));
    let artist = song.artists.first().map(|artist| plain(&artist.name)).unwrap_or_default();
    // Dinleyicilerin yüklediği "sözleri" videoları klip sayılmaz.
    let official = video.video_type.as_deref() == Some("MUSIC_VIDEO_TYPE_OMV")
        || (!artist.is_empty() && plain(&video.artist_line()).contains(&artist));
    let near = song.duration == 0 || video.duration == 0 || video.duration.abs_diff(song.duration) <= 90;
    official && !video.is_song() && !title.is_empty() && whole.contains(&title) && whole.contains(&artist) && near
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::content::Credit;

    #[test]
    fn only_the_right_clip_is_accepted() {
        let track = |title: &str, artist: &str, duration, kind: &str| QueueTrack {
            title: title.into(),
            artists: vec![Credit { name: artist.into(), browse_id: None }],
            duration,
            video_type: Some(kind.into()),
            ..Default::default()
        };
        let song = track("Dudu (Remastered)", "Tarkan", 278, "MUSIC_VIDEO_TYPE_ATV");
        let clip = |title, artist, duration| track(title, artist, duration, "MUSIC_VIDEO_TYPE_OMV");
        assert!(same_song(&song, &clip("TARKAN - Dudu", "TarkanVEVO", 270)));
        assert!(!same_song(&song, &clip("Dudu", "Başkası", 270)));
        assert!(!same_song(&song, &clip("Tarkan - Dudu (1 saat)", "Tarkan", 3600)));
        assert!(!same_song(&song, &clip("Tarkan - Yolla", "Tarkan", 278)));
        assert!(!same_song(&song, &track("Tarkan - Dudu (Sözleri)", "Biri", 278, "MUSIC_VIDEO_TYPE_UGC")));
        assert!(!same_song(&song, &song));
    }

    #[test]
    fn swapping_twice_returns_the_song() {
        let mut track = QueueTrack { video_id: "a".into(), ..Default::default() };
        assert!(!track.swap());
        track.counterpart = Some(Box::new(QueueTrack { video_id: "b".into(), ..Default::default() }));
        let first = track.clone();
        assert!(track.swap() && track.video_id == "b");
        assert!(track.swap() && track == first);
    }
}
