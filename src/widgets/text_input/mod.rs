//! A field to type a line of text into.

mod field;

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::keyboard::{Key, NamedKey};

use self::field::Field;
use crate::app::clipboard;
use crate::app::input::{PointerEvent, PointerPhase};
use crate::app::keyboard::{KeyEvent, Preedit};
use crate::color::Color;
use crate::geometry::{Corners, Rect};
use crate::reactive::timer::{Timer, timer};
use crate::reactive::{Signal, effect, signal};
use crate::text::editor::{Editor, Motion};
use crate::theme::theme;
use crate::tree::style::{Align, Border, Length, Style};
use crate::tree::{Invalidate, NodeId, Tree, Typing, assign, bind_element, with_tree};
use crate::view;
use crate::views::styled::on_focus;
use crate::views::{IntoProp, Prop, Row, Stack, View, node_view};

/// Time that the caret shows, and that it does not.
const BLINK: Duration = Duration::from_millis(530);
/// Changes of the caret after which it stays, so that nothing runs.
const LAST_BLINK: u32 = 20;
/// Longest time between the clicks of a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// A field to type a line of text into, bound to the signal that holds it.
///
/// ```
/// # use whiplash::prelude::*;
/// let (network, password) = (signal(String::new()), signal(String::new()));
/// let connect = move || println!("{}", network.get_untracked());
/// view! {
///     Column(gap: 12) {
///         TextInput(network, placeholder: "Network", focus: signal(true))
///         TextInput(password, placeholder: "Password", secret: true, on_submit: connect)
///     }
/// };
/// ```
///
/// It works with the usual keys, the mouse, the clipboard and input methods,
/// such as those for Chinese or a keyboard on the screen. It fills the width it
/// is given.
pub struct TextInput {
    node: NodeId,
    field: NodeId,
    typist: Typist,
}

node_view!(TextInput);

/// The state of a field.
#[derive(Clone, Copy)]
struct Typist {
    value: Signal<String>,
    editor: Signal<Editor>,
    preedit: Signal<Preedit>,
    secret: Signal<bool>,
    max_length: Signal<usize>,
    submit: Signal<Option<Rc<dyn Fn()>>>,
    focused: Signal<bool>,
    /// How often the caret appeared or went since the last change.
    blinks: Signal<u32>,
    blinking: Timer,
}

impl TextInput {
    pub fn new(value: Signal<String>) -> Self {
        let typist = Typist::new(value);
        let field = Tree::create(Box::new(Field::default()), Style::default());
        typist.show_in(field);

        let Typist { focused, .. } = typist;
        let border = move || {
            let c = &theme().colors;
            let color = if focused.get() {
                c.accent
            } else {
                c.border_strong
            };
            Border::new(1.0, color)
        };
        let row = view! {
            Row(
                width: Length::Fill,
                height: || Length::Px(theme().components.text_input.height),
                padding_horizontal: || theme().components.text_input.padding_x,
                align: Align::Center,
                corners: || Corners::all(theme().components.text_input.radius),
                background: || theme().colors.surface,
                border: border,
                highlight: Color::TRANSPARENT,
                on_pointer: typist.pointer(field),
                on_key: move |event| typist.key(event),
            ) {
                Stack(width: Length::Fill, clip: true) { (field) }
            }
        };
        let node = row.node();
        on_focus(node, move |now| typist.focus(now));
        with_tree(|t| {
            t.nodes[node].typing = Some(Typing {
                on_preedit: Rc::new(move |preedit| typist.compose(preedit)),
                caret: Rc::new(move || caret_in_window(field)),
                secret: false,
            });
        });
        Self {
            node,
            field,
            typist,
        }
    }

    /// Shown while there is no text.
    pub fn placeholder(self, text: impl IntoProp<String>) -> Self {
        bind_element(
            self.field,
            text.into_prop(),
            Invalidate::Layout,
            |f: &mut Field, v| assign(&mut f.placeholder, v),
        );
        self
    }

    /// Shows dots in place of the letters and keeps the text from being copied.
    pub fn secret(self, secret: impl IntoProp<bool>) -> Self {
        let Self { node, typist, .. } = self;
        secret.into_prop().forward(typist.secret);
        effect(move || {
            let secret = typist.secret.get();
            with_tree(|t| {
                if let Some(typing) = t.nodes.get_mut(node).and_then(|n| n.typing.as_mut()) {
                    typing.secret = secret;
                }
            });
        });
        self
    }

    /// The most letters that can be typed.
    pub fn max_length(self, letters: impl IntoProp<usize>) -> Self {
        letters.into_prop().forward(self.typist.max_length);
        self
    }

    /// Runs `f` when Enter is pressed.
    pub fn on_submit(self, f: impl Fn() + 'static) -> Self {
        self.typist.submit.set(Some(Rc::new(f)));
        self
    }
}

/// The caret of `field` in the window.
fn caret_in_window(field: NodeId) -> Option<Rect> {
    with_tree(|t| {
        let origin = t.screen_origin(field)?;
        let field = t.nodes.get_mut(field)?.element.downcast_mut::<Field>()?;
        Some(field.caret().translate(origin))
    })
}

impl Typist {
    fn new(value: Signal<String>) -> Self {
        let editor = signal(Editor::default());
        effect(move || {
            let text = value.get();
            if editor.with_untracked(|e| e.line().text != text) {
                editor.update(|e| e.set_text(text));
            }
        });
        let blinks = signal(0);
        let blinking = timer(move || blinks.update(|n| *n += 1));
        effect(move || {
            if blinks.get() == LAST_BLINK {
                blinking.stop();
            }
        });
        Self {
            value,
            editor,
            preedit: signal(Preedit::default()),
            secret: signal(false),
            max_length: signal(usize::MAX),
            submit: signal(None),
            focused: signal(false),
            blinks,
            blinking,
        }
    }

    /// Keeps the element of `field` up to date.
    fn show_in(self, field: NodeId) {
        fn follow<T: 'static>(
            field: NodeId,
            value: impl Fn() -> T + 'static,
            kind: Invalidate,
            apply: impl Fn(&mut Field, T) -> bool + 'static,
        ) {
            bind_element(field, Prop::Dynamic(Rc::new(value)), kind, apply);
        }
        let Self { editor, blinks, .. } = self;
        follow(
            field,
            move || editor.with(|e| e.line().clone()),
            Invalidate::Layout,
            |f, v| assign(&mut f.line, v),
        );
        follow(
            field,
            move || self.preedit.get(),
            Invalidate::Layout,
            |f, v| assign(&mut f.preedit, v),
        );
        follow(
            field,
            move || self.secret.get(),
            Invalidate::Layout,
            |f, v| assign(&mut f.secret, v),
        );
        follow(
            field,
            move || self.focused.get(),
            Invalidate::Paint,
            |f, v| assign(&mut f.focused, v),
        );
        follow(
            field,
            move || blinks.get() % 2 == 0,
            Invalidate::Paint,
            |f, v| assign(&mut f.caret_on, v),
        );
    }

    /// Changes the text or the selection.
    fn edit(self, change: impl FnOnce(&mut Editor)) {
        self.editor.update(change);
        let text = self.editor.with_untracked(|e| e.line().text.clone());
        self.value.set_if_changed(text);
        self.show_caret();
    }

    fn insert(self, text: &str) {
        let limit = self.max_length.get_untracked();
        self.edit(|e| e.insert(text, limit));
    }

    fn show_caret(self) {
        self.blinks.set_if_changed(0);
        if self.focused.get_untracked() {
            self.blinking.repeat(BLINK);
        }
    }

    fn focus(self, focused: bool) {
        self.focused.set(focused);
        self.preedit.set_if_changed(Preedit::default());
        self.blinking.stop();
        self.show_caret();
    }

    fn compose(self, preedit: Preedit) {
        let selected = self
            .editor
            .with_untracked(|e| !e.line().selection().is_empty());
        if selected && !preedit.text.is_empty() {
            // It will replace what is selected.
            self.edit(|e| e.delete(Motion::Back));
        }
        self.preedit.set_if_changed(preedit);
        self.show_caret();
    }

    fn copy(self) {
        if !self.secret.get_untracked() {
            self.editor
                .with_untracked(|e| clipboard::copy(e.line().selected()));
        }
    }

    /// Returns whether the key means something here.
    fn key(self, event: &KeyEvent) -> bool {
        if !event.pressed {
            return false;
        }
        if event.is_shortcut()
            && let Key::Character(letter) = &event.key
        {
            return self.shortcut(&letter.to_lowercase(), event.modifiers.shift_key());
        }
        let (extend, by_word) = (event.modifiers.shift_key(), event.is_shortcut());
        let step = |letter, word| if by_word { word } else { letter };
        let (back, forward) = (
            step(Motion::Back, Motion::WordBack),
            step(Motion::Forward, Motion::WordForward),
        );
        match event.key {
            Key::Named(NamedKey::ArrowLeft) => self.edit(|e| e.go(back, extend)),
            Key::Named(NamedKey::ArrowRight) => self.edit(|e| e.go(forward, extend)),
            Key::Named(NamedKey::Home) => self.edit(|e| e.go(Motion::Start, extend)),
            Key::Named(NamedKey::End) => self.edit(|e| e.go(Motion::End, extend)),
            Key::Named(NamedKey::Backspace) => self.edit(|e| e.delete(back)),
            Key::Named(NamedKey::Delete) => self.edit(|e| e.delete(forward)),
            Key::Named(NamedKey::Enter) => {
                let submit = self.submit.get_untracked();
                if let Some(submit) = &submit {
                    submit();
                }
                return submit.is_some();
            }
            _ => match event.written() {
                Some(text) => self.insert(text),
                None => return false,
            },
        }
        true
    }

    fn shortcut(self, letter: &str, shift: bool) -> bool {
        match letter {
            "a" => self.edit(Editor::select_all),
            "c" => self.copy(),
            "x" if self.secret.get_untracked() => {}
            "x" => {
                self.copy();
                self.edit(Editor::delete_selected);
            }
            "v" => {
                if let Some(text) = clipboard::paste() {
                    self.insert(&text);
                }
            }
            "z" if shift => self.edit(Editor::redo),
            "z" => self.edit(Editor::undo),
            "y" => self.edit(Editor::redo),
            _ => return false,
        }
        true
    }

    /// Places the caret and selects: by dragging, a word with two clicks and
    /// everything with three.
    fn pointer(self, field: NodeId) -> impl Fn(PointerEvent) + 'static {
        let last = Cell::new(None::<(Instant, usize)>);
        let clicks = Cell::new(0_u32);
        move |event| {
            let at = with_tree(|t| {
                let node = t.nodes.get_mut(field)?;
                let padding = (event.size.width - node.size.width) / 2.0;
                let field = node.element.downcast_mut::<Field>()?;
                Some(field.byte_at(event.position.x - padding))
            });
            let Some(at) = at else {
                return;
            };
            match event.phase {
                PointerPhase::Down => {
                    let now = Instant::now();
                    let again = last.replace(Some((now, at))).is_some_and(|(then, there)| {
                        there == at && now.duration_since(then) < DOUBLE_CLICK
                    });
                    clicks.set(if again { clicks.get() + 1 } else { 1 });
                    self.preedit.set_if_changed(Preedit::default());
                    self.edit(|e| match clicks.get() {
                        1 => e.place(at, false),
                        2 => e.select_word(at),
                        _ => e.select_all(),
                    });
                }
                PointerPhase::Move if clicks.get() == 1 => self.edit(|e| e.place(at, true)),
                PointerPhase::Move | PointerPhase::Up | PointerPhase::Cancel => {}
            }
        }
    }
}
