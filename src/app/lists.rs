//! Sayfadaki şarkılarla toplu iş: sayfa içinde süzme, çoklu seçim, kendi listesini düzenleme ve geri alma.

use std::collections::BTreeSet;
use std::time::Duration;

use slint::{ComponentHandle, Model, Timer, TimerMode};

use super::finder::plain;
use super::pages::{Address, entry, track_of};
use super::{Core, Menu, core};
use crate::queue::Queue;
use crate::youtube::content::{Item, PlaylistEdit, Privacy, QueueTrack, Shelf};
use crate::youtube::{self};
use crate::{Account, App, BlockKind, DialogKind, Icons, MenuEntry, Page as PageState, Shell, lang};

/// Geri alma düğmesinin durduğu süre. Çıkarma isteği siteye ancak bundan sonra gider.
const UNDO: Duration = Duration::from_secs(6);
/// Süzerken en çok bu kadar devam sayfası istenir.
const MORE_PAGES: u32 = 40;

/// Bir satırın yeri: raf ve öğe sırası
type Place = (i32, i32);

/// Sayfanın nasıl gösterileceği; sayfa değişince sıfırlanır.
#[derive(Debug, Clone, Default)]
pub struct View {
    /// Her sözcüğü satırda geçmesi gereken yazı
    words: Vec<String>,
    picked: BTreeSet<Place>,
    anchor: Option<Place>,
    /// Süzme bitince dönülecek yer
    scroll: f32,
    asked_more: u32,
}

impl View {
    pub fn filtering(&self) -> bool {
        !self.words.is_empty()
    }

    pub fn shows(&self, item: &Item) -> bool {
        if self.words.is_empty() {
            return true;
        }
        let mut text = plain(&item.title);
        for run in item.columns.iter().flatten() {
            text.push(' ');
            text.push_str(&plain(&run.text));
        }
        self.words.iter().all(|word| text.contains(word.as_str()))
    }

    pub fn picked(&self, place: Place) -> bool {
        self.picked.contains(&place)
    }
}

/// Bekleyen ya da az önce yapılmış, geri alınabilen iş
pub enum Undo {
    /// Satırlar ekrandan kalktı, istek henüz gitmedi.
    Removal {
        address: Address,
        playlist: String,
        items: Vec<(Place, Item)>,
    },
    Queue(Box<Queue>),
}

pub fn connect(ui: &App) {
    let page = ui.global::<PageState>();
    page.on_filter(|text| core(|core| core.filter_page(&text)));
    page.on_pick(|shelf, index, range| core(|core| core.pick((shelf, index), range)));
    page.on_pick_all(|| core(Core::pick_all));
    page.on_unpick(|| core(Core::unpick));
    page.on_with_picked(|action| core(|core| core.with_picked(action)));
    page.on_move_item(|shelf, from, to| core(|core| core.move_item(shelf, from as usize, to as usize)));
    page.on_sort_menu(|shelf, x, y| core(|core| core.sort_menu(shelf, x, y)));
    page.on_edit_page(|| core(Core::edit_page));
    ui.global::<Shell>().on_undo(|| core(Core::undo));
    ui.global::<Account>().on_change_list(|title, about| core(|core| core.change_list(title.trim(), about.trim())));
}

/// Rafı elle sıralanabilir mi: sıra başka bir ölçüte bağlıysa taşımanın karşılığı yoktur.
pub fn movable(shelf: &Shelf) -> bool {
    let by_hand = shelf.sorts.first().is_none_or(|first| first.selected);
    by_hand && shelf.items.iter().all(|item| item.set_video_id.is_some())
}

/// `from` satırı `to` sırasına taşınınca siteye bildirilecek değişiklik.
fn moved(items: &mut Vec<Item>, from: usize, to: usize) -> Option<PlaylistEdit> {
    if from == to || from >= items.len() || to >= items.len() {
        return None;
    }
    let set_video_id = items[from].set_video_id.clone()?;
    let item = items.remove(from);
    items.insert(to, item);
    let before = items.get(to + 1).and_then(|next| next.set_video_id.clone());
    Some(PlaylistEdit::Move { set_video_id, before })
}

impl Core {
    /// Sayfa değişti; eski sayfanın süzgeci ve seçimi yenisine taşınmaz.
    pub fn reset_view(&mut self) {
        self.pages.view = View::default();
        let page = self.ui.global::<PageState>();
        page.set_filtering(false);
        page.set_filter_text("".into());
        page.set_picked(0);
    }

    fn filter_page(&mut self, text: &str) {
        let words: Vec<String> = plain(text).split_whitespace().map(str::to_owned).collect();
        let page = self.ui.global::<PageState>();
        let (before, now) = (self.pages.view.filtering(), !words.is_empty());
        if !before && now {
            self.pages.view.scroll = page.get_scroll();
        }
        self.pages.view.words = words;
        self.unpick();
        self.draw(false);
        self.ui.global::<PageState>().set_scroll(0.0);
        if before && !now {
            let scroll = self.pages.view.scroll;
            Timer::single_shot(Duration::from_millis(1), move || {
                core(|core| core.ui.global::<PageState>().set_scroll(scroll));
            });
        }
        self.pages.view.asked_more = 0;
        self.fill_filter();
    }

    /// Süzgeç yalnızca gelmiş satırları görür; listenin kalanı da istenir.
    pub fn fill_filter(&mut self) {
        if self.pages.view.filtering() && self.pages.view.asked_more < MORE_PAGES {
            self.pages.view.asked_more += 1;
            self.load_more();
        }
    }

    pub fn count_found(&self) {
        let view = &self.pages.view;
        let shelves = self.pages.page().map(|page| page.shelves.as_slice()).unwrap_or_default();
        let found = shelves.iter().flat_map(|shelf| &shelf.items).filter(|item| view.shows(item)).count();
        self.ui.global::<PageState>().set_found(found as i32);
    }

    /// Alt alta duran şarkıların yerleri, ekrandaki sırayla
    fn track_places(&self) -> Vec<Place> {
        let blocks = &self.pages.blocks;
        let tracks = blocks.iter().filter(|block| block.kind == BlockKind::Track && block.item.track);
        tracks.map(|block| (block.item.shelf, block.item.index)).collect()
    }

    pub fn pick(&mut self, place: Place, range: bool) {
        let places = self.track_places();
        let at = |place| places.iter().position(|other| *other == place);
        let view = &mut self.pages.view;
        match (view.anchor.and_then(at).filter(|_| range), at(place)) {
            (Some(start), Some(end)) => view.picked.extend(&places[start.min(end)..=start.max(end)]),
            _ => {
                if !view.picked.remove(&place) {
                    view.picked.insert(place);
                }
                view.anchor = Some(place);
            }
        }
        self.show_picked();
    }

    fn pick_all(&mut self) {
        self.pages.view.picked = self.track_places().into_iter().collect();
        self.show_picked();
    }

    fn unpick(&mut self) {
        self.pages.view.picked.clear();
        self.pages.view.anchor = None;
        self.show_picked();
    }

    /// Yalnızca değişen satırlar yeniden çizilir.
    fn show_picked(&self) {
        let view = &self.pages.view;
        for (row, mut block) in self.pages.blocks.iter().enumerate() {
            let picked = view.picked((block.item.shelf, block.item.index));
            if block.kind == BlockKind::Track && block.item.picked != picked {
                block.item.picked = picked;
                self.pages.blocks.set_row_data(row, block);
            }
        }
        let page = self.ui.global::<PageState>();
        page.set_picked(view.picked.len() as i32);
        page.set_can_take_out(self.editable_list().is_some());
    }

    fn picked_items(&self) -> Vec<(Place, Item)> {
        let places = self.pages.view.picked.iter();
        places.filter_map(|place| Some((*place, self.pages.item(place.0, place.1)?.clone()))).collect()
    }

    fn with_picked(&mut self, action: i32) {
        let items = self.picked_items();
        let page = self.pages.page();
        let tracks: Vec<QueueTrack> = items.iter().filter_map(|(_, item)| track_of(item, page)).collect();
        if tracks.is_empty() {
            return;
        }
        match action {
            entry::PLAY_NEXT | entry::ADD_TO_QUEUE => self.enqueue_all(tracks, action == entry::PLAY_NEXT),
            entry::SAVE => self.ask_where_to_save(tracks.into_iter().map(|track| track.video_id).collect()),
            entry::TAKE_OUT => self.take_out(items),
            _ => self.play_tracks(tracks),
        }
        self.unpick();
    }

    /// Açık sayfa kullanıcının kendi listesiyse kimliği
    fn editable_list(&self) -> Option<String> {
        Some(self.pages.page()?.header.as_ref()?.editable.as_ref()?.playlist_id.clone())
    }

    /// Satırlar hemen kalkar, istek geri alma süresi dolunca gider.
    pub fn take_out(&mut self, items: Vec<(Place, Item)>) {
        self.settle();
        let Some(playlist) = self.editable_list() else { return };
        let Some(address) = self.pages.visit().map(|visit| visit.address.clone()) else { return };
        let items: Vec<_> = items.into_iter().filter(|(_, item)| item.set_video_id.is_some()).collect();
        let Some(page) = self.pages.page_mut() else { return };
        for (_, gone) in &items {
            for shelf in &mut page.shelves {
                shelf.items.retain(|item| item.set_video_id != gone.set_video_id);
            }
        }
        let text = match items.len() {
            0 => return,
            1 => lang::t("Removed from the playlist"),
            count => lang::with("Songs removed from the playlist: {0}", &count.to_string()),
        };
        self.draw(false);
        self.offer_undo(text, Undo::Removal { address, playlist, items });
    }

    pub fn offer_undo(&mut self, text: String, undo: Undo) {
        self.settle();
        self.undoing = Some(undo);
        self.toast_with(text, lang::t("Undo"), UNDO);
        self.settling.start(TimerMode::SingleShot, UNDO, || core(Core::settle));
    }

    /// Bekleyen çıkarmayı siteye gönderir.
    pub fn settle(&mut self) {
        self.settling.stop();
        let Some(undo) = self.undoing.take() else { return };
        self.hide_undo();
        if let Undo::Removal { playlist, items, .. } = undo {
            let edits = removals(items);
            self.api.ask(
                move || youtube::edit_playlist(&playlist, &edits),
                |result| {
                    core(|core| match result {
                        Ok(()) => core.load_lists(),
                        Err(error) => {
                            core.reload();
                            core.change_failed(&error);
                        }
                    });
                },
            );
        }
    }

    /// Uygulama kapanırken bekleyen çıkarma yarım kalmasın.
    pub fn settle_now(&mut self) {
        if let Some(Undo::Removal { playlist, items, .. }) = self.undoing.take()
            && let Err(error) = youtube::edit_playlist(&playlist, &removals(items))
        {
            log::warn!("çıkarma gönderilemedi: {error}");
        }
    }

    fn undo(&mut self) {
        self.settling.stop();
        self.hide_undo();
        match self.undoing.take() {
            Some(Undo::Queue(queue)) => {
                // Bu arada başka bir şey çalmaya başladıysa eski sıranın yeri kalmamıştır.
                let playing = self.playback.queue.current().map(|entry| entry.id);
                let mut queue = *queue;
                if playing.is_some_and(|id| queue.select(id)) {
                    self.playback.queue = queue;
                    self.queue_changed();
                }
            }
            Some(Undo::Removal { address, items, .. }) => {
                let page = self.pages.visits.iter_mut().filter(|visit| visit.address == address);
                for page in page.filter_map(|visit| visit.page.as_mut()) {
                    for ((shelf, index), item) in items.iter().cloned() {
                        if let Some(shelf) = page.shelves.get_mut(shelf as usize) {
                            shelf.items.insert((index as usize).min(shelf.items.len()), item);
                        }
                    }
                }
                self.draw(false);
            }
            None => {}
        }
    }

    fn move_item(&mut self, shelf: i32, from: usize, to: usize) {
        let Some(playlist) = self.editable_list() else { return };
        self.settle();
        let Some(page) = self.pages.page_mut() else { return };
        let more = page.continuation.is_some();
        let Some(shelf) = page.shelves.get_mut(shelf as usize) else { return };
        // Listenin devamı gelmediyse son satırdan sonrası bilinmez; oraya bırakılmaz.
        let last = shelf.items.len().saturating_sub(1 + usize::from(more));
        let Some(edit) = moved(&mut shelf.items, from, to.min(last)) else { return };
        self.unpick();
        self.draw(false);
        self.api.ask(
            move || youtube::edit_playlist(&playlist, &[edit]),
            |result| {
                core(|core| {
                    if let Err(error) = result {
                        core.reload();
                        core.change_failed(&error);
                    }
                });
            },
        );
    }

    fn sort_menu(&mut self, shelf: i32, x: f32, y: f32) {
        let Some(sorts) = self.pages.page().and_then(|page| page.shelves.get(shelf as usize)).map(|s| &s.sorts) else {
            return;
        };
        let icons = self.ui.global::<Icons>();
        let blank = slint::Image::default();
        let entries = sorts.iter().enumerate().map(|(index, sort)| MenuEntry {
            id: index as i32,
            icon: if sort.selected { icons.get_check() } else { blank.clone() },
            label: sort.label.as_str().into(),
        });
        let entries = entries.collect();
        self.show_menu(Menu::Sort(shelf), entries, x, y);
    }

    pub fn sort_chosen(&mut self, shelf: i32, index: i32) {
        self.settle();
        let playlist = self.editable_list();
        let Some(page) = self.pages.page() else { return };
        let sort = page.shelves.get(shelf as usize).and_then(|shelf| shelf.sorts.get(index as usize)).cloned();
        let Some(sort) = sort.filter(|sort| !sort.selected) else { return };
        let request = self.pages.request;
        let work = move || match (sort.token, sort.edit, playlist) {
            (Some(token), _, _) => youtube::continuation(&token).map(Some),
            (None, Some(edit), Some(playlist)) => youtube::edit_playlist(&playlist, &[edit]).map(|()| None),
            _ => Ok(None),
        };
        self.api.ask(work, move |result| {
            core(|core| {
                if core.pages.request != request {
                    return;
                }
                match result {
                    Ok(Some(sorted)) if !sorted.shelves.is_empty() => {
                        if let Some(page) = core.pages.page_mut() {
                            page.shelves = sorted.shelves;
                            page.continuation = sorted.continuation;
                            page.after = sorted.after;
                        }
                        core.unpick();
                        core.draw(true);
                    }
                    Ok(_) => core.reload(),
                    Err(error) => core.change_failed(&error),
                }
            });
        });
    }

    /// Listenin adı, açıklaması ve gizliliği
    fn edit_page(&mut self) {
        let Some(header) = self.pages.page().and_then(|page| page.header.as_ref()) else { return };
        let Some(list) = &header.editable else { return };
        let state = self.ui.global::<Account>();
        state.set_privacy(match list.privacy {
            Privacy::Private => 0,
            Privacy::Unlisted => 1,
            Privacy::Public => 2,
        });
        state.set_list_title(header.title.as_str().into());
        state.set_list_about(header.description.as_deref().unwrap_or_default().into());
        state.set_dialog(DialogKind::Edit);
    }

    fn change_list(&mut self, title: &str, about: &str) {
        let Some(playlist) = self.editable_list().filter(|_| !title.is_empty()) else { return };
        let state = self.ui.global::<Account>();
        state.set_dialog(DialogKind::None);
        let privacy = super::account::privacy(state.get_privacy());
        if let Some(header) = self.pages.page_mut().and_then(|page| page.header.as_mut()) {
            header.title = title.into();
            header.description = Some(about.to_owned()).filter(|about| !about.is_empty());
            if let Some(list) = &mut header.editable {
                list.privacy = privacy;
            }
        }
        self.draw(false);
        let edit = PlaylistEdit::Details { title: title.into(), description: about.into(), privacy };
        self.api.ask(
            move || youtube::edit_playlist(&playlist, &[edit]),
            |result| {
                core(|core| match result {
                    Ok(()) => {
                        core.toast(lang::t("Playlist updated"));
                        core.load_lists();
                    }
                    Err(error) => {
                        core.reload();
                        core.change_failed(&error);
                    }
                });
            },
        );
    }
}

fn removals(items: Vec<(Place, Item)>) -> Vec<PlaylistEdit> {
    let edit = |(_, item): (Place, Item)| {
        Some(PlaylistEdit::Remove { video_id: item.video_id?, set_video_id: item.set_video_id? })
    };
    items.into_iter().filter_map(edit).collect()
}

/// Sırala düğmesi olan ilk raf
pub fn sorted_shelf(shelves: &[Shelf]) -> Option<(i32, &str)> {
    shelves.iter().enumerate().find_map(|(index, shelf)| {
        let chosen = shelf.sorts.iter().find(|sort| sort.selected).or(shelf.sorts.first())?;
        Some((index as i32, chosen.label.as_str()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::content::TextRun;

    fn song(title: &str, artist: &str, id: &str) -> Item {
        let run = TextRun { text: artist.into(), ..Default::default() };
        Item {
            title: title.into(),
            columns: vec![vec![run]],
            video_id: Some(id.into()),
            set_video_id: Some(format!("S{id}")),
            ..Default::default()
        }
    }

    #[test]
    fn filter_looks_at_title_and_artist_without_accents() {
        let view = |text: &str| View {
            words: plain(text).split_whitespace().map(str::to_owned).collect(),
            ..Default::default()
        };
        let item = song("Gülümse", "Sezen Aksu", "a");
        assert!(view("gulum").shows(&item) && view("aksu GÜL").shows(&item) && view("").shows(&item));
        assert!(!view("aksu tarkan").shows(&item));
    }

    #[test]
    fn moving_a_song_names_the_one_after_it() {
        let ids = |items: &[Item]| items.iter().filter_map(|item| item.video_id.clone()).collect::<String>();
        let mut items: Vec<Item> = ["a", "b", "c", "d"].map(|id| song(id, "", id)).into();
        let edit = |id: &str, before: Option<&str>| {
            Some(PlaylistEdit::Move { set_video_id: id.into(), before: before.map(str::to_owned) })
        };
        assert_eq!(moved(&mut items, 0, 2), edit("Sa", Some("Sd")));
        assert_eq!(ids(&items), "bcad");
        assert_eq!(moved(&mut items, 2, 0), edit("Sa", Some("Sb")));
        assert_eq!(moved(&mut items, 0, 3), edit("Sa", None));
        assert_eq!(ids(&items), "bcda");
        assert_eq!((moved(&mut items, 1, 1), moved(&mut items, 0, 9)), (None, None));
    }
}
