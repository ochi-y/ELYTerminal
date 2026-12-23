//! The interface's words, English and Simplified Chinese, via `I18n`.

use ely_gpui_component::i18n::I18n;
use gpui::App;

use crate::{
    menus,
    settings::{Language, SettingsStore},
};

mod en;
mod zh;

/// Every catalog, `language` shown; each must hold English's keys.
pub fn catalogs(language: Language) -> I18n {
    I18n::new(language.tag())
        .catalog(Language::English.tag(), en::MESSAGES)
        .catalog(Language::SimplifiedChinese.tag(), zh::MESSAGES)
}

/// Speaks the settings' language everywhere, and follows its changes.
pub fn init(cx: &mut App) {
    let mut spoken = SettingsStore::get(cx).language;
    log::info!("i18n: the interface speaks {}", spoken.tag());
    cx.set_global(catalogs(spoken));
    cx.observe_global::<SettingsStore>(move |cx| {
        let language = SettingsStore::get(cx).language;
        if language != spoken {
            spoken = language;
            I18n::set_locale(language.tag(), cx);
            cx.set_menus(menus::menus(cx));
        }
    })
    .detach();
}
