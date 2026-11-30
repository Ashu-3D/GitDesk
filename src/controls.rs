use super::*;
use gpui_component::{
    ActiveTheme, Disableable, Selectable, Sizable, Size as ControlSize,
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
    row: bool,
    click: Option<Click>,
    size: ControlSize,
    children: Vec<AnyElement>,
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
            row: false,
            click: None,
            size: ControlSize::Medium,
            children: Vec::new(),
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
    /// One of a set of views to switch between: a tab.
    pub fn selection(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }
    /// A row of a list that can be the selected one.
    pub fn option(mut self, selected: bool) -> Self {
        self.row = true;
        self.selection(selected)
    }
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.name = label.into();
        self.children
            .push(div().flex_none().child(self.name.clone()).into_any_element());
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
        self.children.extend(e);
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
/// Lets the button open a popover, which shows its trigger as selected while open.
impl Selectable for Button {
    fn selected(mut self, selected: bool) -> Self {
        self.inner = self.inner.selected(selected);
        self
    }
    fn is_selected(&self) -> bool {
        self.inner.is_selected()
    }
}
impl Sizable for Button {
    fn with_size(mut self, size: impl Into<ControlSize>) -> Self {
        self.size = size.into();
        self.inner = self.inner.with_size(self.size);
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
        let mut inner = self.inner.on_click(move |e, w, cx| {
            f.focus(w, cx);
            if let Some(click) = &click {
                click(e, w, cx);
            }
        });
        // GitDesk is laid out for the button gpui-component drew before 0.11: text at full
        // size, this much room at the sides, and content placed by the button's own
        // alignment. The library now centres content in a box as wide as the button, so
        // ours goes in one child that fills that box.
        let small = matches!(self.size, ControlSize::Small | ControlSize::XSmall);
        let side = match self.size {
            ControlSize::XSmall => 0.25,
            ControlSize::Small => 0.75,
            _ => 1.,
        };
        let style = inner.style();
        style.padding.left.get_or_insert(rems(side).into());
        style.padding.right.get_or_insert(rems(side).into());
        let justify = style.justify_content.unwrap_or(JustifyContent::Center);
        if !self.children.is_empty() {
            let mut content = div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .whitespace_normal()
                .map(|content| if small { content.gap_1() } else { content.gap_2().text_base() })
                .children(self.children);
            content.style().justify_content = Some(justify);
            inner = inner.child(content);
        }
        let inner = RenderOnce::render(inner, w, cx).into_any_element();
        // gpui-component draws its focus ring at a fifth of its colour; this one is solid.
        let inner = if focus.is_focused(w) && keyboard_focus(cx) {
            Ring::wrap(inner, cx.theme().ring, cx.theme().background)
        } else {
            inner
        };
        crate::accessibility::button(
            inner,
            self.key,
            self.name,
            self.disabled,
            self.checked,
            self.selected,
            self.row,
            focus,
            self.click,
        )
    }
}

/// Whether the last input came from the keyboard. Focus rings show while moving with Tab
/// and go away at the next click.
#[derive(Default)]
pub struct KeyboardFocus(pub bool);
impl Global for KeyboardFocus {}

fn keyboard_focus(cx: &App) -> bool {
    cx.try_global::<KeyboardFocus>().is_some_and(|k| k.0)
}

/// Paints a focus ring inside a control's own bounds: 2px of focus blue with a 1px line of
/// the background inside it, so it reads on white, ink and orange fills alike. Drawing inside
/// the bounds keeps it out of layout and out of reach of a list's clipping.
struct Ring {
    inner: AnyElement,
    color: Hsla,
    gap: Hsla,
}
impl Ring {
    fn wrap(inner: AnyElement, color: Hsla, gap: Hsla) -> AnyElement {
        Self { inner, color, gap }.into_any_element()
    }
}
impl Element for Ring {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.inner.request_layout(w, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        self.inner.prepaint(w, cx);
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        self.inner.paint(w, cx);
        let ring = px(2.);
        w.paint_quad(quad(
            bounds,
            px(3.),
            transparent_black(),
            ring,
            self.color,
            BorderStyle::Solid,
        ));
        w.paint_quad(quad(
            bounds.dilate(-ring),
            px(1.),
            transparent_black(),
            px(1.),
            self.gap,
            BorderStyle::Solid,
        ));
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
    /// Replaces the field's right-click menu.
    pub fn context_menu(
        mut self,
        menu: impl Fn(gpui_component::native_menu::NativeMenu, &mut Window, &mut App) -> gpui_component::native_menu::NativeMenu
            + 'static,
    ) -> Self {
        self.inner = self.inner.context_menu(menu);
        self
    }
}
impl Styled for Input {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}
impl RenderOnce for Input {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let inner = self.inner.bg(field_fill(self.disabled, cx));
        crate::accessibility::input(inner, self.state, self.label, self.disabled, cx)
    }
}
/// The fill of a text field. Left to gpui-component, it is a tint of the border colour in the
/// dark theme and nearly the border colour itself while disabled, and GitDesk's border is ink.
pub fn field_fill(disabled: bool, cx: &App) -> Hsla {
    if disabled {
        cx.theme().muted
    } else {
        cx.theme().background
    }
}

pub fn readable(key: impl Into<SharedString>, value: impl Into<SharedString>) -> AnyElement {
    let value = value.into();
    crate::accessibility::label(value.clone(), key.into(), value).into_any_element()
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
