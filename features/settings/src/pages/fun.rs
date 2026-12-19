use opencode_i18n::t;
use opencode_ui::palette::Pal;
use rune::El;

use super::{header, page_with, rows};
use crate::host::SettingsHost;
use crate::{change_settings, list, setting, switch};

pub fn view<H: SettingsHost + 'static>(s: &H, p: &Pal) -> El {
    let title = t!("rune.settings.fun.claudeVerbs.title");
    let target = "settings-claude-verbs";
    let control = switch(p, "claude-verbs-switch", s.settings().claude_verbs)
        .label_static(title)
        .on_press(|s: &mut H| change_settings(s, |settings| settings.claude_verbs = !settings.claude_verbs));
    let row = setting(p, target, title, t!("rune.settings.fun.claudeVerbs.description"), control);
    let body = list(p, "fun-list", rows(s, p, 20.0, vec![(target, row)]));
    page_with(p, "settings-fun-page", header(p, t!("rune.settings.fun.title"), ""), body, true)
}
