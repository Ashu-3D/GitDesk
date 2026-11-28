use super::*;
use accesskit::{
    Action as AxAction, ActionData, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId,
    Rect, Role, TreeId, TreeInfo, TreeUpdate,
};
use accesskit_windows::SubclassingAdapter;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};
use windows::Win32::Foundation::HWND;

const ROOT: NodeId = NodeId(0);
type Handler = Rc<dyn Fn(ActionRequest, &mut Window, &mut App)>;
struct Initial(Rc<RefCell<Option<TreeUpdate>>>);
impl ActivationHandler for Initial {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.borrow().clone()
    }
}
struct Actions(async_channel::Sender<ActionRequest>);
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        let _ = self.0.try_send(request);
    }
}

struct Bridge {
    adapter: SubclassingAdapter,
    latest: Rc<RefCell<Option<TreeUpdate>>>,
    nodes: Vec<(NodeId, Node)>,
    handlers: HashMap<NodeId, Handler>,
    focus: NodeId,
    occurrences: HashMap<NodeId, usize>,
}
impl Global for Bridge {}

pub fn install(w: &mut Window, cx: &mut Context<GitDesk>) {
    let RawWindowHandle::Win32(raw) = HasWindowHandle::window_handle(&*w)
        .expect("window handle")
        .as_raw()
    else {
        return;
    };
    let latest = Rc::new(RefCell::new(None));
    let (send, recv) = async_channel::unbounded();
    let adapter = SubclassingAdapter::new(
        HWND(raw.hwnd.get() as _),
        Initial(latest.clone()),
        Actions(send),
    );
    cx.set_global(Bridge {
        adapter,
        latest,
        nodes: Vec::new(),
        handlers: HashMap::new(),
        occurrences: HashMap::new(),
        focus: ROOT,
    });
    cx.spawn_in(w, async move |_, cx| {
        while let Ok(request) = recv.recv().await {
            if cx
                .update(|w, cx| {
                    let action = cx
                        .global::<Bridge>()
                        .handlers
                        .get(&request.target_node)
                        .cloned();
                    if let Some(action) = action {
                        action(request, w, cx);
                    }
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
}

fn node_id(key: &str) -> NodeId {
    let mut hash = DefaultHasher::new();
    key.hash(&mut hash);
    NodeId(hash.finish().max(1))
}
struct Control {
    id: NodeId,
    node: Node,
    focus: Option<FocusHandle>,
    action: Option<Handler>,
}
impl Control {
    fn new(key: &str, name: &str, role: Role) -> Self {
        let mut node = Node::new(role);
        if role == Role::Label {
            node.set_value(name);
        } else {
            node.set_label(name);
        }
        node.set_author_id(key);
        Self {
            id: node_id(key),
            node,
            focus: None,
            action: None,
        }
    }
    fn enable(
        &mut self,
        focus: FocusHandle,
        callback: impl Fn(ActionRequest, &mut Window, &mut App) + 'static,
    ) {
        self.node.add_action(AxAction::Focus);
        self.focus = Some(focus.clone());
        self.action = Some(Rc::new(move |request, w, cx| {
            if request.action == AxAction::Focus {
                focus.focus(w);
            } else {
                callback(request, w, cx);
            }
        }));
    }
}

pub fn button(
    child: impl IntoElement,
    key: SharedString,
    name: SharedString,
    disabled: bool,
    checked: Option<bool>,
    selected: Option<bool>,
    focus: FocusHandle,
    click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
) -> impl IntoElement {
    let role = if checked.is_some() {
        Role::CheckBox
    } else if selected.is_some() {
        Role::Tab
    } else {
        Role::Button
    };
    let mut control = Control::new(&key, &name, role);
    if let Some(value) = checked {
        control.node.set_toggled(value.into());
    }
    if let Some(value) = selected {
        control.node.set_selected(value);
    }
    if disabled {
        control.node.set_disabled();
    } else if let Some(click) = click {
        control.node.add_action(AxAction::Click);
        let f = focus.clone();
        control.enable(focus, move |r, w, cx| {
            if r.action == AxAction::Click {
                f.focus(w);
                click(&ClickEvent::default(), w, cx);
            }
        });
    }
    Wrapped::new(child, Kind::Control(control))
}
pub fn input(
    child: impl IntoElement,
    state: Entity<InputState>,
    name: SharedString,
    disabled: bool,
    cx: &App,
) -> impl IntoElement {
    let mut control = Control::new(
        &format!("input-{}", state.entity_id()),
        &name,
        Role::TextInput,
    );
    control.node.set_value(state.read(cx).value().to_string());
    if disabled {
        control.node.set_disabled();
    } else {
        control.node.add_action(AxAction::SetValue);
        control.enable(state.focus_handle(cx), move |r, w, cx| {
            if r.action == AxAction::SetValue
                && let Some(ActionData::Value(value)) = r.data
            {
                state.update(cx, |input, cx| input.set_value(value.to_string(), w, cx));
            }
        });
    }
    Wrapped::new(child, Kind::Control(control))
}
pub fn label(child: impl IntoElement, key: SharedString, value: SharedString) -> impl IntoElement {
    Wrapped::new(
        child,
        Kind::Control(Control::new(&key, &value, Role::Label)),
    )
}
pub fn frame(child: impl IntoElement) -> AnyElement {
    Wrapped::new(child, Kind::Frame).into_any_element()
}
pub fn modal(child: impl IntoElement, name: &str) -> AnyElement {
    Wrapped::new(child, Kind::Modal(name.into())).into_any_element()
}

enum Kind {
    Frame,
    Modal(String),
    Control(Control),
}
struct Wrapped {
    inner: AnyElement,
    kind: Kind,
}
impl Wrapped {
    fn new(child: impl IntoElement, kind: Kind) -> Self {
        Self {
            inner: child.into_any_element(),
            kind,
        }
    }
}
impl IntoElement for Wrapped {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for Wrapped {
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
        let bridge = cx.global_mut::<Bridge>();
        match &self.kind {
            Kind::Frame | Kind::Modal(_) => {
                bridge.nodes.clear();
                bridge.handlers.clear();
                bridge.occurrences.clear();
                bridge.focus = ROOT;
                let mut root = Node::new(if matches!(self.kind, Kind::Modal(_)) {
                    Role::Dialog
                } else {
                    Role::Window
                });
                if let Kind::Modal(name) = &self.kind {
                    root.set_modal();
                    root.set_label(name.as_str());
                } else {
                    root.set_label("GitDesk");
                }
                bridge.nodes.push((ROOT, root));
            }
            Kind::Control(control) => {
                let b = bounds.intersect(&w.content_mask().bounds);
                if !b.is_empty() {
                    let count = bridge.occurrences.entry(control.id).or_default();
                    *count += 1;
                    let id = if *count == 1 {
                        control.id
                    } else {
                        node_id(&format!("{}-{}", control.id.0, count))
                    };
                    let mut node = control.node.clone();
                    let scale = f64::from(w.scale_factor());
                    let val = |p: Pixels| f64::from(f32::from(p)) * scale;
                    node.set_bounds(Rect::new(
                        val(b.left()),
                        val(b.top()),
                        val(b.right()),
                        val(b.bottom()),
                    ));
                    if control.focus.as_ref().is_some_and(|f| f.is_focused(w)) {
                        bridge.focus = id;
                    }
                    if let Some(action) = &control.action {
                        bridge.handlers.insert(id, action.clone());
                    }
                    bridge.nodes.push((id, node));
                }
            }
        }
        self.inner.paint(w, cx);
        if matches!(self.kind, Kind::Frame) {
            let bridge = cx.global_mut::<Bridge>();
            let mut nodes = std::mem::take(&mut bridge.nodes);
            let children: Vec<_> = nodes.iter().skip(1).map(|(id, _)| *id).collect();
            nodes[0].1.set_children(children);
            let update = TreeUpdate {
                nodes,
                tree: Some(TreeInfo::new(ROOT)),
                tree_id: TreeId::ROOT,
                focus: bridge.focus,
            };
            if bridge.latest.borrow().as_ref() == Some(&update) {
                return;
            }
            *bridge.latest.borrow_mut() = Some(update.clone());
            if let Some(events) = bridge.adapter.update_if_active(|| update) {
                events.raise();
            }
        }
    }
}
