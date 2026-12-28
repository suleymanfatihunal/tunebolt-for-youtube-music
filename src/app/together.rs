//! Birlikte dinleme: odayı açanın çaldığını paylaşır, konuğu onunla aynı saniyede tutar.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use super::{Core, core};
use crate::audio::Command;
use crate::room::{self, Act, End, Event, Room, State};
use crate::youtube::account;
use crate::youtube::content::QueueTrack;
use crate::{Account, App, DialogKind, Together as View, TogetherStep, lang};

/// Bundan büyük fark sarılarak, küçüğü hız belli belirsiz değiştirilerek kapatılır.
const JUMP: f64 = 0.35;
const NOTICE: f64 = 0.06;
const CLOSE_ENOUGH: f64 = 0.02;
/// Değişiklik olmasa da bu aralıkla hal bildirilir.
const REMIND: Duration = Duration::from_secs(12);

pub struct Together {
    room: Room,
    /// Geç gelen eski olaylar yeni odaya karışmasın.
    round: u64,
    hosting: bool,
    ready: bool,
    synced: bool,
    open: bool,
    state: State,
    queue: Vec<QueueTrack>,
    /// Odadan gelen değişiklik uygulanıyor; yeniden odaya sorulmaz.
    following: bool,
    told: Option<(Instant, State)>,
    told_queue: RefCell<Vec<String>>,
    /// Aradaki küçük farkı kapatan hız çarpanı
    nudge: f32,
    /// Sarınca sesin gelmesi için geçen süre, ölçüldükçe düzelir
    lag: f64,
    moved: Option<Instant>,
    tried: Option<Instant>,
}

pub fn connect(ui: &App) {
    let view = ui.global::<View>();
    view.on_open(|| core(Core::open_together));
    view.on_create(|name| core(|core| core.create_room(&name)));
    view.on_join(|name, code| core(|core| core.join_room(&name, &code)));
    view.on_initial(|name| name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default().into());
    view.on_leave(|| core(Core::leave_room));
    view.on_copy(|| {
        core(|core| {
            let code = core.ui.global::<View>().get_code().to_string();
            core.copy(code, lang::t("Room code copied"));
        });
    });
    view.on_everyone_changed(|open| {
        core(|core| {
            if let Some(together) = &mut core.together {
                together.open = open;
            }
            core.share();
        });
    });
}

impl Core {
    pub fn open_together(&mut self) {
        let view = self.ui.global::<View>();
        if view.get_name().is_empty() {
            let account = self.ui.global::<Account>().get_name();
            let first = account.split_whitespace().next().filter(|_| account::signed_in());
            let name = Some(self.settings.room_name.clone()).filter(|name| !name.is_empty());
            view.set_name(name.or(first.map(Into::into)).unwrap_or_default().into());
        }
        self.ui.global::<Account>().set_dialog(DialogKind::Together);
    }

    fn create_room(&mut self, name: &str) {
        let code = room::new_code();
        #[cfg(debug_assertions)]
        log::debug!("oda kodu {code}");
        self.ui.global::<View>().set_code(room::show_code(&code).into());
        self.enter_room(name, true, |name, emit| room::host(code, name, emit));
    }

    fn join_room(&mut self, name: &str, code: &str) {
        let Some(code) = room::read_code(code) else {
            return self
                .ui
                .global::<View>()
                .set_problem(lang::t("Room codes have 12 letters and digits, like ABCD-EFGH-JKMN").into());
        };
        self.ui.global::<View>().set_code(room::show_code(&code).into());
        self.enter_room(name, false, |name, emit| room::join(code, name, emit));
    }

    fn enter_room(
        &mut self,
        name: &str,
        hosting: bool,
        open: impl FnOnce(String, Arc<dyn Fn(Event) + Send + Sync>) -> Room,
    ) {
        self.leave_room();
        let name = match name.trim() {
            "" => lang::t("Guest"),
            name => room::clean_name(name),
        };
        self.settings.room_name.clone_from(&name);
        self.save_settings();
        self.rooms += 1;
        let round = self.rooms;
        let emit = move |event| {
            let _ = slint::invoke_from_event_loop(move || core(|core| core.room_event(round, event)));
        };
        let view = self.ui.global::<View>();
        view.set_problem("".into());
        view.set_hosting(hosting);
        view.set_everyone(false);
        view.set_people(ModelRc::new(VecModel::from(vec![SharedString::from(name.as_str())])));
        view.set_step(TogetherStep::Connecting);
        self.together = Some(Together {
            room: open(name, Arc::new(emit)),
            round,
            hosting,
            ready: false,
            synced: false,
            open: false,
            state: State::default(),
            queue: Vec::new(),
            following: false,
            told: None,
            told_queue: RefCell::default(),
            nudge: 1.0,
            lag: 0.15,
            moved: None,
            tried: None,
        });
    }

    pub fn leave_room(&mut self) {
        let Some(together) = self.together.take() else { return };
        self.ui.global::<View>().set_step(TogetherStep::Outside);
        self.ui.global::<View>().set_people(ModelRc::default());
        if !together.hosting && together.ready {
            self.send_speed();
            // Odadan gelen sıra konukta kalır; bundan sonra devamını kendi getirir.
            self.extend_queue();
        }
    }

    pub fn visiting(&self) -> bool {
        self.together.as_ref().is_some_and(|together| !together.hosting && together.ready)
    }

    /// Konuksa istek odaya gider. `true` dönerse burada yapılacak bir şey kalmamıştır.
    pub fn asks_room(&mut self, act: impl FnOnce() -> Option<Act>) -> bool {
        let Some(together) = self.together.as_ref().filter(|together| !together.hosting && together.ready) else {
            return false;
        };
        if together.following {
            return false;
        }
        match act().filter(|_| together.state.open) {
            Some(act) => together.room.act(act),
            None => self.toast(lang::t("In this room, only the host controls the music")),
        }
        true
    }

    fn room_event(&mut self, round: u64, event: Event) {
        if self.together.as_ref().is_none_or(|together| together.round != round) {
            return;
        }
        let view = self.ui.global::<View>();
        match event {
            Event::Ready => {
                view.set_step(TogetherStep::Inside);
                view.set_waiting(false);
                if let Some(together) = &mut self.together {
                    together.ready = true;
                }
                self.share();
                self.share_queue();
            }
            Event::Synced => {
                if let Some(together) = &mut self.together {
                    together.synced = true;
                }
                self.follow();
            }
            Event::Reconnecting => view.set_waiting(true),
            Event::People(names) => {
                let names: Vec<SharedString> = names.into_iter().map(Into::into).collect();
                view.set_people(ModelRc::new(VecModel::from(names)));
            }
            Event::Joined(name) => self.toast(lang::with("{0} joined", &name)),
            Event::Left(name) => self.toast(lang::with("{0} left", &name)),
            Event::State(state) => {
                view.set_everyone(state.open);
                view.set_waiting(false);
                if let Some(together) = &mut self.together {
                    together.state = state;
                }
                self.follow();
            }
            Event::Queue(queue) => {
                if let Some(together) = &mut self.together {
                    together.queue = queue;
                }
                self.follow_queue();
            }
            Event::Act { name, act } => self.guest_acts(&name, act),
            Event::Ended(end) => {
                let was_inside = self.together.as_ref().is_some_and(|together| together.ready);
                self.leave_room();
                let reason = lang::t(match end {
                    End::NotFound => "No open room was found with this code",
                    End::Full => "This room is full",
                    End::Closed => "The host closed the room",
                    End::Lost => "The connection to the room was lost",
                    End::Failed => "The room couldn't be opened. Check your internet connection.",
                });
                self.ui.global::<View>().set_problem(reason.as_str().into());
                if was_inside {
                    self.toast(reason);
                }
            }
        }
    }

    /// Odayı açanın tarafı: çalınan değiştiyse konuklara bildirir.
    pub fn share(&mut self) {
        if !self.together.as_ref().is_some_and(|together| together.hosting && together.ready) {
            return;
        }
        let playing = self.now().get_playing() && !self.now().get_buffering();
        let (position, speed) = (self.position(), self.settings.speed);
        let song = self.playback.queue.current().map(|entry| QueueTrack { counterpart: None, ..entry.track.clone() });
        let Some(together) = self.together.as_mut() else { return };
        let state = State { song, playing, position, at: together.room.now(), speed, open: together.open };
        let same = together.told.as_ref().is_some_and(|(when, told)| {
            let id = |state: &State| state.song.as_ref().map(|song| (song.video_id.clone(), song.duration));
            when.elapsed() < REMIND
                && id(told) == id(&state)
                && (told.playing, told.open) == (state.playing, state.open)
                && (told.speed - state.speed).abs() < 0.001
                && (told.position_at(state.at) - state.position).abs() < 0.1
        });
        if !same {
            together.told = Some((Instant::now(), state.clone()));
            together.room.send_state(state);
        }
    }

    pub fn share_queue(&self) {
        let Some(together) = self.together.as_ref().filter(|together| together.hosting && together.ready) else {
            return;
        };
        let queue = &self.playback.queue;
        let ahead = queue.entries().iter().skip(queue.index() + 1).take(room::QUEUE);
        let songs: Vec<QueueTrack> =
            ahead.map(|entry| QueueTrack { counterpart: None, ..entry.track.clone() }).collect();
        let ids: Vec<String> = songs.iter().map(|song| song.video_id.clone()).collect();
        if *together.told_queue.borrow() != ids {
            together.room.send_queue(songs);
            together.told_queue.replace(ids);
        }
    }

    fn guest_acts(&mut self, name: &str, act: Act) {
        if self.together.as_ref().is_none_or(|together| !together.hosting || !together.open) {
            return;
        }
        let song_note = |song: &QueueTrack, text: &str| format!("{name}: {}", lang::with(text, &song.title));
        match act {
            Act::Toggle => {
                self.toast(format!("{name}: {}", lang::t(if self.now().get_playing() { "Pause" } else { "Play" })));
                self.toggle();
            }
            Act::Skip => {
                self.toast(format!("{name}: {}", lang::t("Next song")));
                self.skip();
            }
            Act::Previous => {
                self.toast(format!("{name}: {}", lang::t("Previous song")));
                self.previous();
            }
            Act::Seek(to) => self.seek(to),
            Act::Jump(video_id) => {
                let found = self.playback.queue.entries().iter().find(|entry| entry.track.video_id == video_id);
                if let Some(id) = found.map(|entry| entry.id) {
                    self.jump(id);
                }
            }
            Act::Play { target, song } => {
                if let Some(song) = &song {
                    self.toast(song_note(song, "plays “{0}”"));
                }
                self.play(target, song);
            }
            Act::PlayAll(songs) => self.play_tracks(songs),
            Act::Enqueue { song, next } => {
                let note = song_note(&song, "added “{0}” to the queue");
                self.enqueue(song, next);
                self.toast(note);
            }
        }
    }

    /// Yeni gelen sıra; çalan şarkıya dokunmaz.
    fn follow_queue(&mut self) {
        let Some(together) = self.together.as_ref().filter(|together| !together.hosting) else { return };
        let queue = &self.playback.queue;
        let ahead = queue.entries().iter().skip(queue.index() + 1).map(|entry| &entry.track.video_id);
        if queue.current().is_none() || ahead.eq(together.queue.iter().map(|song| &song.video_id)) {
            return;
        }
        let songs = together.queue.clone();
        self.playback.queue.clear_upcoming();
        self.playback.queue.extend(songs);
        self.queue_changed();
    }

    /// Konuğu odayla aynı şarkıda ve aynı saniyede tutar. Hal gelince ve saatin her adımında çalışır.
    pub fn follow(&mut self) {
        if !self.together.as_ref().is_some_and(|together| !together.hosting && together.synced) {
            return;
        }
        self.set_following(true);
        self.catch_up();
        self.set_following(false);
    }

    fn set_following(&mut self, on: bool) {
        if let Some(together) = &mut self.together {
            together.following = on;
        }
    }

    fn catch_up(&mut self) {
        let Some(together) = &self.together else { return };
        let (state, lag) = (together.state.clone(), together.lag);
        let target = state.position_at(together.room.now());
        let Some(song) = state.song.clone() else {
            if self.now().get_playing() {
                self.toggle();
            }
            return;
        };
        let current = self.playback.queue.current().map(|entry| entry.track.video_id.clone());
        if current.as_deref() != Some(song.video_id.as_str()) {
            // Burada şarkı bir an önce bittiyse odanın da geçmesi beklenir.
            let ending = song.duration > 0 && target > f64::from(song.duration) - 3.0;
            let previous = self.playback.queue.previous().is_some_and(|entry| entry.track.video_id == song.video_id);
            if ending && previous && target < f64::from(song.duration) + 5.0 {
                return;
            }
            let queue = self.together.as_ref().map(|together| together.queue.clone()).unwrap_or_default();
            let songs = std::iter::once(song).chain(queue).collect();
            self.together_moved();
            return self.play_from(songs, target + if state.playing { 0.4 } else { 0.0 }, state.playing);
        }
        if self.playback.queue.current().is_some_and(|entry| entry.track.duration == 0) {
            self.know_duration(f64::from(song.duration));
        }
        let loaded = self.playback.token_now().is_some();
        if self.now().get_playing() != state.playing || (state.playing && !loaded) {
            // Çalınamayan şarkı her adımda değil, arada bir yeniden denenir.
            if !loaded && self.together.as_ref().is_some_and(|t| t.tried.is_some_and(|at| at.elapsed().as_secs() < 8)) {
                return;
            }
            if let Some(together) = &mut self.together {
                together.tried = Some(Instant::now());
            }
            if !state.playing || !loaded {
                self.seek(target);
            }
            if self.now().get_playing() != state.playing {
                self.toggle();
            }
            return self.together_moved();
        }
        let settling =
            self.together.as_ref().is_some_and(|t| t.moved.is_some_and(|at| at.elapsed().as_millis() < 1500));
        if settling || self.now().get_buffering() {
            return;
        }
        let gap = self.position() - target;
        if !state.playing {
            if gap.abs() > JUMP {
                self.seek(target);
                self.together_moved();
            }
            return;
        }
        let Some(together) = &mut self.together else { return };
        if gap.abs() > JUMP {
            // Bir önceki sarışın ne kadar geç kaldığı bir sonrakinin payını düzeltir.
            if together.moved.is_some_and(|at| at.elapsed().as_secs() < 4) {
                together.lag = (lag - gap).clamp(0.0, 3.0);
            }
            let to = target + together.lag;
            together.nudge = 1.0;
            self.apply_speed(state.speed);
            self.seek(to);
            return self.together_moved();
        }
        let nudge = match gap {
            gap if gap > NOTICE => 0.95,
            gap if gap < -NOTICE => 1.05,
            gap if gap.abs() < CLOSE_ENOUGH => 1.0,
            gap if (together.nudge > 1.0) == (gap < 0.0) => together.nudge,
            _ => 1.0,
        };
        let wanted = state.speed * nudge;
        if (nudge - together.nudge).abs() > 0.001 || (self.playback.speed - wanted).abs() > 0.001 {
            log::debug!("oda: fark {:.0} ms, hız {wanted:.2}", gap * 1000.0);
            together.nudge = nudge;
            self.apply_speed(wanted);
        }
    }

    fn together_moved(&mut self) {
        if let Some(together) = &mut self.together {
            together.moved = Some(Instant::now());
        }
    }

    /// Odanın hızı; kullanıcının kendi ayarını değiştirmez, perdeyi korur.
    fn apply_speed(&mut self, speed: f32) {
        self.playback.speed = speed;
        self.player.send(Command::Speed(speed, 1.0));
    }
}
