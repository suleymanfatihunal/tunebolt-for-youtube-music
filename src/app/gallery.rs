//! Tema seçimi, kendi temasını yapma ve temaların dosya olarak alınıp verilmesi.

use std::time::Duration;

use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};

use super::{COVERS, Core, core, window};
use crate::covers::{self, Covers};
use crate::themes::{self, Design, Hex};
use crate::{App, Motion, Prefs, Theme, ThemeRow, Themes, lang, store};

#[derive(Default)]
pub struct Gallery {
    ready: Vec<Design>,
    /// Kullanıcının yaptıkları ve ekledikleri
    own: Vec<Design>,
    /// Depodan gelenler; liste ilk kez açılınca istenir.
    shared: Option<Vec<Design>>,
    /// Kapağın olduğu gibi vurgu rengi
    cover_accent: Option<Hex>,
    saver: Timer,
}

impl Gallery {
    pub fn load() -> Self {
        Self { ready: themes::ready(), own: themes::load_own(), ..Self::default() }
    }

    pub fn all(&self) -> impl Iterator<Item = &Design> {
        self.ready.iter().chain(&self.own)
    }

    fn find(&self, id: &str) -> Design {
        self.all().find(|design| design.id == id).or(self.ready.first()).cloned().unwrap_or_default()
    }

    fn is_ready(&self, id: &str) -> bool {
        self.ready.iter().any(|design| design.id == id)
    }

    /// Eklenen temanın kimliği; aynı adla ikinci kez eklenen de ayrı durur.
    fn adopt(&mut self, design: Design) -> String {
        let id = format!("own-{:012x}", fastrand::u64(..) >> 16);
        self.own.push(Design { id: id.clone(), ..design });
        id
    }
}

pub fn connect(ui: &App) {
    let themes = ui.global::<Themes>();
    themes.on_shown(|| core(Core::open_gallery));
    themes.on_choose(|id| core(|core| core.choose_design(&id)));
    themes.on_add_shared(|index| core(|core| core.add_shared(index as usize)));
    themes.on_create(|| core(Core::create_design));
    themes.on_edit(|id| {
        core(|core| {
            core.choose_design(&id);
            core.show_editor(true);
        });
    });
    themes.on_done(|| core(|core| core.show_editor(false)));
    themes.on_remove(|| core(Core::remove_design));
    themes.on_export(|| core(Core::export_design));
    themes.on_import(|| core(Core::import_design));
    themes.on_renamed(|name| {
        core(|core| {
            core.change_design(|design| {
                let name = name.trim();
                if !name.is_empty() {
                    design.name = name.chars().take(40).collect();
                }
            });
        });
    });
    themes.on_ground(|color, own| {
        core(|core| core.change_design(|design| design.colors = own.then(|| Design::colors_from(color.into()))));
    });
    themes.on_accent(|color, own| core(|core| core.change_design(|design| design.accent = own.then(|| color.into()))));
    themes.on_typed_ground(|text| {
        core(|core| core.typed_color(&text, |design, color| design.colors = Some(Design::colors_from(color))));
    });
    themes.on_typed_accent(|text| {
        core(|core| core.typed_color(&text, |design, color| design.accent = Some(color)));
    });
    themes.on_shape(|look| {
        core(|core| {
            core.change_design(|design| {
                design.round = look.round;
                design.bar = look.bar_style.into();
                design.nav = look.nav_style.into();
                design.player = look.player_style.into();
                design.card = look.card;
                design.weight = look.weight;
            });
        });
    });
}

impl Core {
    /// Seçili temayı ve görünüm ayarlarını bütün pencereye uygular.
    pub fn dress(&mut self) {
        let design = self.gallery.find(&self.settings.theme);
        let theme = self.ui.global::<Theme>();
        window::dress(&self.ui, self.settings.appearance, design.colors.as_ref().map(|colors| colors.light));
        theme.set_mode(self.settings.appearance as i32);
        theme.set_look(design.look());
        self.ui.global::<Motion>().set_enabled(self.settings.motion);
        self.ui.global::<Prefs>().set_ambient(self.settings.ambient);
        self.ui.global::<Themes>().set_chosen(design.id.into());
        if covers::set_round(design.round) {
            // Köşeler kapakların içine işlenir; eskileri ancak yenileri gelene kadar tutulur.
            let covers = |work: fn(&mut Covers)| COVERS.with(|covers| covers.borrow_mut().as_mut().map(work));
            covers(Covers::reshape);
            self.covers_changed();
            Timer::single_shot(Duration::from_secs(4), move || {
                covers(Covers::forget_old);
            });
        }
        self.show_accent();
        self.paint_ambient();
    }

    pub fn cover_accent_changed(&mut self, accent: [u8; 3]) {
        self.gallery.cover_accent = Some(Hex(accent));
        self.show_accent();
    }

    /// Kapağın rengi zeminde kaybolmasın: açık temada koyulaşır, koyu temada açılır.
    fn show_accent(&self) {
        let theme = self.ui.global::<Theme>();
        let (ground, ink) = (Hex::from(theme.get_bg()), Hex::from(theme.get_ink()));
        let accent = self.gallery.cover_accent.unwrap_or(ink);
        theme.set_cover_accent(accent.visible_on(ground, ink).into());
    }

    fn open_gallery(&mut self) {
        self.show_themes();
        if self.gallery.shared.is_none() {
            self.gallery.shared = Some(Vec::new());
            self.api.ask(themes::fetch_shared, |shared| {
                core(|core| {
                    core.gallery.shared = Some(shared);
                    core.show_themes();
                });
            });
        }
    }

    fn show_themes(&self) {
        let gallery = &self.gallery;
        let row = |design: &Design| ThemeRow {
            id: design.id.as_str().into(),
            name: design.name.as_str().into(),
            author: design.author.as_str().into(),
            own: !gallery.is_ready(&design.id),
            look: design.look(),
            added: false,
        };
        let same = |a: &Design, b: &Design| a.name == b.name && a.author == b.author;
        let rows: Vec<ThemeRow> = gallery.all().map(row).collect();
        let shared = gallery.shared.iter().flatten();
        let shared =
            shared.map(|design| ThemeRow { added: gallery.own.iter().any(|own| same(own, design)), ..row(design) });
        let themes = self.ui.global::<Themes>();
        themes.set_rows(ModelRc::new(VecModel::from(rows)));
        themes.set_shared(ModelRc::new(VecModel::from(shared.collect::<Vec<_>>())));
        themes.set_problem("".into());
        self.show_draft();
    }

    fn show_draft(&self) {
        let design = self.gallery.find(&self.settings.theme);
        let themes = self.ui.global::<Themes>();
        themes.set_own_ground(design.colors.is_some());
        themes.set_ground_text(design.colors.as_ref().map(|colors| String::from(colors.bg)).unwrap_or_default().into());
        themes.set_accent_text(design.accent.map(String::from).unwrap_or_default().into());
    }

    fn show_editor(&mut self, open: bool) {
        let themes = self.ui.global::<Themes>();
        if open {
            themes.set_draft_name(self.gallery.find(&self.settings.theme).name.into());
        }
        themes.set_editing(open);
        self.show_themes();
    }

    pub fn choose_design(&mut self, id: &str) {
        log::info!("tema: {id}");
        self.settings.theme = id.into();
        self.save_settings();
        self.dress();
        self.show_draft();
    }

    fn create_design(&mut self) {
        let start = self.gallery.find(&self.settings.theme);
        let mut number = 1;
        let name = loop {
            let name = lang::with("My theme {0}", &number.to_string());
            if !self.gallery.own.iter().any(|design| design.name == name) {
                break name;
            }
            number += 1;
        };
        let id = self.gallery.adopt(Design { name, author: String::new(), ..start });
        self.keep_designs();
        self.choose_design(&id);
        self.show_editor(true);
    }

    fn add_shared(&mut self, index: usize) {
        let Some(design) = self.gallery.shared.iter().flatten().nth(index).cloned() else { return };
        self.add_design(design);
    }

    fn add_design(&mut self, design: Design) {
        let id = self.gallery.adopt(design);
        self.keep_designs();
        self.choose_design(&id);
        self.show_themes();
    }

    /// Düzenlenen tema seçili olandır; değişen her şey hemen görünür ve saklanır.
    fn change_design(&mut self, change: impl FnOnce(&mut Design)) {
        let Some(design) = self.gallery.own.iter_mut().find(|design| design.id == self.settings.theme) else { return };
        change(design);
        self.keep_designs();
        self.dress();
        self.show_draft();
    }

    fn typed_color(&mut self, text: &str, change: impl FnOnce(&mut Design, Hex)) {
        let themes = self.ui.global::<Themes>();
        match Hex::try_from(text.to_owned()) {
            Ok(color) => {
                themes.set_problem("".into());
                self.change_design(|design| change(design, color));
            }
            Err(_) => themes.set_problem(lang::t("Write the color like #ff6a3d").into()),
        }
    }

    fn remove_design(&mut self) {
        let id = std::mem::take(&mut self.settings.theme);
        self.gallery.own.retain(|design| design.id != id);
        self.keep_designs();
        self.choose_design("");
        self.show_editor(false);
    }

    /// Kaydırıcı sürüklenirken ya da ad yazılırken her adım diske yazılmaz.
    fn keep_designs(&self) {
        self.gallery.saver.start(TimerMode::SingleShot, Duration::from_millis(400), || {
            core(|core| store::save_themes(&core.gallery.own));
        });
    }

    fn export_design(&mut self) {
        let design = self.gallery.find(&self.settings.theme);
        std::thread::spawn(move || {
            let name = design.name.replace(|c: char| !c.is_alphanumeric() && c != ' ', "-");
            let place = rfd::FileDialog::new()
                .add_filter("TuneBolt", &["json"])
                .set_file_name(format!("{name}.tunebolt.json"))
                .save_file();
            let Some(place) = place else { return };
            let written =
                themes::write_file(&place, &design).inspect_err(|error| log::warn!("tema yazılamadı: {error}"));
            let text = if written.is_ok() { "Theme saved as a file" } else { "The theme couldn't be saved" };
            let _ = slint::invoke_from_event_loop(move || core(|core| core.toast(lang::t(text))));
        });
    }

    fn import_design(&mut self) {
        std::thread::spawn(|| {
            let Some(place) = rfd::FileDialog::new().add_filter("TuneBolt", &["json"]).pick_file() else { return };
            let design = themes::read_file(&place);
            let _ = slint::invoke_from_event_loop(move || {
                core(|core| match design {
                    Some(design) => core.add_design(design),
                    None => {
                        let problem = lang::t("This file isn't a TuneBolt theme, or its colors can't be read");
                        core.ui.global::<Themes>().set_problem(problem.into());
                    }
                });
            });
        });
    }
}
