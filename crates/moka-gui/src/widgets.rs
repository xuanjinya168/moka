use super::*;
use rune::text_input;
pub(super) use rune::{col, el, row, spacer, text, Color, Cursor, Cx, El, ScrollSpec, TextStyle};
use rune_kit::Switch;
pub(super) use theme::ThemePalette as P;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Dashboard,
    Services,
    Sites,
    Store,
    Toolbox,
    Settings,
}
pub fn is_error_log(line: &str) -> bool {
    let u = line.to_uppercase();
    // 明确标记为 INFO / WARN 的正常日志不算错误（避免 Spring 类名如 ExceptionTranslationFilter 误报）
    if u.contains(" INFO ") || u.contains("[INFO]") || u.contains(" WARN ") || u.contains("[WARN") {
        return false;
    }
    u.contains("[ERROR]")
        || u.contains(" ERROR ")
        || u.contains("FATAL")
        || u.contains("EXCEPTION:")
        || u.contains("EXCEPTION IN ")
        || u.contains("FAILED")
        || line.contains("失败")
}

pub fn is_warn_log(line: &str) -> bool {
    let u = line.to_uppercase();
    u.contains("[WARNING]") || u.contains(" WARN ") || u.contains("[WARN]")
}

impl NavTab {
    pub(super) const ALL: [Self; 6] = [
        Self::Dashboard,
        Self::Services,
        Self::Sites,
        Self::Store,
        Self::Toolbox,
        Self::Settings,
    ];
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Dashboard => "环境总览",
            Self::Services => "服务管理",
            Self::Sites => "站点管理",
            Self::Store => "软件商店",
            Self::Toolbox => "实用工具箱",
            Self::Settings => "设置",
        }
    }
    pub(super) fn icon(self, ink: Color) -> El {
        use rune_theme_opencode::icons;
        let glyph: &rune::Icon = match self {
            Self::Dashboard => &icons::WINDOW_ANALYTICS,
            Self::Services => &icons::SERVER,
            Self::Sites => &icons::GLOBE,
            Self::Store => &icons::CUBE,
            Self::Toolbox => &icons::SLIDERS,
            Self::Settings => &icons::SETTINGS_GEAR,
        };
        rune::icon(glyph, 16.).color(ink)
    }
}

pub(super) fn label(t: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(t.into())
        .font(TextStyle::new(size, weight))
        .color(color)
}
pub(super) fn line() -> El {
    row().center_y().gap(8.)
}
pub(super) fn stack() -> El {
    col().w_full().gap(20.)
}
pub(super) fn scroll(key: impl Into<String>, stick: bool) -> El {
    col()
        .key(key.into())
        .w_full()
        .grow(1.)
        .shrink()
        .min_h(0.)
        .scroll(ScrollSpec {
            stick_bottom: stick,
        })
}
impl P {
    pub(super) fn title(self, t: impl Into<String>) -> El {
        label(t, 15., 600., self.text_primary)
    }
    pub(super) fn body(self, t: impl Into<String>) -> El {
        label(t, 13., 450., self.text_primary)
    }
    pub(super) fn sub(self, t: impl Into<String>) -> El {
        label(t, 12., 400., self.text_secondary)
    }
    pub(super) fn muted(self, t: impl Into<String>) -> El {
        label(t, 12., 400., self.text_muted)
    }
    /// One grouped surface: rows share a panel instead of sitting on separate cards.
    pub(super) fn card(self) -> El {
        col()
            .w_full()
            .gap(8.)
            .px(14.)
            .py(10.)
            .radius(12.)
            .fill(self.bg_card)
            .border(1., self.border_subtle)
    }
    pub(super) fn rule(self) -> El {
        el().w_full().h(1.).fill(self.border_subtle)
    }
    pub(super) fn badge(self, s: impl Into<String>, ink: Color) -> El {
        el().px(9.)
            .h(24.)
            .center()
            .fill(ink.alpha(if self.is_dark { 0.16 } else { 0.085 }))
            .radius(7.)
            .child(label(s, 11.5, 550., ink))
    }
    pub(super) fn button(
        self,
        t: impl Into<String>,
        bg: Color,
        ink: Color,
        f: impl Fn(&mut MokaApp) + 'static,
    ) -> El {
        let title = t.into();
        el().role("button")
            .label(title.clone())
            .focusable(true)
            .focus_on_press()
            .press_on_return()
            .cursor(Cursor::Pointer)
            .h(32.)
            .px(12.)
            .center()
            .radius(8.)
            .fill(bg)
            .hover_fill(if self.is_dark {
                bg.brightness(1.2)
            } else {
                bg.brightness(0.95)
            })
            .press_fill(bg.brightness(0.87))
            .focus_border(self.accent)
            .on_press(f)
            .child(label(title, 12.5, 540., ink))
    }
    pub(super) fn btn(self, t: impl Into<String>, f: impl Fn(&mut MokaApp) + 'static) -> El {
        self.button(t, self.bg_card_alt, self.text_primary, f)
            .border(1., self.border_subtle)
    }
    pub(super) fn primary(self, t: impl Into<String>, f: impl Fn(&mut MokaApp) + 'static) -> El {
        self.button(t, self.primary_bg, self.primary_fg, f)
    }
    pub(super) fn danger(self, t: impl Into<String>, f: impl Fn(&mut MokaApp) + 'static) -> El {
        self.button(t, self.danger_text.alpha(0.10), self.danger_text, f)
    }
    pub(super) fn action(self, t: impl Into<String>, action: UiAction) -> El {
        self.btn(t, move |s| s.act(action.clone()))
    }
    pub(super) fn choose(
        self,
        t: impl Into<String>,
        selected: bool,
        f: impl Fn(&mut MokaApp) + 'static,
    ) -> El {
        if selected {
            self.button(t, self.accent.alpha(0.16), self.accent_text, f)
        } else {
            self.button(t, self.bg_card_alt, self.text_secondary, f)
        }
    }
    pub(super) fn toggle(
        self,
        t: impl Into<String>,
        value: bool,
        f: impl Fn(&mut MokaApp) + 'static,
    ) -> El {
        self.toggle_tx(t, value, move |s, _| f(s))
    }
    pub(super) fn toggle_tx(
        self,
        t: impl Into<String>,
        value: bool,
        f: impl Fn(&mut MokaApp, &mut Tx) + 'static,
    ) -> El {
        let name = t.into();
        let kit = rune_theme_opencode::kit(self.is_dark);
        line()
            .w_full()
            .child(self.body(name.clone()).grow(1.).shrink().wrap())
            .child(
                Switch::new(value)
                    .key(format!("switch-{name}"))
                    .label(name)
                    .hide_label()
                    .flat()
                    .track_on_color(kit.c.bg_inverse)
                    .on_toggle_tx(f)
                    .build(kit),
            )
    }
}

impl MokaApp {
    pub(super) fn palette(&self) -> P {
        P::from_mode(self.theme_mode)
    }

    // UI 维护光标、撤销和输入法组合状态。业务状态保留原始字符串，外部变更时替换编辑缓冲区。
    pub(super) fn field(
        &self,
        key: impl Into<String>,
        hint: &str,
        value: &str,
        change: impl Fn(&mut Self, String) + 'static,
    ) -> El {
        self.editor(key.into(), hint, value, false, false, change)
    }
    pub(super) fn editor(
        &self,
        key: String,
        hint: &str,
        value: &str,
        multi: bool,
        secure: bool,
        change: impl Fn(&mut Self, String) + 'static,
    ) -> El {
        let p = self.palette();
        let fresh;
        let reset = std::cell::Cell::new(self.edits.get(&key).is_some_and(|e| e.text != value));
        let edit = match self.edits.get(&key).filter(|e| e.text == value) {
            Some(edit) => edit,
            None => {
                fresh = TextEdit::new(value);
                &fresh
            }
        };
        let k = key.clone();
        let initial = value.to_owned();
        let font = TextStyle::new(13., 400.);
        let field = text_input(edit, if multi { font.mono() } else { font })
            .key(key.clone())
            .label(hint.to_string())
            .placeholder(hint.to_string(), p.text_muted)
            .color(p.text_primary)
            .h(if multi { 320. } else { 34. })
            .px(10.)
            .radius(8.)
            .fill(p.bg_input)
            .border(1., p.border_subtle)
            .focus_border(p.accent)
            .on_edit(move |s: &mut Self| {
                let current = s
                    .edits
                    .entry(k.clone())
                    .or_insert_with(|| TextEdit::new(&initial));
                // 同一输入事件可能多次访问缓冲区，只在外部值变更后的第一次访问时重置。
                if reset.replace(false) {
                    current.replace_text(&initial);
                }
                current
            })
            .on_input_change(move |s: &mut Self, _| {
                if let Some(e) = s.edits.get(&key) {
                    change(s, e.text.clone());
                }
            });
        let field = if multi {
            field.py(10.).return_inserts_newline(true)
        } else {
            field.single_line().align_y(rune::Align::Center)
        };
        if secure {
            field.secure()
        } else {
            field
        }
    }

    pub(super) fn busy(&self, id: &str) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .busy_ids
            .contains(id)
    }
}
