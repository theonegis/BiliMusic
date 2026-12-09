use crate::{Player, Snapshot};
use bilimusic_core::UiLanguage;
use font_kit::source::SystemSource;
use gpui::{App, AppContext, Context, Entity, Global, SharedString, Subscription, Window};
use gpui_component::{
    IndexPath,
    select::{SearchableVec, SelectEvent, SelectItem, SelectState},
};
use std::collections::HashSet;

pub(crate) const SYSTEM_FONT: &str = ".SystemUIFont";

pub(crate) struct InstalledFonts(Vec<String>);
impl Global for InstalledFonts {}

impl InstalledFonts {
    pub(crate) fn discover(cx: &App) -> Self {
        let mut families = cx.text_system().all_font_names();
        families.retain(|family| !family.is_empty() && !family.starts_with('.'));

        // GPUI includes fallback names even on platforms where they are absent.
        let source = SystemSource::new();
        if let Ok(installed) = source.all_families() {
            let installed: HashSet<_> = installed.iter().map(|name| name.to_lowercase()).collect();
            families.retain(|name| {
                installed.contains(&name.to_lowercase())
                    || source
                        .select_family_by_name(name)
                        .is_ok_and(|family| !family.is_empty())
            });
        }
        Self(families)
    }

    pub(crate) fn available(&self, family: Option<&str>) -> Option<&str> {
        let family = family?;
        let index = self
            .0
            .binary_search_by(|name| name.as_str().cmp(family))
            .ok()?;
        Some(self.0[index].as_str())
    }
}

#[derive(Clone)]
pub(crate) struct FontChoice {
    title: SharedString,
    family: Option<String>,
}

impl SelectItem for FontChoice {
    type Value = Option<String>;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.family
    }
}

pub(crate) struct FontPicker {
    pub state: Entity<SelectState<SearchableVec<FontChoice>>>,
    _selection: Subscription,
}

impl FontPicker {
    pub(crate) fn new(snapshot: &Snapshot, window: &mut Window, cx: &mut Context<Player>) -> Self {
        let fonts = cx.global::<InstalledFonts>();
        let mut choices = Vec::with_capacity(fonts.0.len() + 1);
        choices.push(FontChoice {
            title: system_default(snapshot.ui_language).into(),
            family: None,
        });
        for family in &fonts.0 {
            choices.push(FontChoice {
                title: family.clone().into(),
                family: Some(family.clone()),
            });
        }
        let family = fonts.available(snapshot.ui_font.as_deref());
        let row = choices
            .iter()
            .position(|choice| choice.family.as_deref() == family)
            .unwrap_or_default();
        let state = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(choices),
                Some(IndexPath::default().row(row)),
                window,
                cx,
            )
            .searchable(true)
        });
        let selection = cx.subscribe_in(
            &state,
            window,
            |player, _, event: &SelectEvent<SearchableVec<FontChoice>>, window, cx| {
                if let SelectEvent::Confirm(Some(family)) = event {
                    player.change_ui_font(family.clone(), window, cx);
                }
            },
        );
        Self {
            state,
            _selection: selection,
        }
    }
}

pub(crate) fn system_default(language: UiLanguage) -> &'static str {
    crate::ui_text::tr(language, "系统默认", "System Default")
}
