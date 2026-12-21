//! A description of what is on screen, for tests and tools to check against.

use crate::anim::Time;
use crate::draw::kind_name;
use crate::launcher::{At, BAR, Launcher, Overlay};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RowView {
    pub kind: String,
    pub title: String,
    pub cards: Vec<String>,
    pub index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PanelView {
    pub title: String,
    /// Label and value of each item.
    pub items: Vec<(String, String)>,
    pub index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// `home`, `panel`, `pin`, `pattern`, `move` or `bind`.
    pub screen: String,
    /// What pressing OK would act on.
    pub focus: String,
    /// Title of the focused row, empty when the top bar has focus.
    pub row: String,
    /// Where the focused card comes to rest: left, top, right and bottom, in pixels.
    pub card: Option<[f32; 4]>,
    pub rows: Vec<RowView>,
    pub panel: Option<PanelView>,
    pub toast: Option<String>,
    pub quads: usize,
    pub draws: usize,
    pub art: usize,
}

impl Launcher {
    pub fn view(&self, now: Time) -> View {
        let screen = match self.overlays.last() {
            None => "home",
            Some(Overlay::Panel(_)) => "panel",
            Some(Overlay::Pin(_)) => "pin",
            Some(Overlay::Pattern(_)) => "pattern",
            Some(Overlay::Moving { .. }) => "move",
            Some(Overlay::Bind { .. }) => "bind",
        };
        let panel = match self.overlays.last() {
            Some(Overlay::Panel(p)) => Some(PanelView {
                title: p.title.clone(),
                items: p.items.iter().map(|i| (i.label.clone(), i.value.clone())).collect(),
                index: p.focus,
            }),
            _ => None,
        };
        let focus = match (&panel, self.at) {
            (Some(p), _) => p.items.get(p.index).map(|i| i.0.clone()).unwrap_or_default(),
            (None, At::Bar(i)) => BAR[i].name().into(),
            (None, At::Row(_)) => self.tile().map(|t| t.label.clone()).unwrap_or_default(),
        };
        View {
            screen: screen.into(),
            focus,
            row: match self.at {
                At::Row(r) => self.rows.get(r).map(|r| r.title.clone()).unwrap_or_default(),
                At::Bar(_) => String::new(),
            },
            card: self.focus_rect().map(|c| [c.x, c.y, c.right(), c.bottom()]),
            rows: self
                .rows
                .iter()
                .map(|r| RowView {
                    kind: kind_name(r.kind).into(),
                    title: r.title.clone(),
                    cards: r.tiles.iter().map(|t| t.label.clone()).collect(),
                    index: r.focus,
                })
                .collect(),
            panel,
            toast: self.toast.as_ref().filter(|t| t.1 > now).map(|t| t.0.clone()),
            quads: self.frame.quads.len(),
            draws: self.frame.batches() + 1,
            art: self.art.len(),
        }
    }
}
