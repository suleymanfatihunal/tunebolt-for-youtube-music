//! Spotify listesini aktarma: listeyi okur, şarkıları tek tek arar, sonucu onaya sunar.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use slint::{ComponentHandle, Model, ModelRc, VecModel};

use super::{Core, core, explain, pages};
use crate::spotify::{self, List, Wanted};
use crate::youtube::account;
use crate::youtube::content::{ItemKind, PlaylistEdit, Privacy, QueueTrack};
use crate::{Account, App, DialogKind, Import, ImportRow, ImportStep, lang, net, youtube};

/// Aynı anda aranan şarkı; YouTube'u bunaltmayacak kadar az
const SEARCHERS: usize = 3;
/// Yalnızca şarkıları getiren arama süzgeci
const SONGS: &str = "EgWKAQIIAWoMEA4QChADEAQQCRAF";
/// Bir istekte listeye eklenen şarkı
const BATCH: usize = 100;

#[derive(Default)]
pub struct Importing {
    /// Yeni bir aktarma başlayınca artar; eskisinin geç gelen sonuçları atılır.
    round: u64,
    songs: Arc<Vec<Wanted>>,
    found: Vec<Option<QueueTrack>>,
}

pub fn connect(ui: &App) {
    let import = ui.global::<Import>();
    import.on_open(|| core(|core| core.open_import("")));
    import.on_read(|text| core(|core| core.import_from(&text)));
    import.on_choose_file(|| core(Core::import_file));
    import.on_toggle(|index| core(|core| core.toggle_import(index)));
    import.on_restart(|| core(Core::reset_import));
    import.on_play(|| core(Core::play_import));
    import.on_create(|| core(Core::create_from_import));
    import.on_copy_missing(|| core(Core::copy_missing));
}

impl Core {
    /// `text` bir bağlantıysa aktarma hemen başlar.
    pub fn open_import(&mut self, text: &str) {
        self.ui.global::<Account>().set_dialog(DialogKind::Import);
        if !text.is_empty() {
            self.import_from(text);
        }
    }

    fn reset_import(&mut self) {
        self.import = Importing { round: self.import.round + 1, ..Importing::default() };
        let import = self.ui.global::<Import>();
        import.set_step(ImportStep::Ask);
        import.set_rows(ModelRc::default());
        import.set_problem("".into());
        import.set_note("".into());
        import.set_name("".into());
    }

    fn import_from(&mut self, text: &str) {
        let Some((kind, id)) = spotify::link(text) else {
            let list = spotify::read_text(text);
            return if text.contains("spotify") || list.songs.is_empty() {
                self.import_failed(lang::t("Paste the link of a Spotify playlist or album"));
            } else {
                self.match_songs(list);
            };
        };
        self.reset_import();
        self.ui.global::<Import>().set_step(ImportStep::Reading);
        let round = self.import.round;
        self.slow.ask(
            move || spotify::fetch(kind, &id),
            move |result| {
                core(|core| {
                    if core.import.round != round {
                        return;
                    }
                    match result {
                        Ok(list) if !list.songs.is_empty() => core.match_songs(list),
                        Ok(_) | Err(net::NetError::Status(404)) => {
                            core.import_failed(lang::t(
                                "Spotify doesn't show this list to everyone. Make it public or use a CSV file.",
                            ));
                        }
                        Err(error) => core.import_failed(explain(&error)),
                    }
                });
            },
        );
    }

    fn import_failed(&mut self, reason: String) {
        self.reset_import();
        self.ui.global::<Import>().set_problem(reason.into());
    }

    fn import_file(&mut self) {
        // Seçim penceresi açıkken arayüz donmasın.
        std::thread::spawn(|| {
            let chosen = rfd::FileDialog::new().add_filter("CSV, TXT", &["csv", "txt"]).pick_file();
            let Some(path) = chosen else { return };
            let read = std::fs::read(&path).map(|data| String::from_utf8_lossy(&data).into_owned());
            let name = path.file_stem().map(|name| name.to_string_lossy().replace('_', " ")).unwrap_or_default();
            let _ = slint::invoke_from_event_loop(move || {
                core(|core| {
                    let list = read.map(|text| spotify::read_text(&text)).unwrap_or_default();
                    if list.songs.is_empty() {
                        core.import_failed(lang::t("There are no songs in this file"));
                    } else {
                        core.match_songs(List { name, ..list });
                    }
                });
            });
        });
    }

    fn match_songs(&mut self, list: List) {
        self.reset_import();
        let import = self.ui.global::<Import>();
        import.set_name(list.name.as_str().into());
        if list.cut {
            import.set_note(
                lang::t(
                    "Spotify's page gives the first 100 songs. For the rest, choose a CSV exported with Exportify.",
                )
                .into(),
            );
        }
        let row = |song: &Wanted| ImportRow {
            title: song.title.as_str().into(),
            detail: song.artist.as_str().into(),
            ..ImportRow::default()
        };
        let rows: Vec<ImportRow> = list.songs.iter().map(row).collect();
        import.set_rows(ModelRc::new(VecModel::from(rows)));
        import.set_done(0);
        import.set_step(ImportStep::Matching);
        self.import.found = vec![None; list.songs.len()];
        self.import.songs = Arc::new(list.songs);
        self.count_import();
        let (round, next) = (self.import.round, Arc::new(AtomicUsize::new(0)));
        for _ in 0..SEARCHERS {
            let (songs, next) = (Arc::clone(&self.import.songs), Arc::clone(&next));
            std::thread::spawn(move || {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(song) = songs.get(at) else { return };
                    let found = find(song);
                    let (send, wanted) = std::sync::mpsc::channel();
                    let arrived = slint::invoke_from_event_loop(move || {
                        core(|core| {
                            let current = core.import.round == round;
                            if current {
                                core.song_matched(at, found);
                            }
                            let _ = send.send(current);
                        });
                    });
                    // Aktarma bırakıldıysa kalan şarkılar aranmaz.
                    if arrived.is_err() || !wanted.recv().unwrap_or(false) {
                        return;
                    }
                }
            });
        }
    }

    fn song_matched(&mut self, at: usize, found: Option<(f32, QueueTrack)>) {
        let import = self.ui.global::<Import>();
        let rows = import.get_rows();
        let Some(mut row) = rows.row_data(at) else { return };
        match found {
            Some((score, track)) => {
                row.state = if score >= spotify::SURE { 1 } else { 2 };
                row.on = true;
                row.title = track.title.as_str().into();
                row.detail = track.artist_line().into();
                row.cover = track.thumbnail.as_deref().unwrap_or_default().into();
                self.import.found[at] = Some(track);
            }
            None => row.state = 3,
        }
        rows.set_row_data(at, row);
        let done = import.get_done() + 1;
        import.set_done(done);
        if done as usize == rows.row_count() {
            import.set_step(ImportStep::Review);
        }
        self.count_import();
    }

    fn toggle_import(&mut self, index: i32) {
        let rows = self.ui.global::<Import>().get_rows();
        if let Some(mut row) = rows.row_data(index as usize)
            && matches!(row.state, 1 | 2)
        {
            row.on = !row.on;
            rows.set_row_data(index as usize, row);
        }
        self.count_import();
    }

    fn count_import(&self) {
        let import = self.ui.global::<Import>();
        let rows: Vec<ImportRow> = import.get_rows().iter().collect();
        let count = |test: fn(&ImportRow) -> bool| rows.iter().filter(|row| test(row)).count() as i32;
        import.set_chosen(count(|row| row.on));
        import.set_unsure(count(|row| row.state == 2));
        import.set_missing(count(|row| row.state == 3));
    }

    fn chosen(&self) -> Vec<QueueTrack> {
        let rows = self.ui.global::<Import>().get_rows();
        let on = rows.iter().map(|row| row.on);
        self.import.found.iter().zip(on).filter(|(_, on)| *on).filter_map(|(track, _)| track.clone()).collect()
    }

    fn play_import(&mut self) {
        let tracks = self.chosen();
        if !tracks.is_empty() {
            self.ui.global::<Account>().set_dialog(DialogKind::None);
            self.play_tracks(tracks);
        }
    }

    fn create_from_import(&mut self) {
        let mut seen = std::collections::HashSet::new();
        let ids = self.chosen().into_iter().map(|track| track.video_id);
        let ids: Vec<String> = ids.filter(|id| seen.insert(id.clone())).collect();
        if ids.is_empty() || !account::signed_in() {
            return;
        }
        let import = self.ui.global::<Import>();
        let name = match import.get_name().trim() {
            "" => lang::t("From Spotify"),
            name => name.to_owned(),
        };
        import.set_step(ImportStep::Saving);
        let title = name.clone();
        self.slow.ask(
            move || {
                let mut batches = ids.chunks(BATCH);
                let id = youtube::create_playlist(&title, Privacy::Private, batches.next().unwrap_or_default())?;
                for batch in batches {
                    let add = |id: &String| PlaylistEdit::Add { video_id: id.clone() };
                    youtube::edit_playlist(&id, &batch.iter().map(add).collect::<Vec<_>>())?;
                }
                Ok(id)
            },
            move |result: net::Result<String>| {
                core(|core| match result {
                    Ok(id) => {
                        core.reset_import();
                        core.ui.global::<Account>().set_dialog(DialogKind::None);
                        core.toast(lang::with("“{0}” was created", &name));
                        core.load_lists();
                        core.browse(&format!("VL{id}"), None);
                    }
                    Err(error) => {
                        core.ui.global::<Import>().set_step(ImportStep::Review);
                        core.change_failed(&error);
                    }
                });
            },
        );
    }

    fn copy_missing(&mut self) {
        let rows = self.ui.global::<Import>().get_rows();
        let missing = rows.iter().zip(self.import.songs.iter()).filter(|(row, _)| row.state == 3);
        let lines: Vec<String> = missing.map(|(_, song)| format!("{} - {}", song.artist, song.title)).collect();
        self.copy(lines.join("\n"), lang::t("Copied"));
    }
}

/// Önce şarkılarda, orada kesin bir karşılık yoksa her yerde arar.
fn find(song: &Wanted) -> Option<(f32, QueueTrack)> {
    let query = format!("{} {}", song.artist.replace(',', " "), song.title);
    let search = |params| {
        let page = net::retry(3, || youtube::search(&query, params));
        let page = page.inspect_err(|error| log::info!("aktarma araması: {error}")).unwrap_or_default();
        let items = page.shelves.into_iter().flat_map(|shelf| shelf.items);
        items
            .filter(|item| item.kind == ItemKind::Track)
            .take(8)
            .filter_map(|item| pages::track_of(&item, None))
            .collect()
    };
    let first = spotify::best(song, search(Some(SONGS)));
    if first.as_ref().is_some_and(|(score, _)| *score >= spotify::SURE) {
        return first;
    }
    let second = spotify::best(song, search(None));
    first.into_iter().chain(second).max_by(|a, b| a.0.total_cmp(&b.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gerçek YouTube Music araması ister: `cargo test -- --ignored live_match`
    #[test]
    #[ignore = "ağ gerekir"]
    fn live_match() {
        youtube::configure("tr", "TR", None);
        for (artist, title, seconds) in [("Tarkan", "Kuzu Kuzu", 229), ("Sezen Aksu", "Gülümse", 263)] {
            let song = Wanted { title: title.into(), artist: artist.into(), seconds };
            for params in [Some(SONGS), None] {
                let page = youtube::search(&format!("{artist} {title}"), params).unwrap_or_default();
                for item in page.shelves.iter().flat_map(|shelf| &shelf.items).take(8) {
                    let track = pages::track_of(item, None);
                    let score = track.as_ref().map(|track| spotify::score(&song, track));
                    println!(
                        "{score:?} {:?} {:?}",
                        item.kind,
                        track.map(|t| (t.title.clone(), t.artist_line(), t.duration))
                    );
                }
            }
        }
    }
}
