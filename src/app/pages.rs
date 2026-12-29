//! Sayfalar: gezinme, arama ve YouTube Music içeriğinin ekrandaki şeritlere çevrilmesi.

use std::rc::Rc;
use std::time::Duration;

use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

use super::lists::{self, View};
use super::{COVERS, Core, Menu, core, explain};
use crate::net;
use crate::youtube::content::{
    Credit, Item, ItemKind, LikeStatus, Page, PageHeader, PlayTarget, QueueTrack, Shelf, ShelfLayout, Suggestions,
    TextRun,
};
use crate::youtube::{self, EXPLORE, HISTORY, HOME, LIBRARY, account};
use crate::{App, Block, BlockKind, CardData, ChipData, Icons, MenuEntry, Page as PageState, Shape, Shell, lang};

#[derive(Debug, Clone, PartialEq)]
pub enum Address {
    Browse { id: String, params: Option<String> },
    Search { query: String, params: Option<String> },
}

pub struct Visit {
    pub address: Address,
    section: i32,
    scroll: f32,
    pub page: Option<Page>,
}

pub struct Pages {
    pub blocks: Rc<VecModel<Block>>,
    pub visits: Vec<Visit>,
    pub view: View,
    current: usize,
    /// Eski isteğin geç gelen yanıtı yeni sayfayı bozmasın.
    pub request: u64,
    columns: usize,
    loading_more: bool,
    suggesting: Timer,
    /// Arama kutusunun altında duran öneriler
    suggested: Suggestions,
    /// Önerilerin istendiği yazı
    suggested_for: String,
    /// Çalan ekranındaki "Benzer" sekmesi
    related: Option<Page>,
}

/// "Benzer" sekmesindeki kartların raf numarası buradan başlar.
const RELATED: i32 = 1000;
/// Arama önerilerindeki şarkı ve sanatçıların raf numarası.
const SUGGESTED: i32 = 2000;
/// Öneriler ekrana sığsın: doğrudan açılanların yanında daha az arama metni gösterilir.
const TEXTS: usize = 9;
const TEXTS_WITH_ITEMS: usize = 4;
const SUGGESTED_ITEMS: usize = 6;
const VISITS: usize = 30;
const SEARCHES: usize = 12;

pub mod entry {
    pub const PLAY_NEXT: i32 = 1;
    pub const ADD_TO_QUEUE: i32 = 2;
    pub const MIX: i32 = 3;
    pub const ARTIST: i32 = 4;
    pub const ALBUM: i32 = 5;
    pub const SHARE: i32 = 6;
    pub const REMOVE: i32 = 7;
    pub const LIKE: i32 = 8;
    pub const UNLIKE: i32 = 9;
    pub const SAVE: i32 = 10;
    pub const TAKE_OUT: i32 = 11;
    pub const SLEEP: i32 = 12;
    pub const LOOP: i32 = 13;
    pub const PICK: i32 = 14;
}

impl Pages {
    pub fn new(blocks: Rc<VecModel<Block>>) -> Self {
        Self {
            blocks,
            visits: Vec::new(),
            view: View::default(),
            current: 0,
            request: 0,
            columns: 4,
            loading_more: false,
            suggesting: Timer::default(),
            suggested: Suggestions::default(),
            suggested_for: String::new(),
            related: None,
        }
    }

    pub fn visit(&self) -> Option<&Visit> {
        self.visits.get(self.current)
    }

    pub fn page(&self) -> Option<&Page> {
        self.visit()?.page.as_ref()
    }

    pub fn page_mut(&mut self) -> Option<&mut Page> {
        self.visits.get_mut(self.current)?.page.as_mut()
    }

    pub fn item(&self, shelf: i32, index: i32) -> Option<&Item> {
        if shelf == SUGGESTED {
            return self.suggested.items.get(index as usize);
        }
        let page = if shelf >= RELATED { self.related.as_ref()? } else { self.page()? };
        page.shelves.get((shelf % RELATED) as usize)?.items.get(index as usize)
    }

    /// Şarkının içinde durduğu sayfa; önerilerin ve "Benzer" sekmesinin arkadaki sayfayla ilgisi yoktur.
    fn around(&self, shelf: i32) -> Option<&Page> {
        self.page().filter(|_| shelf < RELATED)
    }
}

pub fn connect(ui: &App) {
    let state = ui.global::<PageState>();
    state.on_open_section(|section| core(|core| core.open_section(section)));
    state.on_back(|| core(|core| core.travel(-1)));
    state.on_forward(|| core(|core| core.travel(1)));
    state.on_reload(|| core(Core::reload));
    state.on_chip(|index| core(|core| core.choose_chip(index)));
    state.on_open(|shelf, index| core(|core| core.open_item(shelf, index)));
    state.on_play(|shelf, index| core(|core| core.play_item(shelf, index)));
    state.on_more(|shelf| core(|core| core.open_more(shelf)));
    state.on_play_page(|which| core(|core| core.play_page(which)));
    state.on_keep_page(|| core(Core::keep_page));
    state.on_delete_page(|| core(Core::delete_page));
    state.on_columns_changed(|columns| core(|core| core.set_columns(columns)));
    // Şerit çizilirken çağrılır; model o sırada değiştirilemez.
    state.on_load_more(|| Timer::single_shot(Duration::ZERO, || core(Core::load_more)));
    state.on_typed(|text| core(|core| core.suggest(&text)));
    state.on_search(|text| core(|core| core.search(&text)));
    state.on_forget_search(|text| {
        core(|core| {
            core.settings.searches.retain(|old| *old != text.as_str());
            core.save_settings();
            core.suggest(core.ui.global::<PageState>().get_query().as_str());
        });
    });
    state.on_item_menu(|shelf, index, x, y| core(|core| core.item_menu(shelf, index, x, y)));
    ui.global::<Shell>().on_menu_chosen(|id| core(|core| core.menu_chosen(id)));
}

impl Core {
    pub fn open_section(&mut self, section: i32) {
        let id = match section {
            1 => EXPLORE,
            2 => LIBRARY,
            4 => HISTORY,
            _ => HOME,
        };
        self.close_panels();
        self.go(Address::Browse { id: id.into(), params: None }, section);
    }

    pub fn browse(&mut self, id: &str, params: Option<String>) {
        self.close_panels();
        self.go(Address::Browse { id: id.into(), params }, -1);
    }

    fn close_panels(&self) {
        let shell = self.ui.global::<Shell>();
        shell.set_player_open(false);
        shell.set_settings_open(false);
        self.leave_search();
    }

    /// Arama kutusunu bırakır; öneriler kapanır.
    fn leave_search(&self) {
        let state = self.ui.global::<PageState>();
        state.set_search_left(state.get_search_left() ^ 1);
    }

    pub fn search(&mut self, query: &str) {
        let query = query.trim().to_owned();
        if query.is_empty() {
            return;
        }
        if crate::spotify::link(&query).is_some() {
            return self.open_import(&query);
        }
        self.settings.searches.retain(|old| *old != query);
        self.settings.searches.insert(0, query.clone());
        self.settings.searches.truncate(SEARCHES);
        self.save_settings();
        self.ui.global::<PageState>().set_query(query.as_str().into());
        self.close_panels();
        self.go(Address::Search { query, params: None }, 3);
    }

    fn remember_scroll(&mut self) {
        let scroll = self.ui.global::<PageState>().get_scroll();
        let current = self.pages.current;
        if let Some(visit) = self.pages.visits.get_mut(current) {
            visit.scroll = scroll;
        }
    }

    fn go(&mut self, address: Address, section: i32) {
        self.remember_scroll();
        // Aynı yere yeniden gidilirse geçmiş şişmez.
        if self.pages.visit().is_none_or(|visit| visit.address != address) {
            self.pages.visits.truncate(self.pages.current + 1);
            self.pages.visits.push(Visit { address, section, scroll: 0.0, page: None });
            if self.pages.visits.len() > VISITS {
                self.pages.visits.remove(0);
            }
            self.pages.current = self.pages.visits.len() - 1;
        } else if let Some(visit) = self.pages.visits.last_mut() {
            visit.scroll = 0.0;
        }
        self.show_visit();
    }

    pub fn travel(&mut self, step: isize) {
        // Şarkı ekranı ve ayarlar sayfanın üstünde durur; geri düğmesi önce en üsttekini kapatır.
        let shell = self.ui.global::<Shell>();
        if step < 0 && shell.get_player_open() {
            return shell.set_player_open(false);
        }
        if step < 0 && shell.get_settings_open() {
            return self.close_panels();
        }
        let Some(target) = self.pages.current.checked_add_signed(step) else { return };
        if target < self.pages.visits.len() {
            self.close_panels();
            self.remember_scroll();
            self.pages.current = target;
            self.show_visit();
        }
    }

    pub fn reload(&mut self) {
        COVERS.with(|covers| {
            if let Some(covers) = covers.borrow_mut().as_mut() {
                covers.forget_failures();
            }
        });
        let current = self.pages.current;
        if let Some(visit) = self.pages.visits.get_mut(current) {
            visit.page = None;
            visit.scroll = 0.0;
        }
        self.show_visit();
    }

    /// Dil değişti: saklanan sayfalar eski dilde kaldı.
    pub fn forget_pages(&mut self) {
        for visit in &mut self.pages.visits {
            visit.page = None;
        }
        self.show_visit();
    }

    fn show_visit(&mut self) {
        let Some(visit) = self.pages.visit() else { return };
        let state = self.ui.global::<PageState>();
        state.set_section(visit.section);
        state.set_can_back(self.pages.current > 0);
        state.set_can_forward(self.pages.current + 1 < self.pages.visits.len());
        state.set_error(SharedString::new());
        if let Address::Search { query, .. } = &visit.address {
            state.set_query(query.as_str().into());
        }
        let (address, ready, section) = (visit.address.clone(), visit.page.is_some(), visit.section);
        self.reset_view();
        let state = self.ui.global::<PageState>();
        self.pages.request += 1;
        self.pages.loading_more = false;
        if ready {
            state.set_loading(false);
            self.draw(true);
            return;
        }
        // Kitaplık oturum ister; o sayfanın yerinde oturum açma düğmesi durur.
        if section == 2 && !account::signed_in() {
            self.pages.blocks.set_vec(Vec::new());
            state.set_chips(ModelRc::default());
            return state.set_loading(false);
        }
        state.set_loading(true);
        // Süzgeç değişince eski satırlar yenisi gelene kadar durur, ekran boşalmaz.
        if !matches!(&address, Address::Search { params: Some(_), .. }) {
            self.pages.blocks.set_vec(Vec::new());
            state.set_chips(ModelRc::default());
        }
        let request = self.pages.request;
        self.api.ask(move || fetch(&address), move |result| core(|core| core.page_arrived(request, result)));
    }

    fn page_arrived(&mut self, request: u64, result: net::Result<Page>) {
        if request != self.pages.request {
            return;
        }
        self.notice_expiry();
        let state = self.ui.global::<PageState>();
        state.set_loading(false);
        match result {
            Ok(page) => {
                log::info!("sayfa geldi, açılıştan beri {} ms", self.launched.elapsed().as_millis());
                let current = self.pages.current;
                if let Some(visit) = self.pages.visits.get_mut(current) {
                    visit.page = Some(page);
                }
                self.draw(true);
            }
            Err(error) => {
                log::warn!("sayfa alınamadı: {error}");
                self.pages.blocks.set_vec(Vec::new());
                state.set_error(explain(&error).into());
            }
        }
    }

    /// Sayfayı şeritlere çevirir. `whole` yalnızca yeni bir sayfa açılınca kaydırma yerini de kurar.
    pub fn draw(&mut self, whole: bool) {
        let Some(visit) = self.pages.visit() else { return };
        let Some(page) = &visit.page else { return };
        let searched = matches!(visit.address, Address::Search { .. });
        let state = self.ui.global::<PageState>();
        let chips: Vec<ChipData> = page
            .chips
            .iter()
            .map(|chip| ChipData { label: chip.label.as_str().into(), selected: chip.selected })
            .collect();
        state.set_chips(ModelRc::new(VecModel::from(chips)));
        let mut blocks = blocks(page, self.pages.columns, 0, &self.pages.view);
        if blocks.is_empty() {
            blocks.push(Block {
                kind: BlockKind::Note,
                title: lang::t(if searched || self.pages.view.filtering() {
                    "No results found"
                } else {
                    "Nothing to show here"
                })
                .into(),
                ..Default::default()
            });
        }
        if whole {
            state.set_scroll(0.0);
            self.pages.blocks.set_vec(blocks);
            // Şeritlerin boyu bir sonraki turda belli olur.
            let scroll = visit.scroll;
            if scroll < 0.0 {
                Timer::single_shot(Duration::from_millis(1), move || {
                    core(|core| core.ui.global::<PageState>().set_scroll(scroll));
                });
            }
            return;
        }
        // Devamı gelen sayfada baştaki şeritler yeniden kurulmaz.
        let same = self.pages.blocks.iter().zip(&blocks).take_while(|(old, new)| similar(old, new)).count();
        while self.pages.blocks.row_count() > same {
            self.pages.blocks.remove(self.pages.blocks.row_count() - 1);
        }
        self.pages.blocks.extend(blocks.into_iter().skip(same));
        self.count_found();
    }

    fn set_columns(&mut self, columns: i32) {
        let columns = columns.max(1) as usize;
        if columns != self.pages.columns {
            self.pages.columns = columns;
            if self.pages.page().is_some_and(|page| page.shelves.iter().any(|s| s.layout == ShelfLayout::Grid)) {
                self.draw(false);
            }
        }
    }

    pub fn load_more(&mut self) {
        if self.pages.loading_more {
            return;
        }
        let Some(token) = self.pages.page().and_then(|page| page.continuation.clone()) else { return };
        self.pages.loading_more = true;
        let request = self.pages.request;
        let ask = move || net::retry(2, || youtube::continuation(&token));
        self.api.ask(ask, move |result| core(|core| core.more_arrived(request, result)));
    }

    fn more_arrived(&mut self, request: u64, result: net::Result<Page>) {
        if request != self.pages.request {
            return;
        }
        self.pages.loading_more = false;
        let current = self.pages.current;
        let Some(page) = self.pages.visits.get_mut(current).and_then(|visit| visit.page.as_mut()) else { return };
        match result {
            Ok(more) => append(page, more),
            Err(error) => {
                log::warn!("devamı alınamadı: {error}");
                page.continuation = None;
                self.toast(lang::t("Couldn't load more"));
            }
        }
        self.draw(false);
        self.fill_filter();
    }

    fn choose_chip(&mut self, index: i32) {
        let Some(visit) = self.pages.visit() else { return };
        let Some(page) = &visit.page else { return };
        let Some(chip) = page.chips.get(index as usize) else { return };
        let (selected, chip_params) = (chip.selected, chip.params.clone());
        let section = visit.section;
        let mut address = visit.address.clone();
        // Seçili süzgece yeniden basmak onu kaldırır.
        match &mut address {
            Address::Browse { params, .. } | Address::Search { params, .. } => {
                *params = (!selected).then_some(chip_params);
            }
        }
        self.go(address, section);
    }

    fn open_item(&mut self, shelf: i32, index: i32) {
        let Some(item) = self.pages.item(shelf, index) else { return };
        if item.video_id.is_some() {
            if shelf == SUGGESTED {
                self.leave_search();
            }
            self.play_item(shelf, index);
        } else if let Some(link) = item.link.clone() {
            self.browse(&link.browse_id, link.params);
        }
    }

    fn open_more(&mut self, shelf: i32) {
        let found = if shelf >= RELATED { self.pages.related.as_ref() } else { self.pages.page() };
        let Some(shelf) = found.and_then(|page| page.shelves.get((shelf % RELATED) as usize)) else { return };
        if let Some(link) = shelf.more.clone() {
            self.browse(&link.browse_id, link.params);
        } else if let Some(target) = shelf.play_all.clone() {
            self.play(target, None);
        }
    }

    fn play_item(&mut self, shelf: i32, index: i32) {
        let Some(item) = self.pages.item(shelf, index) else { return };
        let page = self.pages.around(shelf);
        let seed = track_of(item, page);
        // Listenin içindeki şarkı, listenin geri kalanıyla birlikte çalar.
        let list = page.and_then(|page| page.header.as_ref()?.play.as_ref()?.playlist_id.clone());
        let list = list.filter(|_| item.video_id.is_some());
        let target = PlayTarget {
            video_id: item.video_id.clone(),
            playlist_id: item.playlist_id.clone().or(list),
            params: None,
            video_type: item.video_type.clone(),
        };
        if target.video_id.is_none() && target.playlist_id.is_none() {
            self.play_linked(item.clone());
            return;
        }
        self.play(target, seed);
    }

    /// Sayfadaki ilk şarkı; yalnızca sessiz denemede kullanılır.
    pub fn play_first(&mut self) {
        let shelves = self.pages.page().map(|page| page.shelves.as_slice()).unwrap_or_default();
        let found = shelves
            .iter()
            .enumerate()
            .find_map(|(shelf, content)| Some((shelf, content.items.iter().position(|item| item.video_id.is_some())?)));
        match found {
            Some((shelf, index)) => self.play_item(shelf as i32, index as i32),
            None => log::warn!("deneme: sayfada şarkı yok"),
        }
    }

    /// Oynat düğmesi hedefini taşımayan albüm ve listeler: önce sayfası sorulur.
    fn play_linked(&mut self, item: Item) {
        let Some(link) = item.link else { return };
        let ask = move || youtube::page(&link.browse_id, link.params.as_deref());
        self.api.ask(ask, |result| {
            core(|core| match result {
                Ok(page) => {
                    let header = page.header.unwrap_or_default();
                    if let Some(target) = header.play.or(header.shuffle).or(header.radio) {
                        core.play(target, None);
                    }
                }
                Err(error) => core.toast(explain(&error)),
            });
        });
    }

    fn play_page(&mut self, which: i32) {
        let Some(header) = self.pages.page().and_then(|page| page.header.as_ref()) else { return };
        let target = match which {
            1 => &header.shuffle,
            2 => &header.radio,
            _ => &header.play,
        };
        if let Some(target) = target.clone() {
            self.play(target, None);
        }
    }

    fn header_mut(&mut self) -> Option<&mut PageHeader> {
        self.pages.page_mut()?.header.as_mut()
    }

    /// Albüm ya da listeyi kitaplığa alır, sanatçıya abone olur; açıksa geri alır.
    fn keep_page(&mut self) {
        let Some(header) = self.header_mut() else { return };
        let Some(on) = toggle_kept(header) else { return };
        let (subscription, library) = (header.subscription.clone(), header.library.clone());
        self.draw(false);
        let work = move || match (subscription, library) {
            (Some(subscription), _) => youtube::subscribe(&subscription.channel_id, on),
            (None, Some(library)) => youtube::save_list(&library.playlist_id, on),
            (None, None) => Ok(()),
        };
        let request = self.pages.request;
        self.api.ask(work, move |result| {
            core(|core| match result {
                Ok(()) => core.load_lists(),
                Err(error) => {
                    if core.pages.request == request
                        && let Some(header) = core.header_mut()
                    {
                        toggle_kept(header);
                        core.draw(false);
                    }
                    core.change_failed(&error);
                }
            });
        });
    }

    fn delete_page(&mut self) {
        let Some(header) = self.header_mut() else { return };
        if let Some(list) = &header.editable {
            let (id, title) = (list.playlist_id.clone(), header.title.clone());
            self.ask_to_delete(id, &title);
        }
    }

    fn suggest(&mut self, text: &str) {
        let text = text.trim().to_owned();
        if text.is_empty() {
            self.pages.suggesting.stop();
            return self.show_suggestions(&text, Suggestions::default());
        }
        // Yazmaya devam edilirken eldekiler yenileri gelene kadar durur; liste her harfte boşalıp dolmaz.
        let old = self.pages.suggested_for.as_str();
        let going_on = !old.is_empty() && (text.starts_with(old) || old.starts_with(&text));
        let kept = if going_on { self.pages.suggested.clone() } else { Suggestions::default() };
        self.show_suggestions(&text, kept);
        self.pages.suggesting.start(TimerMode::SingleShot, Duration::from_millis(130), move || {
            let text = text.clone();
            core(|core| {
                let query = text.clone();
                core.api.ask(
                    move || youtube::suggestions(&query),
                    move |result| {
                        super::core(|core| {
                            // Yazı bu arada değiştiyse eski öneriler gösterilmez.
                            if core.ui.global::<PageState>().get_query().trim() == text {
                                core.show_suggestions(&text, result.unwrap_or_default());
                            }
                        });
                    },
                );
            });
        });
    }

    fn show_suggestions(&mut self, typed: &str, found: Suggestions) {
        self.pages.suggested = found;
        self.pages.suggested_for = typed.into();
        let (texts, recent) = texts(typed, &self.settings.searches, &self.pages.suggested);
        let items = self.pages.suggested.items.iter().take(SUGGESTED_ITEMS).enumerate();
        let cards = items.map(|(index, item)| {
            let card = card(item, SUGGESTED, index as i32);
            CardData { shape: if card.shape == Shape::Circle { Shape::Circle } else { Shape::Rounded }, ..card }
        });
        let state = self.ui.global::<PageState>();
        state.set_suggested(ModelRc::new(VecModel::from(cards.collect::<Vec<_>>())));
        state.set_recent_count(recent as i32);
        state.set_suggestions(ModelRc::new(VecModel::from(texts)));
    }

    fn item_menu(&mut self, shelf: i32, index: i32, x: f32, y: f32) {
        let Some(item) = self.pages.item(shelf, index).cloned() else { return };
        let listed = self
            .pages
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::Track && (block.item.shelf, block.item.index) == (shelf, index));
        let place = listed.then_some((shelf, index));
        let icons = self.ui.global::<Icons>();
        let track = item.video_id.is_some();
        let mut entries = Vec::new();
        let mut add = |id, icon, label| entries.push(MenuEntry { id, icon, label: lang::t(label).into() });
        if track {
            add(entry::PLAY_NEXT, icons.get_play_next(), "Play next");
            add(entry::ADD_TO_QUEUE, icons.get_queue_add(), "Add to queue");
        }
        if track || item.playlist_id.is_some() {
            add(entry::MIX, icons.get_radio(), "Start mix");
        }
        if track && account::signed_in() {
            if item.like == Some(LikeStatus::Like) {
                add(entry::UNLIKE, icons.get_like_fill(), "Remove from liked songs");
            } else {
                add(entry::LIKE, icons.get_like(), "Like");
            }
            add(entry::SAVE, icons.get_queue_add(), "Save to playlist");
            if place.is_some() {
                add(entry::PICK, icons.get_check(), "Select");
            }
            let own = self.pages.page().and_then(|page| page.header.as_ref()).is_some_and(|h| h.editable.is_some());
            if own && item.set_video_id.is_some() {
                add(entry::TAKE_OUT, icons.get_remove(), "Remove from this playlist");
            }
        }
        if credit(&item, &["UC", "MPLAUC"]).is_some() {
            add(entry::ARTIST, icons.get_person(), "Go to artist");
        }
        if credit(&item, &["MPREb_"]).is_some() {
            add(entry::ALBUM, icons.get_album(), "Go to album");
        }
        if share_link(&item).is_some() {
            add(entry::SHARE, icons.get_share(), "Copy link");
        }
        if !entries.is_empty() {
            self.show_menu(Menu::Item((shelf, index), Box::new(item)), entries, x, y);
        }
    }

    pub fn track_menu(&mut self, id: Option<u64>, x: f32, y: f32) {
        let icons = self.ui.global::<Icons>();
        let current = self.playback.queue.current().map(|entry| entry.id);
        let Some(id) = id.or(current) else { return };
        let Some(found) = self.playback.queue.entries().iter().find(|entry| entry.id == id) else { return };
        let track = &found.track;
        let mut entries = Vec::new();
        let mut add = |id, icon, label| entries.push(MenuEntry { id, icon, label: lang::t(label).into() });
        if Some(id) != current {
            add(entry::PLAY_NEXT, icons.get_play_next(), "Play next");
        }
        add(entry::MIX, icons.get_radio(), "Start mix");
        if account::signed_in() {
            add(entry::SAVE, icons.get_queue_add(), "Save to playlist");
        }
        if track.artists.iter().any(|artist| artist.browse_id.is_some()) {
            add(entry::ARTIST, icons.get_person(), "Go to artist");
        }
        if track.album.as_ref().is_some_and(|album| album.browse_id.is_some()) {
            add(entry::ALBUM, icons.get_album(), "Go to album");
        }
        add(entry::SHARE, icons.get_share(), "Copy link");
        if Some(id) != current {
            add(entry::REMOVE, icons.get_remove(), "Remove from queue");
        } else {
            add(entry::LOOP, icons.get_repeat(), self.loop_label());
            add(entry::SLEEP, icons.get_sleep(), "Sleep timer");
        }
        self.menu_place = (x, y);
        self.show_menu(Menu::Queued(id), entries, x, y);
    }

    fn menu_chosen(&mut self, id: i32) {
        match self.menu.take() {
            Some(Menu::Item(place, item)) => self.item_action(id, place, *item),
            Some(Menu::Sort(shelf)) => self.sort_chosen(shelf, id),
            Some(Menu::Queued(song)) => self.queue_action(id, song),
            Some(Menu::Account) => self.account_action(id),
            Some(Menu::Sleep) => self.sleep_chosen(id),
            None => {}
        }
    }

    fn item_action(&mut self, id: i32, place: (i32, i32), item: Item) {
        match id {
            entry::PICK => self.pick(place, false),
            entry::PLAY_NEXT | entry::ADD_TO_QUEUE => {
                if let Some(track) = track_of(&item, self.pages.around(place.0)) {
                    self.enqueue(track, id == entry::PLAY_NEXT);
                }
            }
            entry::MIX => {
                let playlist_id = match (&item.video_id, &item.playlist_id) {
                    (Some(video), _) => Some(format!("RDAMVM{video}")),
                    (None, Some(list)) => Some(format!("RDAMPL{list}")),
                    (None, None) => None,
                };
                let target = PlayTarget { playlist_id, video_id: item.video_id.clone(), ..Default::default() };
                let seed = track_of(&item, self.pages.around(place.0));
                self.play(target, seed);
            }
            entry::ARTIST | entry::ALBUM => {
                let prefixes: &[&str] = if id == entry::ARTIST { &["UC", "MPLAUC"] } else { &["MPREb_"] };
                if let Some(link) = credit(&item, prefixes).and_then(|run| run.browse_id.clone()) {
                    self.browse(&link, None);
                }
            }
            entry::LIKE | entry::UNLIKE => {
                if let Some(video) = item.video_id {
                    let status = if id == entry::LIKE { LikeStatus::Like } else { LikeStatus::Indifferent };
                    self.rate_song(video, status);
                }
            }
            entry::SAVE => {
                if let Some(video) = item.video_id {
                    self.ask_where_to_save(vec![video]);
                }
            }
            entry::TAKE_OUT => self.take_out(vec![(place, item)]),
            entry::SHARE => {
                if let Some(link) = share_link(&item) {
                    self.copy(link, lang::t("Link copied"));
                }
            }
            _ => {}
        }
    }

    fn queue_action(&mut self, id: i32, song: u64) {
        let entries = self.playback.queue.entries();
        let Some(track) = entries.iter().find(|entry| entry.id == song).map(|entry| entry.track.clone()) else {
            return;
        };
        match id {
            entry::PLAY_NEXT => {
                let to = self.playback.queue.index() + 1;
                self.move_in_queue(song, to);
            }
            entry::REMOVE => self.remove_from_queue(song),
            entry::SAVE => self.ask_where_to_save(vec![track.video_id]),
            entry::MIX => {
                let playlist_id = Some(format!("RDAMVM{}", track.video_id));
                let target = PlayTarget { video_id: Some(track.video_id.clone()), playlist_id, ..Default::default() };
                self.play(target, Some(track));
            }
            entry::ARTIST => {
                if let Some(link) = track.artists.iter().find_map(|artist| artist.browse_id.clone()) {
                    self.browse(&link, None);
                }
            }
            entry::ALBUM => {
                if let Some(link) = track.album.and_then(|album| album.browse_id) {
                    self.browse(&link, None);
                }
            }
            entry::SHARE => {
                self.copy(format!("https://music.youtube.com/watch?v={}", track.video_id), lang::t("Link copied"));
            }
            entry::LOOP => self.mark_loop(),
            entry::SLEEP => {
                let (x, y) = self.menu_place;
                self.sleep_menu(x, y);
            }
            _ => {}
        }
    }

    pub fn show_related(&mut self, page: Option<Page>) {
        let blocks = page.as_ref().map(|page| blocks(page, 3, RELATED, &View::default())).unwrap_or_default();
        self.pages.related = page;
        self.now().set_related(ModelRc::new(VecModel::from(blocks)));
    }
}

/// Gösterilecek arama metinleri: önce kullanıcının eski aramaları (sayısıyla), sonra önerilenler.
fn texts(typed: &str, searches: &[String], found: &Suggestions) -> (Vec<SharedString>, usize) {
    let matching = |old: &&String| typed.is_empty() || old.to_lowercase().starts_with(&typed.to_lowercase());
    let (recent, limit) = match (typed.is_empty(), found.items.is_empty()) {
        (true, _) => (8, 8),
        (false, true) => (3, TEXTS),
        (false, false) => (2, TEXTS_WITH_ITEMS),
    };
    let recent: Vec<&String> = searches.iter().filter(matching).take(recent).collect();
    let fresh = found.texts.iter().filter(|text| !recent.contains(text));
    (recent.iter().copied().chain(fresh).take(limit).map(SharedString::from).collect(), recent.len())
}

fn fetch(address: &Address) -> net::Result<Page> {
    match address {
        Address::Browse { id, params } => youtube::page(id, params.as_deref()),
        Address::Search { query, params } => youtube::search(query, params.as_deref()),
    }
}

/// Sayfanın devamını ekler. Süren liste kendi rafına, yeni raflar sona gider.
fn append(page: &mut Page, more: Page) {
    page.continuation = more.continuation.or_else(|| page.after.take());
    for shelf in more.shelves {
        match page.shelves.last_mut() {
            Some(last) if shelf.title.is_none() && last.layout == shelf.layout => last.items.extend(shelf.items),
            _ => page.shelves.push(shelf),
        }
    }
}

fn kept(header: &PageHeader) -> Option<bool> {
    let subscribed = header.subscription.as_ref().map(|subscription| subscription.subscribed);
    subscribed.or(header.library.as_ref().map(|library| library.saved))
}

fn toggle_kept(header: &mut PageHeader) -> Option<bool> {
    let on = match (&mut header.subscription, &mut header.library) {
        (Some(subscription), _) => &mut subscription.subscribed,
        (None, Some(library)) => &mut library.saved,
        (None, None) => return None,
    };
    *on = !*on;
    Some(*on)
}

fn similar(old: &Block, new: &Block) -> bool {
    old.kind == new.kind
        && old.kept == new.kept
        && old.own == new.own
        && old.sort == new.sort
        && old.detail == new.detail
        && old.title == new.title
        && old.shelf == new.shelf
        && old.item == new.item
        && old.items.row_count() == new.items.row_count()
}

fn blocks(page: &Page, columns: usize, offset: i32, view: &View) -> Vec<Block> {
    let mut blocks = Vec::new();
    if let Some(header) = page.header.as_ref().filter(|header| !header.title.is_empty() && !view.filtering()) {
        let artist = header.kind == ItemKind::Artist;
        let line = |runs: &[TextRun]| runs.iter().map(|run| run.text.as_str()).collect::<String>();
        let parts = [line(&header.subtitle), line(&header.second_subtitle)];
        let text = parts.iter().filter(|part| !part.is_empty()).cloned().collect::<Vec<_>>().join(" • ");
        let bare = header.thumbnail.is_none() && header.play.is_none() && header.shuffle.is_none();
        blocks.push(Block {
            kind: if bare {
                BlockKind::Title
            } else if artist {
                BlockKind::Artist
            } else {
                BlockKind::Hero
            },
            title: header.title.as_str().into(),
            over: if bare { SharedString::new() } else { line(&header.strapline).into() },
            text: text.into(),
            detail: if bare { SharedString::new() } else { header.description.as_deref().unwrap_or_default().into() },
            cover: header.thumbnail.as_deref().unwrap_or_default().into(),
            more: !bare && header.play.is_some(),
            shuffle: header.shuffle.is_some(),
            radio: header.radio.is_some(),
            kept: if account::signed_in() && header.editable.is_none() {
                kept(header).map_or(0, |on| 1 + i32::from(on))
            } else {
                0
            },
            own: header.editable.is_some(),
            sort: lists::sorted_shelf(&page.shelves).map(|(_, label)| label).unwrap_or_default().into(),
            shelf: lists::sorted_shelf(&page.shelves).map_or(0, |(shelf, _)| shelf),
            ..Default::default()
        });
    }
    for (number, shelf) in page.shelves.iter().enumerate() {
        let start = blocks.len();
        add_shelf(&mut blocks, shelf, offset + number as i32, columns, view);
        // Elle sıralanabilen satırların tutamağı olur.
        let own = page.header.as_ref().is_some_and(|header| header.editable.is_some());
        if own && !view.filtering() && lists::movable(shelf) {
            blocks[start..].iter_mut().for_each(|block| block.own = true);
        }
    }
    if page.continuation.is_some() {
        blocks.push(Block { kind: BlockKind::Loading, ..Default::default() });
    } else if !blocks.is_empty() {
        blocks.push(Block { kind: BlockKind::Gap, ..Default::default() });
    }
    blocks
}

fn add_shelf(blocks: &mut Vec<Block>, shelf: &Shelf, number: i32, columns: usize, view: &View) {
    if view.filtering() && !shelf.items.iter().any(|item| view.shows(item)) {
        return;
    }
    if let Some(title) = &shelf.title {
        let more = shelf.more.is_some() || shelf.play_all.is_some();
        blocks.push(Block {
            kind: BlockKind::Title,
            title: title.as_str().into(),
            over: shelf.strapline.as_deref().unwrap_or_default().into(),
            detail: shelf.more_label.clone().unwrap_or_else(|| lang::t("More")).into(),
            more,
            shelf: number,
            ..Default::default()
        });
    }
    let listed = matches!(shelf.layout, ShelfLayout::List | ShelfLayout::RowCarousel | ShelfLayout::TopResult);
    let shown = shelf.items.iter().enumerate().filter(|(_, item)| view.shows(item));
    let cards = shown.map(|(index, item)| CardData {
        picked: view.picked((number, index as i32)),
        ..card(item, number, index as i32)
    });
    let mut cards: Vec<CardData> = cards.collect();
    // Alt alta satırlarda klip ve şarkı kapakları aynı hizada dursun diye hepsi karedir.
    let first = usize::from(shelf.layout == ShelfLayout::TopResult);
    for card in cards.iter_mut().skip(first).filter(|card| listed && card.shape == Shape::Wide) {
        card.shape = Shape::Rounded;
    }
    let strip = |kind, cards: Vec<CardData>| Block {
        kind,
        shallow: cards.iter().all(|card| card.shape == Shape::Wide),
        shelf: number,
        items: ModelRc::new(VecModel::from(cards)),
        ..Default::default()
    };
    let single = |kind, card: CardData| Block { kind, shelf: number, item: card, ..Default::default() };
    if shelf.items.first().is_some_and(|item| item.kind == ItemKind::Button) {
        let shown = if shelf.layout == ShelfLayout::Grid { cards.len() } else { cards.len().min(12) };
        blocks.extend(cards[..shown].chunks(4).map(|row| strip(BlockKind::Buttons, row.to_vec())));
        return;
    }
    match shelf.layout {
        ShelfLayout::Carousel | ShelfLayout::SpeedDial => blocks.push(strip(BlockKind::Cards, cards)),
        ShelfLayout::RowCarousel => blocks.push(strip(BlockKind::Rows, cards)),
        ShelfLayout::Grid => {
            blocks.extend(cards.chunks(columns.max(1)).map(|row| strip(BlockKind::Grid, row.to_vec())));
        }
        ShelfLayout::List => blocks.extend(cards.into_iter().map(|card| single(BlockKind::Track, card))),
        ShelfLayout::TopResult => blocks.extend(
            cards
                .into_iter()
                .enumerate()
                .map(|(index, card)| single(if index == 0 { BlockKind::Top } else { BlockKind::Track }, card)),
        ),
    }
}

fn card(item: &Item, shelf: i32, index: i32) -> CardData {
    let columns: Vec<String> =
        item.columns.iter().map(|runs| runs.iter().map(|run| run.text.as_str()).collect()).collect();
    let track = item.video_id.is_some();
    let playable = track || matches!(item.kind, ItemKind::Album | ItemKind::Playlist);
    CardData {
        shelf,
        index,
        title: item.title.as_str().into(),
        subtitle: columns.join(" • ").into(),
        cover: item.thumbnail.as_deref().unwrap_or_default().into(),
        shape: shape(item),
        playable,
        track,
        duration: item.duration.as_deref().unwrap_or_default().into(),
        number: item.index.as_deref().unwrap_or_default().into(),
        explicit: item.explicit,
        video_id: item.video_id.as_deref().unwrap_or_default().into(),
        color: item.color.as_deref().and_then(hex).unwrap_or_default(),
        picked: false,
    }
}

fn shape(item: &Item) -> Shape {
    let video = item.thumbnail.as_deref().is_some_and(|url| url.contains("ytimg.com/vi"));
    match item.kind {
        ItemKind::Artist => Shape::Circle,
        _ if video && item.video_id.is_some() => Shape::Wide,
        _ => Shape::Rounded,
    }
}

fn hex(text: &str) -> Option<Color> {
    u32::from_str_radix(text.strip_prefix('#')?, 16).ok().map(|value| Color::from_argb_encoded(value | 0xff00_0000))
}

fn credit<'a>(item: &'a Item, prefixes: &[&str]) -> Option<&'a TextRun> {
    item.columns
        .iter()
        .flatten()
        .find(|run| run.browse_id.as_ref().is_some_and(|id| prefixes.iter().any(|prefix| id.starts_with(prefix))))
}

fn share_link(item: &Item) -> Option<String> {
    const SITE: &str = "https://music.youtube.com";
    if let Some(video) = &item.video_id {
        return Some(format!("{SITE}/watch?v={video}"));
    }
    let link = item.link.as_ref()?;
    Some(match link.browse_id.strip_prefix("VL") {
        Some(list) => format!("{SITE}/playlist?list={list}"),
        None => format!("{SITE}/browse/{}", link.browse_id),
    })
}

/// Karttaki şarkının sıraya konacak hali. Albüm satırlarında kapak ve sanatçı sayfanın başlığındadır.
pub fn track_of(item: &Item, page: Option<&Page>) -> Option<QueueTrack> {
    let header = page.and_then(|page| page.header.as_ref()).filter(|header| header.kind == ItemKind::Album);
    let named = |run: &TextRun| Credit { name: run.text.clone(), browse_id: run.browse_id.clone() };
    let is_artist =
        |run: &&TextRun| run.browse_id.as_ref().is_some_and(|id| id.starts_with("UC") || id.starts_with("MPLAUC"));
    let mut artists: Vec<Credit> = item.columns.iter().flatten().filter(is_artist).map(named).collect();
    if artists.is_empty() {
        // Bağlantısız sanatçı: "Şarkı • Sanatçı • 3:12" gibi satırlarda tür adı atlanır.
        let runs = item.columns.first().map(Vec::as_slice).unwrap_or_default();
        artists = runs.iter().find(|run| run.text.trim() != "•" && run.text.len() > 1).map(named).into_iter().collect();
    }
    if artists.is_empty() {
        artists =
            header.map(|header| header.strapline.iter().filter(is_artist).map(named).collect()).unwrap_or_default();
    }
    // Arama sonuçlarında süre alt yazının sonundadır: "Şarkı • Sanatçı • 3:12".
    let length = item.columns.iter().flatten().filter_map(|run| youtube::clock(&run.text)).next_back();
    Some(QueueTrack {
        video_id: item.video_id.clone()?,
        title: item.title.clone(),
        artists,
        album: credit(item, &["MPREb_"]).map(named),
        duration: item.duration.as_deref().and_then(youtube::clock).or(length).unwrap_or(0),
        thumbnail: item.thumbnail.clone().or_else(|| header.and_then(|header| header.thumbnail.clone())),
        video_type: item.video_type.clone(),
        counterpart: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, id: Option<&str>) -> TextRun {
        TextRun { text: text.into(), browse_id: id.map(Into::into) }
    }

    fn song(title: &str) -> Item {
        Item {
            kind: ItemKind::Track,
            title: title.into(),
            video_id: Some(title.into()),
            columns: vec![vec![run("Biri", Some("UC1"))], vec![run("Albüm", Some("MPREb_1"))]],
            duration: Some("3:05".into()),
            ..Default::default()
        }
    }

    #[test]
    fn long_lists_become_single_strips_and_grids_become_rows() {
        let shelf = |layout, count| Shelf { layout, items: vec![song("a"); count], ..Default::default() };
        let page = Page {
            shelves: vec![shelf(ShelfLayout::List, 3), shelf(ShelfLayout::Grid, 7), shelf(ShelfLayout::Carousel, 9)],
            continuation: Some("x".into()),
            ..Default::default()
        };
        let kinds: Vec<BlockKind> = blocks(&page, 3, 0, &View::default()).iter().map(|block| block.kind).collect();
        let expected =
            [vec![BlockKind::Track; 3], vec![BlockKind::Grid; 3], vec![BlockKind::Cards, BlockKind::Loading]];
        assert_eq!(kinds, expected.concat());
    }

    #[test]
    fn continuation_goes_to_its_own_shelf() {
        let list = |count| Page {
            shelves: vec![Shelf { items: vec![song("a"); count], ..Default::default() }],
            continuation: Some("1".into()),
            ..Default::default()
        };
        let mut page = list(2);
        page.after = Some("sonra".into());
        append(&mut page, Page { continuation: None, ..list(3) });
        assert_eq!((page.shelves.len(), page.shelves[0].items.len()), (1, 5));
        assert_eq!(page.continuation.as_deref(), Some("sonra"));
    }

    #[test]
    fn a_card_becomes_a_queued_song() {
        let Some(track) = track_of(&song("Şarkı"), None) else { unreachable!() };
        assert_eq!((track.artist_line().as_str(), track.duration), ("Biri", 185));
        assert_eq!(track.album.map(|album| album.name).as_deref(), Some("Albüm"));
        assert_eq!(share_link(&song("x")).as_deref(), Some("https://music.youtube.com/watch?v=x"));
    }
}
