//! Menus and settings: one list-shaped side panel with many pages.

use crate::anim::{Spring, Time};
use crate::config::{
    ACCENTS, CardSize, Corners, Edge, Labels, Layout, Look, Motion, Palette, RingColor, RowConfig, RowKind,
    Shape, Sort, Spotlight, THEMES, Theme, Turn, Wall,
};
use crate::icons::Icon;
use crate::launcher::{After, Effect, Key, Launcher, Overlay, System, WatchAccess};
use crate::model::{AppKind, Tile, What};
use crate::patterns;

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    /// Options for one card. `row` indexes `Config::rows`.
    Tile {
        tile: Box<Tile>,
        row: usize,
    },
    AddTo {
        app: String,
    },
    Settings,
    Look,
    Rows,
    RowMenu(usize),
    /// Choosing a name for a new row, optionally putting an app in it straight away.
    NewRow {
        app: Option<String>,
    },
    Hidden,
    HomeButton,
    /// What catching the Home button involves, and whether the user agrees to it.
    CatchHome,
    StartApp,
    Lock,
    Backup,
    Tests,
    About,
    Privacy,
    Plugins,
}

/// A setting that left and right step through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Theme,
    Layout,
    Palette,
    Spotlight,
    /// Whether spotlights turn by themselves; offered only while spotlights are allowed.
    Turn,
    Cards,
    Corners,
    Labels,
    Wall,
    Accent,
    Ring,
    Edge,
    Motion,
    Sort,
    /// How the row at this place in the settings is laid out.
    Shape(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Go(Page),
    Step(Field),
    Launch,
    Favourite,
    Move,
    AddTo {
        row: usize,
        app: String,
    },
    TakeOut {
        row: usize,
    },
    Hide,
    Unhide(String),
    LockApp,
    Bind,
    AppInfo,
    Uninstall,
    ShowRow(usize),
    ShiftRow(usize, i32),
    DeleteRow(usize),
    NewRow {
        title: &'static str,
        app: Option<String>,
    },
    StartApp(Option<String>),
    SetPin,
    RemovePin,
    LockSettings,
    Backup,
    Restore,
    Pattern(usize),
    Hud,
    ClearArt,
    Open(System),
    /// The user agrees to what `Page::CatchHome` says: Android's own switch comes next.
    AgreeToCatch,
    Close,
    /// Switches a plugin on or off, by package.
    Plugin(String),
    /// Opens a plugin's own screen for setting it up.
    PluginSetup(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub value: String,
    pub icon: Option<Icon>,
    pub act: Act,
}

pub struct Panel {
    pub page: Page,
    pub title: String,
    /// Explanation under the title, already broken into lines.
    pub note: Vec<String>,
    pub items: Vec<Item>,
    pub focus: usize,
    /// First visible item.
    pub scroll: Spring,
}

/// Ready-made row names, so nobody has to type with a remote control.
const ROW_NAMES: &[&str] = &[
    "name.movies",
    "name.shows",
    "name.music",
    "name.sport",
    "name.news",
    "name.kids",
    "name.games",
    "name.live",
    "name.learning",
    "name.tools",
];

fn item(label: impl Into<String>, icon: Icon, act: Act) -> Item {
    Item { label: label.into(), value: String::new(), icon: Some(icon), act }
}

fn plain(label: impl Into<String>, value: impl Into<String>, act: Act) -> Item {
    Item { label: label.into(), value: value.into(), icon: None, act }
}

impl Launcher {
    pub(crate) fn open(&mut self, now: Time, page: Page) {
        let (title, note, items) = self.build(&page);
        // What is being agreed to has to be heard before the choice.
        let why = if page == Page::CatchHome { format!(" {note}") } else { String::new() };
        let spoken = items.first().map(|i| format!("{title}.{why} {}", i.label));
        let note = self.wrap_note(&note);
        // Come back to where you were: a page chosen from a list keeps its current value lit.
        let focus = items.iter().position(|i| self.is_current(&i.act)).unwrap_or(0);
        let scroll = Spring::new(0.0, 0.24, 0.005);
        self.overlays.push(Overlay::Panel(Panel { page, title, note, items, focus, scroll }));
        self.leaving = None;
        self.glide_panel(now);
        if let Some(text) = spoken {
            self.announce_item(text);
        }
    }

    fn is_current(&self, act: &Act) -> bool {
        matches!(act, Act::StartApp(a) if *a == self.cfg.start_app)
    }

    /// Slides the panel in or out to match whether one is open.
    pub(crate) fn glide_panel(&mut self, now: Time) {
        let open = self.overlays.iter().any(|o| matches!(o, Overlay::Panel(_)));
        let motion = self.cfg.look.motion;
        Self::glide(motion, &mut self.slide, now, if open { 1.0 } else { 0.0 });
        self.dirty = true;
    }

    /// Recomputes the open pages after something they show has changed.
    pub(crate) fn refresh_panel(&mut self) {
        let mut overlays = std::mem::take(&mut self.overlays);
        for o in &mut overlays {
            if let Overlay::Panel(p) = o {
                let (title, note, items) = self.build(&p.page);
                (p.title, p.items) = (title, items);
                p.note = self.wrap_note(&note);
                p.focus = p.focus.min(p.items.len().saturating_sub(1));
            }
        }
        self.overlays = overlays;
        self.dirty = true;
    }

    fn close_panel(&mut self, now: Time) {
        if let Some(Overlay::Panel(p)) = self.overlays.pop() {
            self.leaving = Some(p);
        }
        self.glide_panel(now);
        if matches!(self.overlays.last(), Some(Overlay::Panel(_))) {
            self.leaving = None;
        }
        self.refresh_panel();
        // A screen reader user cannot see where the focus went back to.
        match self.overlays.last() {
            Some(Overlay::Panel(p)) => {
                let item = p.items.get(p.focus).map(|i| format!("{} {}", i.label, i.value));
                item.into_iter().for_each(|t| self.announce_item(t));
            }
            None => self.announce(),
            _ => {}
        }
    }

    pub(crate) fn panel_key(&mut self, now: Time, key: Key) {
        let motion = self.cfg.look.motion;
        let Some(Overlay::Panel(p)) = self.overlays.last_mut() else { return };
        let len = p.items.len();
        match key {
            Key::Up | Key::Down if len > 0 => {
                p.focus = match key {
                    Key::Up => p.focus.saturating_sub(1),
                    _ => (p.focus + 1).min(len - 1),
                };
                let first = p.scroll.target();
                let (f, rows) = (p.focus as f32, Self::PANEL_ROWS as f32);
                // Keep one item visible beyond the focused one in either direction.
                let to = first.min((f - 1.0).max(0.0)).max(f + 2.0 - rows);
                let to = to.clamp(0.0, (len as f32 - rows).max(0.0));
                Self::glide(motion, &mut p.scroll, now, to);
                let i = &p.items[p.focus];
                let text = format!("{} {}", i.label, i.value);
                self.dirty = true;
                self.announce_item(text);
            }
            Key::Left | Key::Right => {
                let by = if key == Key::Left { -1 } else { 1 };
                match p.items.get(p.focus).map(|i| i.act.clone()) {
                    Some(Act::Step(f)) => self.step_field(now, f, by),
                    _ if key == Key::Left => self.close_panel(now),
                    _ => {}
                }
            }
            Key::Back | Key::Menu => self.close_panel(now),
            _ => {}
        }
    }

    pub(crate) fn panel_ok(&mut self, now: Time) {
        let Some(Overlay::Panel(p)) = self.overlays.last() else { return };
        let Some(act) = p.items.get(p.focus).map(|i| i.act.clone()) else { return };
        let page = p.page.clone();
        self.act(now, act, page);
    }

    fn act(&mut self, now: Time, act: Act, page: Page) {
        // Card actions come from the card's own page, so they cannot hit the wrong card.
        let card = match &page {
            Page::Tile { tile, .. } => Some((**tile).clone()),
            _ => None,
        };
        let app = card.as_ref().and_then(|t| t.app_key().map(String::from));
        match (act, app) {
            (Act::Go(page), _) => self.open(now, page),
            (Act::Step(f), _) => self.step_field(now, f, 1),
            (Act::Launch, _) => {
                if let Some(tile) = card {
                    self.launch(now, tile);
                }
            }
            (Act::Favourite, Some(app)) => {
                if self.cfg.is_favourite(&app) {
                    self.cfg.favourites().retain(|k| *k != app);
                } else {
                    self.cfg.favourites().push(app);
                }
                self.finish(now);
            }
            (Act::Move, Some(app)) => self.pick_up(now, app),
            (Act::AddTo { row, app }, _) => {
                if let Some(rc) = self.cfg.rows.get_mut(row)
                    && !rc.apps.contains(&app)
                {
                    rc.apps.push(app);
                }
                self.finish(now);
            }
            (Act::TakeOut { row }, Some(app)) => {
                if let Some(rc) = self.cfg.rows.get_mut(row) {
                    rc.apps.retain(|k| *k != app);
                }
                self.finish(now);
            }
            (Act::Hide, Some(app)) => {
                self.cfg.hidden.insert(app);
                self.finish(now);
            }
            (Act::Unhide(app), _) => {
                self.cfg.hidden.remove(&app);
                self.changed();
                self.rebuild(now);
                self.refresh_panel();
            }
            (Act::LockApp, Some(app)) => {
                if self.cfg.pin.is_none() {
                    self.open(now, Page::Lock);
                    return;
                }
                if !self.cfg.locked.remove(&app) {
                    self.cfg.locked.insert(app);
                }
                self.changed();
                self.refresh_panel();
            }
            (Act::Bind, Some(key)) => {
                let label = card.map(|t| t.label).unwrap_or_default();
                self.close_to_home(now);
                self.overlays.push(Overlay::Bind { key, label });
            }
            (Act::AppInfo, Some(key)) => self.leave(now, Effect::AppInfo { key }),
            (Act::Uninstall, Some(key)) => self.leave(now, Effect::Uninstall { key }),
            (Act::ShowRow(i), _) => {
                if let Some(rc) = self.cfg.rows.get_mut(i) {
                    rc.shown = !rc.shown;
                }
                self.row_changed(now);
            }
            (Act::ShiftRow(i, by), _) => {
                let to = i as i32 + by;
                if to >= 0 && (to as usize) < self.cfg.rows.len() {
                    self.cfg.rows.swap(i, to as usize);
                    // Stay with the row that moved.
                    if let Some(Overlay::Panel(p)) = self.overlays.last_mut() {
                        p.page = Page::RowMenu(to as usize);
                    }
                    self.row_changed(now);
                }
            }
            (Act::DeleteRow(i), _) => {
                if self.cfg.rows.get(i).is_some_and(|r| r.kind == RowKind::Custom) {
                    self.cfg.rows.remove(i);
                    self.changed();
                    self.rebuild(now);
                    self.close_panel(now);
                }
            }
            (Act::NewRow { title, app }, _) => {
                let title = self.s.get(title).to_string();
                let straight_home = app.is_some();
                let row = RowConfig {
                    title,
                    apps: app.into_iter().collect(),
                    ..RowConfig::builtin(RowKind::Custom)
                };
                // New rows go under Favourites, where they will be noticed.
                let at = self.cfg.rows.iter().position(|r| r.kind == RowKind::Favourites);
                self.cfg.rows.insert(at.map_or(0, |i| i + 1), row);
                if straight_home {
                    self.finish(now);
                } else {
                    self.changed();
                    self.rebuild(now);
                    self.close_panel(now);
                }
            }
            (Act::StartApp(app), _) => {
                self.cfg.start_app = app;
                self.changed();
                self.close_panel(now);
            }
            (Act::SetPin, _) => self.ask_pin(After::Choose),
            (Act::RemovePin, _) => {
                self.cfg.pin = None;
                self.cfg.lock_settings = false;
                self.cfg.locked.clear();
                self.changed();
                self.refresh_panel();
            }
            (Act::LockSettings, _) => {
                self.cfg.lock_settings = !self.cfg.lock_settings;
                self.changed();
                self.refresh_panel();
            }
            (Act::Backup, _) => {
                let json = self.cfg.backup();
                self.emit(Effect::Backup(json));
            }
            (Act::Restore, _) => self.emit(Effect::Restore),
            (Act::Pattern(i), _) => {
                self.overlays.push(Overlay::Pattern(i));
                self.dirty = true;
            }
            (Act::Hud, _) => {
                self.hud = !self.hud;
                self.refresh_panel();
            }
            (Act::ClearArt, _) => {
                self.evict(|_| true);
                self.asked.clear();
                self.emit(Effect::ClearArt);
                self.dirty = true;
            }
            (Act::Open(s), _) => self.emit(Effect::Open(s)),
            (Act::AgreeToCatch, _) => {
                self.close_panel(now);
                self.emit(Effect::Open(System::Accessibility));
            }
            (Act::Close, _) => self.close_panel(now),
            (Act::PluginSetup(package), _) => self.emit(Effect::PluginSetup(package)),
            (Act::Plugin(package), _) => {
                if !self.cfg.plugins.remove(&package) {
                    self.cfg.plugins.insert(package);
                }
                let on = &self.cfg.plugins;
                // A plugin switched off takes its rows with it.
                self.cfg.rows.retain(|r| r.plugin_package().is_none_or(|p| on.contains(p)));
                let list = self.cfg.plugins.iter().cloned().collect();
                self.emit(Effect::Plugins(list));
                self.drop_plugin_rows();
                self.row_changed(now);
            }
            // A card action on something that is not an app: the menu never offers these.
            (_, None) => {}
        }
    }

    /// Applies a change made from a card's menu and returns to the home screen.
    fn finish(&mut self, now: Time) {
        self.changed();
        self.close_to_home(now);
        self.rebuild(now);
    }

    fn close_to_home(&mut self, now: Time) {
        while matches!(self.overlays.last(), Some(Overlay::Panel(_))) {
            if let Some(Overlay::Panel(p)) = self.overlays.pop() {
                self.leaving.get_or_insert(p);
            }
        }
        self.glide_panel(now);
    }

    fn leave(&mut self, now: Time, e: Effect) {
        self.close_to_home(now);
        self.emit(e);
    }

    fn row_changed(&mut self, now: Time) {
        self.changed();
        self.rebuild(now);
        self.refresh_panel();
    }

    fn step_field(&mut self, now: Time, field: Field, by: i32) {
        let mut look = self.cfg.look.clone();
        match field {
            Field::Theme => {
                let at = Theme::of(&look).map_or(if by > 0 { 0 } else { -1 }, |i| i as i32 + by);
                look = THEMES[at.rem_euclid(THEMES.len() as i32) as usize].applied(&look);
            }
            Field::Layout => look.layout = look.layout.step(by),
            Field::Palette => look.palette = look.palette.step(by),
            Field::Spotlight => look.spotlight = look.spotlight.step(by),
            Field::Turn => look.turn = look.turn.step(by),
            Field::Cards => look.cards = look.cards.step(by),
            Field::Corners => look.corners = look.corners.step(by),
            Field::Labels => look.labels = look.labels.step(by),
            Field::Wall => look.wall = look.wall.step(by),
            Field::Ring => look.ring = look.ring.step(by),
            Field::Edge => look.edge = look.edge.step(by),
            Field::Motion => look.motion = look.motion.step(by),
            Field::Accent => {
                let at = ACCENTS.iter().position(|a| a.1 == look.accent).map_or(0, |i| i as i32 + by);
                look.accent = ACCENTS[at.rem_euclid(ACCENTS.len() as i32) as usize].1;
            }
            Field::Sort => {
                self.cfg.sort = self.cfg.sort.step(by);
                return self.row_changed(now);
            }
            Field::Shape(row) => {
                let Some(rc) = self.cfg.rows.get(row) else { return };
                let shapes = rc.shapes();
                let now_shape = self.shape_of(rc);
                let at = shapes.iter().position(|&s| s == now_shape).unwrap_or(0) as i32 + by;
                let to = shapes[at.rem_euclid(shapes.len() as i32) as usize];
                self.cfg.rows[row].shape = Some(to);
                return self.row_changed(now);
            }
        }
        self.set_look(now, look);
        self.refresh_panel();
    }

    fn build(&self, page: &Page) -> (String, String, Vec<Item>) {
        let t = |k| self.s.get(k).to_string();
        let on = |v: bool| t(if v { "value.on" } else { "value.off" });
        let mut note = String::new();
        let (title, items) = match page {
            Page::Tile { tile, row } => (tile.label.clone(), self.tile_items(tile, *row)),
            Page::AddTo { app } => {
                let mut items: Vec<Item> = self
                    .cfg
                    .rows
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.kind == RowKind::Custom && !r.apps.contains(app))
                    .map(|(row, r)| item(r.title.as_str(), Icon::Rows, Act::AddTo { row, app: app.clone() }))
                    .collect();
                items.push(item(
                    t("menu.new_row"),
                    Icon::Plus,
                    Act::Go(Page::NewRow { app: Some(app.clone()) }),
                ));
                (t("menu.add_to"), items)
            }
            Page::Settings => (
                t("bar.settings"),
                vec![
                    item(t("page.look"), Icon::Palette, Act::Go(Page::Look)),
                    item(t("page.rows"), Icon::Rows, Act::Go(Page::Rows)),
                    item(t("page.plugins"), Icon::Plug, Act::Go(Page::Plugins)),
                    item(t("page.home_button"), Icon::Home, Act::Go(Page::HomeButton)),
                    item(t("page.start_app"), Icon::Power, Act::Go(Page::StartApp)),
                    item(t("page.lock"), Icon::Lock, Act::Go(Page::Lock)),
                    item(t("page.backup"), Icon::Save, Act::Go(Page::Backup)),
                    item(t("page.tests"), Icon::Target, Act::Go(Page::Tests)),
                    item(t("page.about"), Icon::Gauge, Act::Go(Page::About)),
                    item(t("page.system"), Icon::Settings, Act::Open(System::Settings)),
                ],
            ),
            Page::Look => {
                let l: &Look = &self.cfg.look;
                let accent =
                    ACCENTS.iter().find(|a| a.1 == l.accent).map_or_else(|| l.accent.to_hex(), |a| t(a.0));
                let f = |k, v: String, f| plain(t(k), v, Act::Step(f));
                let theme = Theme::of(l).map_or_else(|| t("theme.own"), |i| t(THEMES[i].key));
                let mut items = vec![
                    f("look.theme", theme, Field::Theme),
                    f("look.layout", t(Layout::key(l.layout)), Field::Layout),
                    f("look.palette", t(Palette::key(l.palette)), Field::Palette),
                    f("look.spotlight", t(Spotlight::key(l.spotlight)), Field::Spotlight),
                ];
                items.extend(self.turn_item());
                items.extend([
                    f("look.cards", t(CardSize::key(l.cards)), Field::Cards),
                    f("look.corners", t(Corners::key(l.corners)), Field::Corners),
                    f("look.labels", t(Labels::key(l.labels)), Field::Labels),
                    f("look.wall", t(Wall::key(l.wall)), Field::Wall),
                    f("look.accent", accent, Field::Accent),
                    f("look.ring", t(RingColor::key(l.ring)), Field::Ring),
                    f("look.edge", t(Edge::key(l.edge)), Field::Edge),
                    f("look.motion", t(Motion::key(l.motion)), Field::Motion),
                ]);
                (t("page.look"), items)
            }
            Page::Rows => {
                let mut items: Vec<Item> = self
                    .cfg
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, r)| {
                        let ask = r.kind == RowKind::Continue && self.host.watch == WatchAccess::Ask;
                        let shown = t(match r.shown {
                            true if ask => "value.ask",
                            true => "value.shown",
                            false => "value.hidden",
                        });
                        plain(self.row_title(r), shown, Act::Go(Page::RowMenu(i)))
                    })
                    .collect();
                items.push(plain(t("rows.sort"), t(Sort::key(self.cfg.sort)), Act::Step(Field::Sort)));
                items.push(item(t("menu.new_row"), Icon::Plus, Act::Go(Page::NewRow { app: None })));
                let hidden = self.hidden_apps().len();
                if hidden > 0 {
                    items.push(plain(t("page.hidden"), hidden.to_string(), Act::Go(Page::Hidden)));
                }
                (t("page.rows"), items)
            }
            Page::RowMenu(i) => match self.cfg.rows.get(*i) {
                Some(r) => {
                    let mut items = Vec::new();
                    if r.kind == RowKind::Continue {
                        match self.host.watch {
                            WatchAccess::Missing => note = t("watch.missing"),
                            WatchAccess::Granted => {}
                            WatchAccess::Ask => {
                                note = t("watch.note");
                                let act = Act::Open(System::WatchAccess);
                                items.push(item(t("watch.allow"), Icon::Check, act));
                            }
                        }
                    }
                    items.push(if r.shown {
                        item(t("menu.hide_row"), Icon::EyeOff, Act::ShowRow(*i))
                    } else {
                        item(t("menu.show_row"), Icon::Eye, Act::ShowRow(*i))
                    });
                    items.push(Item {
                        value: t(Shape::key(self.shape_of(r))),
                        ..item(t("row.shape"), Icon::Grid, Act::Step(Field::Shape(*i)))
                    });
                    if *i > 0 {
                        items.push(item(t("menu.up"), Icon::Up, Act::ShiftRow(*i, -1)));
                    }
                    if *i + 1 < self.cfg.rows.len() {
                        items.push(item(t("menu.down"), Icon::Down, Act::ShiftRow(*i, 1)));
                    }
                    if r.kind == RowKind::Custom {
                        items.push(item(t("menu.delete_row"), Icon::Trash, Act::DeleteRow(*i)));
                    }
                    (self.row_title(r), items)
                }
                None => (t("page.rows"), Vec::new()),
            },
            Page::NewRow { app } => {
                let taken: Vec<&str> = self.cfg.rows.iter().map(|r| r.title.as_str()).collect();
                let items = ROW_NAMES
                    .iter()
                    .filter(|k| !taken.contains(&self.s.get(k)))
                    .map(|&k| item(t(k), Icon::Plus, Act::NewRow { title: k, app: app.clone() }))
                    .collect();
                (t("menu.new_row"), items)
            }
            Page::Hidden => {
                let items =
                    self.hidden_apps().into_iter().map(|a| item(a.1, Icon::Eye, Act::Unhide(a.0))).collect();
                (t("page.hidden"), items)
            }
            Page::HomeButton => {
                note = t(match (self.host.is_home, self.host.home_button_caught) {
                    (true, _) => "home.is_home",
                    (false, true) => "home.caught",
                    (false, false) => "home.neither",
                });
                (
                    t("page.home_button"),
                    vec![
                        plain(t("home.choose"), on(self.host.is_home), Act::Open(System::HomePicker)),
                        plain(
                            t("home.catch"),
                            on(self.host.home_button_caught),
                            // Switching it off again needs no explaining.
                            if self.host.home_button_caught {
                                Act::Open(System::Accessibility)
                            } else {
                                Act::Go(Page::CatchHome)
                            },
                        ),
                    ],
                )
            }
            // Google Play asks for this before an accessibility service: what it sees and why,
            // by itself, with a clear yes and no. Leaving with Back is a no.
            Page::CatchHome => {
                note = t("catch.note");
                (
                    t("home.catch"),
                    vec![
                        item(t("catch.agree"), Icon::Check, Act::AgreeToCatch),
                        item(t("catch.decline"), Icon::Left, Act::Close),
                    ],
                )
            }
            Page::StartApp => {
                note = t("start.note");
                let mut apps: Vec<_> =
                    self.apps.iter().filter(|a| a.kind == AppKind::Tv).map(|a| (&a.label, &a.key)).collect();
                apps.sort_by_cached_key(|a| a.0.to_lowercase());
                let row = |label: String, app: Option<String>| Item {
                    icon: (self.cfg.start_app == app).then_some(Icon::Check),
                    label,
                    value: String::new(),
                    act: Act::StartApp(app),
                };
                let items = std::iter::once(row(t("start.none"), None))
                    .chain(apps.into_iter().map(|a| row(a.0.clone(), Some(a.1.clone()))))
                    .collect();
                (t("page.start_app"), items)
            }
            Page::Lock => {
                note = t("lock.note");
                let items = if self.cfg.pin.is_none() {
                    vec![item(t("lock.set"), Icon::Lock, Act::SetPin)]
                } else {
                    vec![
                        plain(t("lock.settings"), on(self.cfg.lock_settings), Act::LockSettings),
                        item(t("lock.change"), Icon::Key, Act::SetPin),
                        item(t("lock.remove"), Icon::Trash, Act::RemovePin),
                    ]
                };
                (t("page.lock"), items)
            }
            Page::Backup => {
                note = t("backup.note");
                (
                    t("page.backup"),
                    vec![
                        item(t("backup.save"), Icon::Save, Act::Backup),
                        item(t("backup.restore"), Icon::Up, Act::Restore),
                    ],
                )
            }
            Page::Tests => {
                note = t("tests.note");
                let items = patterns::ALL
                    .iter()
                    .enumerate()
                    .map(|(i, p)| item(t(p.key()), Icon::Target, Act::Pattern(i)))
                    .collect();
                (t("page.tests"), items)
            }
            Page::Plugins => {
                note = t(if self.plugins.is_empty() { "plugins.none" } else { "plugins.note" });
                let mut items: Vec<Item> = Vec::new();
                for p in &self.plugins {
                    let act = Act::Plugin(p.package.clone());
                    items.push(plain(&p.label, on(self.cfg.plugins.contains(&p.package)), act));
                    if p.setup {
                        let label = self.s.with("plugins.setup", &p.label);
                        items.push(item(label, Icon::Settings, Act::PluginSetup(p.package.clone())));
                    }
                }
                let l = &self.cfg.look;
                items.push(plain(
                    t("look.spotlight"),
                    t(Spotlight::key(l.spotlight)),
                    Act::Step(Field::Spotlight),
                ));
                items.extend(self.turn_item());
                (t("page.plugins"), items)
            }
            Page::About => {
                let h = &self.host;
                note = [&h.version, &h.device, &h.gpu]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join("\n");
                (
                    t("page.about"),
                    vec![
                        plain(t("about.hud"), on(self.hud), Act::Hud),
                        item(t("about.clear_art"), Icon::Trash, Act::ClearArt),
                        item(t("page.privacy"), Icon::Lock, Act::Go(Page::Privacy)),
                    ],
                )
            }
            Page::Privacy => {
                note = t("privacy.note");
                (t("page.privacy"), vec![item(t("privacy.close"), Icon::Check, Act::Close)])
            }
        };
        (title, note, items)
    }

    /// How often spotlights turn by themselves, shown under the spotlight setting while
    /// there are spotlights to turn.
    fn turn_item(&self) -> Option<Item> {
        let l = &self.cfg.look;
        (l.spotlight == Spotlight::On)
            .then(|| plain(self.s.get("look.turn"), self.s.get(Turn::key(l.turn)), Act::Step(Field::Turn)))
    }

    fn tile_items(&self, tile: &Tile, row: usize) -> Vec<Item> {
        let t = |k| self.s.get(k).to_string();
        let mut items = vec![item(t("menu.open"), Icon::Play, Act::Launch)];
        let What::App(key) = &tile.what else { return items };
        items.push(if self.cfg.is_favourite(key) {
            item(t("menu.unfavourite"), Icon::Star, Act::Favourite)
        } else {
            item(t("menu.favourite"), Icon::Star, Act::Favourite)
        });
        items.push(item(t("menu.move"), Icon::Move, Act::Move));
        items.push(item(t("menu.add_to"), Icon::Rows, Act::Go(Page::AddTo { app: key.clone() })));
        match self.cfg.rows.get(row).map(|r| r.kind) {
            Some(RowKind::Custom) => {
                items.push(item(t("menu.take_out"), Icon::EyeOff, Act::TakeOut { row }));
            }
            Some(RowKind::Apps | RowKind::Phone) => {
                items.push(item(t("menu.hide"), Icon::EyeOff, Act::Hide));
            }
            _ => {}
        }
        let locked = self.cfg.locked.contains(key);
        items.push(item(t(if locked { "menu.unlock" } else { "menu.lock" }), Icon::Lock, Act::LockApp));
        let button = self.cfg.shortcuts.iter().find(|(_, a)| *a == key).map(|(b, _)| b.clone());
        items.push(Item {
            label: t("menu.bind"),
            value: button.unwrap_or_default(),
            icon: Some(Icon::Remote),
            act: Act::Bind,
        });
        items.push(item(t("menu.info"), Icon::Info, Act::AppInfo));
        if self.apps.iter().any(|a| a.key == *key && !a.builtin) {
            items.push(item(t("menu.uninstall"), Icon::Trash, Act::Uninstall));
        }
        items
    }

    fn hidden_apps(&self) -> Vec<(String, String)> {
        let mut list: Vec<_> = self
            .apps
            .iter()
            .filter(|a| self.cfg.hidden.contains(&a.key))
            .map(|a| (a.key.clone(), a.label.clone()))
            .collect();
        list.sort_by_cached_key(|a| a.1.to_lowercase());
        list
    }

    /// Items that fit in the panel at once, at any resolution.
    pub(crate) const PANEL_ROWS: usize = 9;
}
