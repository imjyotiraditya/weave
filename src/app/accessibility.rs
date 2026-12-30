//! What screen readers and similar programs are told, through AccessKit.

use accesskit::{
    Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId,
    Rect, Role, TreeId, TreeInfo, TreeUpdate,
};
use accesskit_winit::Adapter;
use slotmap::{Key as _, KeyData};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::Window;

use crate::app::keyboard::KeyEvent;
use crate::geometry::Point;
use crate::reactive::sender::run_on_ui;
use crate::tree::node::Typing;
use crate::tree::style::Layout;
use crate::tree::{self, Kind, Tree, focus, with_tree};
use crate::views::{ImageElement, TextElement};
use crate::widgets::{Field, ProgressElement, SliderElement, SwitchElement};

/// The window itself. No node has this number.
const WINDOW: NodeId = NodeId(0);

/// Tells the system about the interface while a program asks for it.
pub struct Accessibility {
    adapter: Adapter,
}

struct Reader;

impl ActivationHandler for Reader {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        // This may be another thread; the next frame tells everything.
        run_on_ui(|| with_tree(|t| t.frame_requested = true));
        None
    }
}

impl ActionHandler for Reader {
    fn do_action(&mut self, request: ActionRequest) {
        run_on_ui(move || act(&request));
    }
}

impl DeactivationHandler for Reader {
    fn deactivate_accessibility(&mut self) {}
}

impl Accessibility {
    /// `window` must not have been shown yet.
    pub fn new(event_loop: &ActiveEventLoop, window: &Window) -> Self {
        Self {
            adapter: Adapter::with_direct_handlers(event_loop, window, Reader, Reader, Reader),
        }
    }

    /// Takes note of what happened to the window.
    pub fn follow(&mut self, window: &Window, event: &WindowEvent) {
        self.adapter.process_event(window, event);
    }

    /// Tells what the interface is now. Costs nothing while nobody asks.
    pub fn update(&mut self, title: &str, scale: f32) {
        self.adapter
            .update_if_active(|| with_tree(|t| describe(t, title, scale)));
    }
}

fn describe(tree: &Tree, title: &str, scale: f32) -> TreeUpdate {
    let mut teller = Teller {
        tree,
        scale,
        nodes: Vec::new(),
    };
    let mut window = Node::new(Role::Window);
    window.set_label(title);
    // What lies below a layer cannot be used.
    let root = tree
        .front()
        .and_then(|root| teller.visit(root, Point::ZERO, true));
    window.set_children(Vec::from_iter(root));
    let mut nodes = teller.nodes;
    nodes.push((WINDOW, window));
    let focus = tree
        .focused()
        .map(number)
        .filter(|focused| nodes.iter().any(|(id, _)| id == focused));
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(WINDOW)),
        tree_id: TreeId::ROOT,
        focus: focus.unwrap_or(WINDOW),
    }
}

fn number(id: tree::NodeId) -> NodeId {
    NodeId(id.data().as_ffi())
}

struct Teller<'a> {
    tree: &'a Tree,
    scale: f32,
    nodes: Vec<(NodeId, Node)>,
}

impl Teller<'_> {
    /// Adds a node, moved by `offset` on the screen, and what is in it. Returns
    /// its number unless there is nothing to tell.
    fn visit(&mut self, id: tree::NodeId, offset: Point, enabled: bool) -> Option<NodeId> {
        let node = self.tree.nodes.get(id)?;
        let flows = node.style.layout == Layout::Contents;
        if node.style.opacity == 0.0 || (node.rect.is_empty() && !flows) {
            return None;
        }
        let offset = offset + node.style.translate;
        let enabled = enabled && node.style.enabled;

        let mut about = self.about(node);
        // The parts of a text field are told as one.
        if node.typing.is_none() {
            let children = node.children.iter();
            let children =
                children.filter_map(|&child| self.visit(child, offset - node.scroll, enabled));
            about.set_children(Vec::from_iter(children));
        }
        if about.role() == Role::GenericContainer && about.children().is_empty() {
            return None;
        }
        if !flows {
            let area = node.rect.translate(offset).scale(self.scale);
            about.set_bounds(Rect {
                x0: area.x().into(),
                y0: area.y().into(),
                x1: area.right().into(),
                y1: area.bottom().into(),
            });
        }
        if node.style.clip || node.style.scroll {
            about.set_clips_children();
        }
        if !enabled {
            about.set_disabled();
        } else if node.on_click.is_some() {
            about.add_action(Action::Click);
        }
        if enabled && node.takes_focus() {
            about.add_action(Action::Focus);
        }
        about.add_action(Action::ScrollIntoView);
        self.nodes.push((number(id), about));
        Some(number(id))
    }

    /// What the node is, and the state it is in.
    fn about(&self, node: &tree::Node) -> Node {
        let meaning = node.meaning.as_ref();
        let description = meaning
            .map(|meaning| meaning.description.as_str())
            .filter(|description| !description.is_empty());

        if let Some(text) = node.element.downcast_ref::<TextElement>() {
            let mut about = Node::new(Role::Label);
            about.set_value(description.unwrap_or(&text.text));
            return about;
        }
        let mut about = if let Some(typing) = &node.typing {
            self.about_field(typing)
        } else if let Some(switch) = node.element.downcast_ref::<SwitchElement>() {
            let mut about = Node::new(Role::Switch);
            about.set_toggled(switch.checked.into());
            about
        } else if let Some(slider) = node.element.downcast_ref::<SliderElement>() {
            about_slider(slider)
        } else if let Some(progress) = node.element.downcast_ref::<ProgressElement>() {
            let mut about = Node::new(Role::ProgressIndicator);
            about.set_numeric_value(progress.value.into());
            about.set_min_numeric_value(0.0);
            about.set_max_numeric_value(1.0);
            about
        } else if let Some(kind) = meaning.and_then(|meaning| meaning.kind) {
            match kind {
                Kind::CheckBox => Node::new(Role::CheckBox),
                Kind::Dialog => {
                    let mut about = Node::new(Role::Dialog);
                    about.set_modal();
                    about
                }
                Kind::Menu => Node::new(Role::Menu),
                Kind::MenuItem => Node::new(Role::MenuItem),
            }
        } else if node.on_click.is_some() {
            Node::new(Role::Button)
        } else if node.style.scroll {
            Node::new(Role::ScrollView)
        } else if description.is_none() {
            Node::new(Role::GenericContainer)
        } else if node.children.is_empty() || node.element.downcast_ref::<ImageElement>().is_some()
        {
            Node::new(Role::Image)
        } else {
            Node::new(Role::Group)
        };
        if let Some(description) = description {
            about.set_label(description);
        }
        if let Some(meaning) = meaning.filter(|meaning| !meaning.tooltip.is_empty()) {
            about.set_tooltip(&*meaning.tooltip);
        }
        if let Some(selected) = meaning.and_then(|meaning| meaning.selected) {
            about.set_toggled(selected.into());
        }
        about
    }

    fn about_field(&self, typing: &Typing) -> Node {
        let field = self.tree.nodes.get(typing.field);
        let Some(field) = field.and_then(|node| node.element.downcast_ref::<Field>()) else {
            return Node::new(Role::TextInput);
        };
        let mut about = Node::new(match field.lines {
            _ if field.secret => Role::PasswordInput,
            0 | 1 => Role::TextInput,
            _ => Role::MultilineTextInput,
        });
        about.set_value(field.told());
        about.set_placeholder(field.placeholder.as_str());
        about
    }
}

fn about_slider(slider: &SliderElement) -> Node {
    let mut about = Node::new(Role::Slider);
    about.set_numeric_value(slider.value.into());
    about.set_min_numeric_value(0.0);
    about.set_max_numeric_value(1.0);
    about.set_numeric_value_step(SliderElement::STEP.into());
    about.add_action(Action::Increment);
    about.add_action(Action::Decrement);
    if let Some(label) = slider.label {
        about.set_value(label(slider.value));
    }
    about
}

/// Does what a screen reader asks for.
fn act(request: &ActionRequest) {
    let id = tree::NodeId::from(KeyData::from_ffi(request.target_node.0));
    if !with_tree(|t| t.nodes.contains_key(id) && t.is_enabled(id)) {
        return;
    }
    match request.action {
        Action::Click => {
            if let Some(click) = with_tree(|t| t.nodes[id].on_click.clone()) {
                click();
            }
        }
        Action::Focus => focus(Some(id), true),
        Action::Increment => press(id, NamedKey::ArrowUp),
        Action::Decrement => press(id, NamedKey::ArrowDown),
        Action::ScrollIntoView => with_tree(|t| t.request_reveal(id)),
        _ => {}
    }
}

fn press(id: tree::NodeId, key: NamedKey) {
    if let Some(handler) = with_tree(|t| t.nodes[id].on_key.clone()) {
        handler(&KeyEvent::pressed(Key::Named(key)));
    }
}

#[cfg(test)]
mod tests {
    use accesskit_consumer::{NodeRef, Tree as Reading};

    use super::*;
    use crate::geometry::Size;
    use crate::prelude::*;
    use crate::tree::layout::layout;

    /// What a reader finds, one line for each node.
    fn read(view: impl View) -> Vec<String> {
        fn add(node: NodeRef<'_>, lines: &mut Vec<String>) {
            if node.role() != Role::GenericContainer {
                let mut line = format!("{:?}", node.role());
                for text in [node.label(), node.value()].into_iter().flatten() {
                    line += &format!(" {text:?}");
                }
                if let Some(number) = node.numeric_value() {
                    line += &format!(" {number}");
                }
                if let Some(toggled) = node.toggled() {
                    line += &format!(" {toggled:?}");
                }
                if node.is_disabled() {
                    line += " disabled";
                }
                if node.is_focused() {
                    line += " focused";
                }
                lines.push(line);
            }
            node.children().for_each(|child| add(child, lines));
        }

        let font = epaint_default_fonts::UBUNTU_LIGHT;
        register_font("Ubuntu", FontWeight::REGULAR, font).expect("the font is valid");
        let theme = Theme::default().font_family("Ubuntu");
        let node = view.node();
        let update = with_tree(|t| {
            t.root = Some(node);
            layout(t, Size::new(300.0, 600.0), &theme);
            describe(t, "Test", 2.0)
        });
        let mut lines = Vec::new();
        add(Reading::new(update, true).state().root(), &mut lines);
        lines
    }

    #[test]
    fn only_the_topmost_layer_is_told() {
        let window = view! { Stack() }.node();
        with_tree(|t| t.root = Some(window));
        let agreed = signal(true);
        let below = view! { Text("Below") }.node();
        with_tree(|t| t.append(window, below));
        let _dialog = view! {
            Dialog {
                Checkbox(agreed, "Agreed")
                Progress(0.25, description: "Update")
            }
        };
        assert_eq!(
            read(window),
            [
                r#"Window "Test" focused"#,
                r#"Dialog"#,
                r#"CheckBox "Agreed" True"#,
                r#"Label "Agreed""#,
                r#"ProgressIndicator "Update" 0.25"#,
            ]
        );
    }

    fn ask(action: Action, id: tree::NodeId) {
        act(&ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: number(id),
            data: None,
        });
    }

    #[test]
    fn widgets_tell_what_they_are() {
        let (on, chosen) = (signal(true), signal(2));
        let text = signal("Home".to_owned());
        let password = signal("secret".to_owned());
        let lines = read(view! {
            Column {
                Button("Save", enabled: false, on_click: || {})
                Switch(on, description: "Heating")
                Slider(signal(0.5), description: "Volume")
                Chip("Sport", selected: true, on_click: || {})
                Segmented(chosen, options: [(1, "Slow"), (2, "Fast")])
                TextInput(text, description: "Network")
                TextInput(password, secret: true)
                Canvas((), |_, _| {}, height: 10, description: "12 km/h")
                Canvas((), |_, _| {}, height: 10)
            }
        });
        assert_eq!(
            lines,
            [
                r#"Window "Test" focused"#,
                r#"Button "Save" disabled"#,
                r#"Label "Save" disabled"#,
                r#"Switch "Heating" True"#,
                r#"Slider "Volume" 0.5"#,
                r#"Button "Sport" True"#,
                r#"Label "Sport""#,
                r#"Button "Slow" False"#,
                r#"Label "Slow""#,
                r#"Button "Fast" True"#,
                r#"Label "Fast""#,
                r#"TextInput "Network" "Home""#,
                r#"PasswordInput "••••••""#,
                r#"Image "12 km/h""#,
            ]
        );
    }

    #[test]
    fn a_reader_can_use_the_widgets() {
        let (on, level, presses) = (signal(false), signal(0.5), signal(0));
        let switch = view! { Switch(on) }.node();
        let slider = view! { Slider(level) }.node();
        let press = move || presses.update(|p| *p += 1);
        let off = view! { Button("Off", enabled: false, on_click: press) }.node();
        read(view! { Column { (switch) (slider) (off) } });
        ask(Action::Click, switch);
        ask(Action::Increment, slider);
        ask(Action::Click, off);
        ask(Action::Focus, slider);
        assert_eq!((on.get(), presses.get()), (true, 0));
        assert!((level.get() - 0.55).abs() < 1e-6);
        assert_eq!(with_tree(|t| t.focused()), Some(slider));
        // A view that is gone in the meantime.
        with_tree(|t| t.remove(switch));
        ask(Action::Click, switch);
    }

    #[test]
    fn places_are_those_on_the_screen() {
        let second = view! { Stack(size: 50, description: "Second") }.node();
        let list = view! {
            Scroll(height: 60) {
                Stack(size: 50)
                (second)
            }
        }
        .node();
        // The root would fill the window.
        read(view! { Column { (list) } });
        with_tree(|t| t.scroll_to(list, 30.0));
        let update = with_tree(|t| describe(t, "Test", 2.0));
        let (_, about) = update
            .nodes
            .iter()
            .find(|(id, _)| *id == number(second))
            .expect("it is told");
        assert_eq!(about.bounds().map(|area| area.y0), Some(40.0));
    }
}
