//! Hesap: oturum açma, beğeniler ve kullanıcının oynatma listeleri.

use slint::{ComponentHandle, ModelRc, VecModel};

use super::{Core, Menu, core, explain};
use crate::net::{self, NetError};
use crate::system::{self, SignIn};
use crate::youtube::account::{self, SignedIn};
use crate::youtube::content::{Account, Item, LikeStatus, Page, PlaylistEdit, PlaylistOption, Privacy};
use crate::youtube::{self};
use crate::{Account as AccountState, App, DialogKind, Icons, ListRow, MenuEntry, Shell, lang};

#[derive(Default)]
pub struct AccountData {
    lists: Vec<Item>,
    options: Vec<PlaylistOption>,
    /// Listeye kaydedilecek şarkılar
    saving: Vec<String>,
    /// Onay bekleyen liste silme
    deleting: Option<String>,
    /// Beğeni durumu sorulmuş son şarkı
    rated: String,
}

pub mod entry {
    pub const HISTORY: i32 = 1;
    pub const SETTINGS: i32 = 2;
    pub const SIGN_OUT: i32 = 3;
}

pub fn connect(ui: &App) {
    let state = ui.global::<AccountState>();
    state.on_sign_in(|| core(Core::sign_in));
    state.on_sign_in_near(|| {
        let [title, wait] = sign_in_words();
        system::prepare_sign_in(title, wait);
    });
    state.on_sign_out(|| core(Core::sign_out));
    state.on_menu(|x, y| core(|core| core.account_menu(x, y)));
    state.on_open_list(|index| core(|core| core.open_list(index)));
    state.on_toggle_option(|index| core(|core| core.toggle_option(index)));
    state.on_create(|title| core(|core| core.create_list(title.trim())));
    state.on_confirmed(|| core(Core::delete_confirmed));
    ui.global::<crate::Now>().on_rate(|rating| core(|core| core.rate(rating)));
}

/// Oturum penceresinin başlığı ve sayfa gelene kadar içinde yazan
fn sign_in_words() -> [String; 2] {
    [lang::t("Sign in with Google"), lang::t("Opening Google's sign-in page")]
}

fn row(title: &str, detail: &str, cover: Option<&str>, on: bool) -> ListRow {
    ListRow { title: title.into(), detail: detail.into(), cover: cover.unwrap_or_default().into(), on }
}

impl Core {
    fn account(&self) -> AccountState<'_> {
        self.ui.global()
    }

    /// Açılışta ve oturum değişince. Yanıt gelene kadar oturum açık sayılır, ekran zıplamaz.
    pub fn show_account(&mut self) {
        let signed_in = account::signed_in();
        self.account().set_signed_in(signed_in);
        if !signed_in {
            let state = self.account();
            state.set_name(Default::default());
            state.set_photo(Default::default());
            state.set_lists(ModelRc::default());
            self.account.lists.clear();
            return self.now().set_rating(0);
        }
        self.api.ask(youtube::account_info, |result| core(|core| core.account_arrived(result)));
        self.load_lists();
    }

    fn account_arrived(&mut self, result: net::Result<Account>) {
        match result {
            Ok(found) => {
                let state = self.account();
                state.set_name(found.name.into());
                state.set_detail(found.detail.unwrap_or_default().into());
                state.set_photo(found.photo.unwrap_or_default().into());
            }
            Err(error) => log::warn!("hesap bilgisi alınamadı: {error}"),
        }
        self.notice_expiry();
    }

    /// Site oturumu kapattıysa kullanıcıya söylenir; uygulama oturumsuz sürer.
    pub fn notice_expiry(&mut self) {
        if account::take_expired() {
            self.account_moved();
            self.show_account();
            self.toast(lang::t("Your Google sign-in has ended. Sign in again to see your library."));
        }
    }

    /// Site, bir süredir tanımadığı oturumu yeniden tanıdı.
    pub fn account_returned(&mut self) {
        self.account_moved();
        self.show_account();
        self.forget_pages();
        self.look_at_rating();
    }

    fn sign_in(&mut self) {
        if self.account().get_waiting() {
            return;
        }
        self.account().set_waiting(true);
        let [title, wait] = sign_in_words();
        system::sign_in(title, wait, |result| {
            let _ = slint::invoke_from_event_loop(move || core(|core| core.sign_in_ended(result)));
        });
    }

    fn sign_in_ended(&mut self, result: SignIn) {
        self.account().set_waiting(false);
        match result {
            SignIn::Done { agent, cookies } => {
                account::set(Some(SignedIn { agent, cookies, ..SignedIn::default() }));
                self.account_returned();
            }
            SignIn::Closed => {}
            SignIn::Broken => self.toast(lang::t("The sign-in window closed unexpectedly. Please try again.")),
            SignIn::Unavailable => {
                self.toast(match cfg!(windows) {
                    true => lang::t("The sign-in window couldn't be opened. It needs Microsoft Edge WebView2."),
                    false => lang::t("Signing in needs Chrome, Edge, Brave or Chromium on this computer."),
                });
            }
        }
    }

    fn sign_out(&mut self) {
        account::set(None);
        self.account_moved();
        self.show_account();
        self.open_section(0);
        self.forget_pages();
        self.toast(lang::t("Signed out"));
    }

    fn account_menu(&mut self, x: f32, y: f32) {
        let icons = self.ui.global::<Icons>();
        let entry = |id, icon, label: &str| MenuEntry { id, icon, label: lang::t(label).into() };
        let entries = vec![
            entry(entry::HISTORY, icons.get_history(), "History"),
            entry(entry::SETTINGS, icons.get_settings(), "Settings"),
            entry(entry::SIGN_OUT, icons.get_logout(), "Sign out"),
        ];
        self.show_menu(Menu::Account, entries, x, y);
    }

    pub fn account_action(&mut self, id: i32) {
        match id {
            entry::HISTORY => self.open_section(4),
            entry::SETTINGS => self.ui.global::<Shell>().set_settings_open(true),
            entry::SIGN_OUT => self.sign_out(),
            _ => {}
        }
    }

    pub fn load_lists(&mut self) {
        if account::signed_in() {
            self.api.ask(youtube::playlists, |result| core(|core| core.lists_arrived(result)));
        }
    }

    fn lists_arrived(&mut self, result: net::Result<Page>) {
        match result {
            Ok(page) => {
                self.account.lists = page.shelves.into_iter().flat_map(|shelf| shelf.items).collect();
                let rows = self.account.lists.iter().map(|item| {
                    let detail: String = item.columns.iter().flatten().map(|run| run.text.as_str()).collect();
                    row(&item.title, &detail, item.thumbnail.as_deref(), item.pinned)
                });
                self.account().set_lists(ModelRc::new(VecModel::from(rows.collect::<Vec<_>>())));
            }
            Err(error) => log::warn!("listeler alınamadı: {error}"),
        }
    }

    fn open_list(&mut self, index: i32) {
        if let Some(link) = self.account.lists.get(index as usize).and_then(|item| item.link.clone()) {
            self.browse(&link.browse_id, link.params);
        }
    }

    /// Çalan şarkının beğenisini bir kez sorar.
    pub fn look_at_rating(&mut self) {
        if !account::signed_in() {
            return;
        }
        let Some(id) = self.playback.queue.current().map(|entry| entry.track.video_id.clone()) else { return };
        if self.account.rated == id {
            return;
        }
        self.account.rated.clone_from(&id);
        self.now().set_rating(0);
        self.api.ask(
            move || (youtube::rating(&id), id),
            |(result, id)| {
                core(|core| {
                    if let (true, Ok(status)) = (core.account.rated == id, result) {
                        core.now().set_rating(rating_number(status));
                    }
                });
            },
        );
    }

    fn rate(&mut self, rating: i32) {
        let Some(id) = self.playback.queue.current().map(|entry| entry.track.video_id.clone()) else { return };
        let status = match rating {
            1 => LikeStatus::Like,
            2 => LikeStatus::Dislike,
            _ => LikeStatus::Indifferent,
        };
        self.rate_song(id, status);
    }

    /// Düğme hemen değişir; site kabul etmezse eski haline döner.
    pub fn rate_song(&mut self, id: String, status: LikeStatus) {
        let before = self.now().get_rating();
        let playing = self.playback.queue.current().is_some_and(|entry| entry.track.video_id == id);
        if playing {
            self.account.rated.clone_from(&id);
            self.now().set_rating(rating_number(status));
        } else if status == LikeStatus::Like {
            self.toast(lang::t("Added to liked songs"));
        }
        self.api.ask(
            move || (youtube::rate_song(&id, status), id),
            move |(result, id)| {
                core(|core| {
                    if let Err(error) = result {
                        if playing && core.account.rated == id {
                            core.now().set_rating(before);
                        }
                        core.change_failed(&error);
                    }
                });
            },
        );
    }

    pub fn change_failed(&mut self, error: &NetError) {
        log::warn!("hesapta değişiklik yapılamadı: {error}");
        self.notice_expiry();
        self.toast(match error {
            NetError::Offline => explain(error),
            _ => lang::t("YouTube Music didn't accept the change"),
        });
    }

    pub fn ask_where_to_save(&mut self, videos: Vec<String>) {
        let Some(video_id) = videos.first().cloned() else { return };
        let several = videos.len() > 1;
        self.account.saving = videos;
        self.account.options.clear();
        let state = self.account();
        state.set_options(ModelRc::default());
        state.set_loading(true);
        state.set_dialog(DialogKind::Save);
        self.api.ask(
            move || (youtube::playlist_options(&video_id), video_id),
            move |(result, id)| {
                core(|core| {
                    if core.account.saving.first() != Some(&id) {
                        return;
                    }
                    core.account().set_loading(false);
                    match result {
                        Ok(options) => {
                            core.account.options = options;
                            // Site tek şarkıyı sorar; birkaç şarkının hangi listede olduğu bilinmez.
                            core.account.options.iter_mut().for_each(|option| option.contains &= !several);
                            core.show_options();
                        }
                        Err(error) => {
                            core.account().set_dialog(DialogKind::None);
                            core.change_failed(&error);
                        }
                    }
                });
            },
        );
    }

    fn show_options(&self) {
        let rows = self.account.options.iter().map(|option| {
            row(
                &option.title,
                option.detail.as_deref().unwrap_or_default(),
                option.thumbnail.as_deref(),
                option.contains,
            )
        });
        self.account().set_options(ModelRc::new(VecModel::from(rows.collect::<Vec<_>>())));
    }

    fn toggle_option(&mut self, index: i32) {
        let videos = self.account.saving.clone();
        let Some(option) = self.account.options.get_mut(index as usize) else { return };
        option.contains = !option.contains;
        let (list, add) = (option.playlist_id.clone(), option.contains);
        self.show_options();
        let work = move || {
            let edit = |video_id| {
                if add { PlaylistEdit::Add { video_id } } else { PlaylistEdit::RemoveEvery { video_id } }
            };
            (youtube::edit_playlist(&list, &videos.into_iter().map(edit).collect::<Vec<_>>()), list)
        };
        self.api.ask(work, move |(result, list)| {
            core(|core| {
                if let Err(error) = result {
                    if let Some(option) = core.account.options.iter_mut().find(|option| option.playlist_id == list) {
                        option.contains = !add;
                    }
                    core.show_options();
                    core.change_failed(&error);
                } else {
                    core.load_lists();
                }
            });
        });
    }

    /// Ad boşsa ad penceresini açar; doluysa listeyi oluşturur.
    fn create_list(&mut self, title: &str) {
        if title.is_empty() {
            return self.account().set_dialog(DialogKind::Create);
        }
        let privacy = privacy(self.account().get_privacy());
        self.account().set_dialog(DialogKind::None);
        let songs = std::mem::take(&mut self.account.saving);
        let (title, name) = (title.to_owned(), title.to_owned());
        self.api.ask(
            move || youtube::create_playlist(&title, privacy, &songs),
            move |result| {
                core(|core| match result {
                    Ok(id) => {
                        core.toast(lang::with("“{0}” was created", &name));
                        core.load_lists();
                        core.browse(&format!("VL{id}"), None);
                    }
                    Err(error) => core.change_failed(&error),
                });
            },
        );
    }

    pub fn ask_to_delete(&mut self, playlist_id: String, title: &str) {
        self.account.deleting = Some(playlist_id);
        let state = self.account();
        state.set_question(lang::with("Delete “{0}”?", title).into());
        state.set_explanation(
            lang::t("The playlist is deleted from your YouTube account. This can't be undone.").into(),
        );
        state.set_agree(lang::t("Delete").into());
        state.set_dialog(DialogKind::Confirm);
    }

    fn delete_confirmed(&mut self) {
        let Some(id) = self.account.deleting.take() else { return };
        self.api.ask(
            move || youtube::delete_playlist(&id),
            |result| {
                core(|core| match result {
                    Ok(()) => {
                        core.toast(lang::t("Playlist deleted"));
                        core.load_lists();
                        core.open_section(2);
                        core.reload();
                    }
                    Err(error) => core.change_failed(&error),
                });
            },
        );
    }
}

/// Gizlilik düğmelerinin sırası
pub fn privacy(index: i32) -> Privacy {
    match index {
        1 => Privacy::Unlisted,
        2 => Privacy::Public,
        _ => Privacy::Private,
    }
}

fn rating_number(status: LikeStatus) -> i32 {
    match status {
        LikeStatus::Indifferent => 0,
        LikeStatus::Like => 1,
        LikeStatus::Dislike => 2,
    }
}
