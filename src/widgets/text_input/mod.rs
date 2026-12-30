//! A field to type text into.

mod field;
#[cfg(feature = "accessibility")]
mod runs;

pub(crate) use self::field::Field;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;
use winit::keyboard::{Key, NamedKey};

use self::field::LineMotion;
use crate::app::clipboard;
use crate::app::input::{PointerEvent, PointerPhase};
use crate::app::keyboard::{Compose, KeyEvent, Preedit};
use crate::color::Color;
use crate::geometry::Corners;
use crate::reactive::timer::{Timer, timer};
use crate::reactive::{Signal, effect, signal};
use crate::text::editor::{Editor, Motion};
use crate::theme::theme;
use crate::tree::style::{Border, Justify, Length, Style};
use crate::tree::{Invalidate, NodeId, Tree, Typing, assign, bind_element, with_tree};
use crate::view;
use crate::views::styled::on_focus;
use crate::views::{Column, IntoProp, Prop, Stack, Styled, View, node_view};

/// Time that the caret shows, and that it does not.
const BLINK: Duration = Duration::from_millis(530);
/// Changes of the caret after which it stays, so that nothing runs.
const LAST_BLINK: u32 = 20;
/// Longest time between the clicks of a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// A field to type text into, bound to the signal that holds it. It has one line
/// unless given more.
///
/// ```
/// # use whiplash::prelude::*;
/// let (network, password) = (signal(String::new()), signal(String::new()));
/// let connect = move || println!("{}", network.get_untracked());
/// view! {
///     Column(gap: 12) {
///         TextInput(network, placeholder: "Network", focus: signal(true))
///         TextInput(password, placeholder: "Password", secret: true, on_submit: connect)
///         TextInput(signal(String::new()), placeholder: "Notes", lines: 4)
///     }
/// };
/// ```
///
/// It works with the usual keys, the mouse, the clipboard and input methods,
/// such as those for Chinese or a keyboard on the screen. It fills the width it
/// is given.
pub struct TextInput {
    node: NodeId,
    typist: Typist,
}

node_view!(TextInput);

/// The state of a field.
#[derive(Clone, Copy)]
struct Typist {
    field: NodeId,
    value: Signal<String>,
    editor: Signal<Editor>,
    preedit: Signal<Preedit>,
    secret: Signal<bool>,
    max_length: Signal<usize>,
    lines: Signal<usize>,
    /// Where the caret aims for while it goes up and down.
    aim: Signal<Option<f32>>,
    submit: Signal<Option<Rc<dyn Fn()>>>,
    focused: Signal<bool>,
    /// How often the caret appeared or went since the last change.
    blinks: Signal<u32>,
    blinking: Timer,
}

impl TextInput {
    /// A field that shows and changes `value`.
    pub fn new(value: Signal<String>) -> Self {
        let field = Tree::create(Box::new(Field::default()), Style::default());
        let typist = Typist::new(value, field);
        typist.show();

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
            Column(
                width: Length::Fill,
                height: move || Length::Px(height(typist.lines.get())),
                justify: Justify::Center,
                padding_horizontal: || theme().components.text_input.padding_x,
                padding_vertical: || (height(1) - line_height()) / 2.0,
                corners: || Corners::all(theme().components.text_input.radius),
                background: || theme().colors.surface,
                border: border,
                highlight: Color::TRANSPARENT,
                on_key: move |event| typist.key(event),
            ) {
                Stack(width: Length::Fill, clip: true) { (field) }
            }
        };
        let node = row.node();
        node.on_pointer(typist.pointer(node));
        on_focus(node, move |now| typist.focus(now));
        with_tree(|t| {
            t.nodes[node].typing = Some(Typing {
                on_compose: Rc::new(move |change| typist.compose(change)),
                #[cfg(feature = "accessibility")]
                on_select: Rc::new(move |anchor, caret| {
                    typist.settle();
                    typist.edit(|e| {
                        e.place(anchor, false);
                        e.place(caret, true);
                    });
                }),
                field,
                area: |element| Some(element.downcast_ref::<Field>()?.typing_area()),
            });
        });
        Self { node, typist }
    }

    /// Shown while there is no text.
    pub fn placeholder(self, text: impl IntoProp<String>) -> Self {
        bind_element(
            self.typist.field,
            text.into_prop(),
            Invalidate::Layout,
            |f: &mut Field, v| assign(&mut f.placeholder, v),
        );
        self
    }

    /// Shows dots in place of the letters and keeps the text from being copied.
    pub fn secret(self, secret: impl IntoProp<bool>) -> Self {
        secret.into_prop().forward(self.typist.secret);
        self
    }

    /// The most letters that can be typed.
    pub fn max_length(self, letters: impl IntoProp<usize>) -> Self {
        letters.into_prop().forward(self.typist.max_length);
        self
    }

    /// The number of lines that show at once. With more than one the text wraps,
    /// Enter starts a new line, and what does not fit scrolls.
    pub fn lines(self, lines: impl IntoProp<usize>) -> Self {
        let Self { node, typist, .. } = self;
        lines.into_prop().forward(typist.lines);
        effect(move || {
            let scrolls = typist.lines.get() > 1;
            with_tree(|t| {
                t.apply(node, Invalidate::Layout, |n| {
                    assign(&mut n.style.scroll, scrolls)
                });
            });
        });
        self
    }

    /// Runs `f` when Enter is pressed, with Control in a field of several lines.
    pub fn on_submit(self, f: impl Fn() + 'static) -> Self {
        self.typist.submit.set(Some(Rc::new(f)));
        self
    }
}

fn line_height() -> f32 {
    let theme = theme();
    theme.line_height(theme.components.text_input.text)
}

/// The height of a field that shows this many lines.
fn height(lines: usize) -> f32 {
    let more = lines.saturating_sub(1) as f32 * line_height();
    theme().components.text_input.height + more
}

impl Typist {
    fn new(value: Signal<String>, field: NodeId) -> Self {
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
            field,
            value,
            editor,
            preedit: signal(Preedit::default()),
            secret: signal(false),
            max_length: signal(usize::MAX),
            lines: signal(1),
            aim: signal(None),
            submit: signal(None),
            focused: signal(false),
            blinks,
            blinking,
        }
    }

    /// Keeps the element that shows the text up to date.
    fn show(self) {
        fn follow<T: 'static>(
            field: NodeId,
            value: impl Fn() -> T + 'static,
            kind: Invalidate,
            apply: impl Fn(&mut Field, T) -> bool + 'static,
        ) {
            bind_element(field, Prop::Dynamic(Rc::new(value)), kind, apply);
        }
        let Self {
            field,
            editor,
            blinks,
            ..
        } = self;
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
            move || self.lines.get(),
            Invalidate::Layout,
            |f, v| assign(&mut f.lines, v),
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
        self.aim.set_if_changed(None);
        self.show_caret();
        with_tree(|t| match t.focused() {
            Some(node) if self.focused.get_untracked() => t.request_reveal(node),
            _ => {}
        });
    }

    fn insert(self, text: &str) {
        let limit = self.max_length.get_untracked();
        let multiline = self.lines.get_untracked() > 1;
        self.edit(|e| e.insert(text, limit, multiline));
    }

    fn is_right_to_left(self) -> bool {
        with_tree(|t| {
            let field = t.nodes.get(self.field)?.element.downcast_ref::<Field>()?;
            Some(field.is_right_to_left())
        })
        .unwrap_or_default()
    }

    /// Moves the caret in the text as it is laid out.
    fn go_line(self, motion: LineMotion, extend: bool) {
        let aim = self.aim.get_untracked();
        let target = with_tree(|t| {
            let field = t.nodes.get(self.field)?.element.downcast_ref::<Field>()?;
            Some(field.beside(motion, aim))
        });
        if let Some((at, aim)) = target {
            self.edit(|e| e.place(at, extend));
            if let LineMotion::By(_) = motion {
                self.aim.set(Some(aim));
            }
        }
    }

    fn show_caret(self) {
        self.blinks.set_if_changed(0);
        if self.focused.get_untracked() {
            self.blinking.repeat(BLINK);
        }
    }

    fn focus(self, focused: bool) {
        self.focused.set(focused);
        self.settle();
        self.blinking.stop();
        self.show_caret();
    }

    /// Ends composing, and keeps what the input method wants to be kept.
    fn settle(self) {
        let Preedit { fallback, .. } = self.preedit.get_untracked();
        self.preedit.set_if_changed(Preedit::default());
        if !fallback.is_empty() {
            self.insert(&fallback);
        }
    }

    fn compose(self, change: Compose) {
        let preedit = match change {
            Compose::Show(preedit) => preedit,
            Compose::Delete { index, bytes } => {
                return self.edit(|e| {
                    let from_caret = e.line().caret.saturating_add_signed(index);
                    let start = usize::try_from(index).unwrap_or(from_caret);
                    e.delete_range(start..start.saturating_add(bytes));
                });
            }
        };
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
        let lines = self.lines.get_untracked();
        let step = |letter, word| if by_word { word } else { letter };
        let (back, forward) = (
            step(Motion::Back, Motion::WordBack),
            step(Motion::Forward, Motion::WordForward),
        );
        let (left, right) = if self.is_right_to_left() {
            (forward, back)
        } else {
            (back, forward)
        };
        match event.key {
            Key::Named(NamedKey::ArrowLeft) => self.edit(|e| e.go(left, extend)),
            Key::Named(NamedKey::ArrowRight) => self.edit(|e| e.go(right, extend)),
            Key::Named(NamedKey::Home) if by_word => self.edit(|e| e.go(Motion::Start, extend)),
            Key::Named(NamedKey::End) if by_word => self.edit(|e| e.go(Motion::End, extend)),
            Key::Named(NamedKey::Home) => self.go_line(LineMotion::Start, extend),
            Key::Named(NamedKey::End) => self.go_line(LineMotion::End, extend),
            Key::Named(NamedKey::ArrowUp) if lines > 1 => self.go_line(LineMotion::By(-1), extend),
            Key::Named(NamedKey::ArrowDown) if lines > 1 => self.go_line(LineMotion::By(1), extend),
            Key::Named(NamedKey::PageUp) if lines > 1 => {
                self.go_line(LineMotion::By(1 - lines as isize), extend);
            }
            Key::Named(NamedKey::PageDown) if lines > 1 => {
                self.go_line(LineMotion::By(lines as isize - 1), extend);
            }
            Key::Named(NamedKey::Enter) if lines > 1 && !by_word => self.insert("\n"),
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
    fn pointer(self, node: NodeId) -> impl Fn(PointerEvent) + 'static {
        let last = Cell::new(None::<(Instant, usize)>);
        let clicks = Cell::new(0_u32);
        move |event| {
            let at = with_tree(|t| {
                let inside = t.screen_origin(node)? - t.screen_origin(self.field)?;
                let field = t.nodes[self.field].element.downcast_ref::<Field>()?;
                Some(field.byte_at(event.position + inside))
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
                    self.settle();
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
