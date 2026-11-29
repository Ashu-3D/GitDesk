use super::*;
use gpui_component::{
    Disableable, Sizable, Size as ControlSize,
    button::{Button as NativeButton, ButtonVariant, ButtonVariants},
    input::Input as NativeInput,
};
use std::rc::Rc;

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Button {
    inner: NativeButton,
    key: SharedString,
    name: SharedString,
    disabled: bool,
    checked: Option<bool>,
    selected: Option<bool>,
    click: Option<Click>,
}

impl Button {
    pub fn new(key: impl Into<SharedString>) -> Self {
        let key = key.into();
        Self {
            inner: NativeButton::new(ElementId::Name(key.clone())),
            name: key.clone(),
            key,
            disabled: false,
            checked: None,
            selected: None,
            click: None,
        }
    }
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }
    pub fn selection(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.name = label.into();
        self.inner = self.inner.label(self.name.clone());
        self
    }
    pub fn tooltip(mut self, label: impl Into<SharedString>) -> Self {
        self.name = label.into();
        self.inner = self.inner.tooltip(self.name.clone());
        self
    }
    pub fn on_click(
        mut self,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = Some(Rc::new(click));
        self
    }
}
impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}
impl ParentElement for Button {
    fn extend(&mut self, e: impl IntoIterator<Item = AnyElement>) {
        self.inner.extend(e);
    }
}
impl ButtonVariants for Button {
    fn with_variant(mut self, v: ButtonVariant) -> Self {
        self.inner = self.inner.with_variant(v);
        self
    }
}
impl Disableable for Button {
    fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self.inner = self.inner.disabled(d);
        self
    }
}
impl Sizable for Button {
    fn with_size(mut self, size: impl Into<ControlSize>) -> Self {
        self.inner = self.inner.with_size(size);
        self
    }
}

impl RenderOnce for Button {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = w
            .use_keyed_state(ElementId::Name(self.key.clone()), cx, |_, cx| {
                cx.focus_handle()
            })
            .read(cx)
            .clone();
        let f = focus.clone();
        let click = self.click.clone();
        let inner = self
            .inner
            .on_click(move |e, w, cx| {
                f.focus(w);
                if let Some(click) = &click {
                    click(e, w, cx);
                }
            })
            .render(w, cx);
        #[cfg(windows)]
        {
            return crate::accessibility::button(
                inner,
                self.key,
                self.name,
                self.disabled,
                self.checked,
                self.selected,
                focus,
                self.click,
            );
        }
        #[cfg(not(windows))]
        inner
    }
}

#[derive(IntoElement)]
pub struct Input {
    inner: NativeInput,
    state: Entity<InputState>,
    label: SharedString,
    disabled: bool,
}
impl Input {
    pub fn new(state: &Entity<InputState>, label: impl Into<SharedString>) -> Self {
        Self {
            inner: NativeInput::new(state),
            state: state.clone(),
            label: label.into(),
            disabled: false,
        }
    }
    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self.inner = self.inner.disabled(d);
        self
    }
    pub fn prefix(mut self, el: impl IntoElement) -> Self {
        self.inner = self.inner.prefix(el);
        self
    }
}
impl Styled for Input {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}
impl RenderOnce for Input {
    fn render(self, _w: &mut Window, _cx: &mut App) -> impl IntoElement {
        #[cfg(windows)]
        {
            return crate::accessibility::input(
                self.inner,
                self.state,
                self.label,
                self.disabled,
                _cx,
            );
        }
        #[cfg(not(windows))]
        self.inner
    }
}

pub fn readable(key: impl Into<SharedString>, value: impl Into<SharedString>) -> AnyElement {
    let value = value.into();
    #[cfg(windows)]
    {
        return crate::accessibility::label(value.clone(), key.into(), value).into_any_element();
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        value.into_any_element()
    }
}

/// Text kept to one line, ending in an ellipsis when it does not fit.
///
/// gpui's own `truncate` turns wrapping off, and unwrapped text keeps its first measurement,
/// which is taken before the width is known. The text is then clipped with no ellipsis.
/// Clamping wrapped text to one line is measured again once the width is known.
pub trait OneLine: Styled + Sized {
    fn one_line(self) -> Self {
        self.line_clamp(1).text_ellipsis()
    }
}
impl<T: Styled> OneLine for T {}
