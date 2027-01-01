//! A one-line text field, which gpui does not have. It works with input methods,
//! so Japanese can be typed. Modelled on gpui's `input` example.

use std::ops::Range;

use gpui::StatefulInteractiveElement;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId,
    InspectorElementId, InteractiveElement, IntoElement, KeyBinding, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Point, Render, ShapedLine, SharedString,
    Style, Styled, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, actions, div, fill,
    point, px, relative, rgb, rgba, size,
};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::theme;

actions!(
    text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
        Submit,
        Cancel,
    ]
);

pub const CONTEXT: &str = "TextInput";
const CURSOR: f32 = 2.0;

/// The key with Command on a Mac, and with Control elsewhere.
macro_rules! control {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

/// Bind the editing keys. Call once, before the first window opens.
pub fn init(cx: &mut App) {
    let context = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new("home", Home, context),
        KeyBinding::new("end", End, context),
        KeyBinding::new(control!("a"), SelectAll, context),
        KeyBinding::new(control!("v"), Paste, context),
        KeyBinding::new(control!("c"), Copy, context),
        KeyBinding::new(control!("x"), Cut, context),
        KeyBinding::new("enter", Submit, context),
        KeyBinding::new("escape", Cancel, context),
    ]);
}

/// What the player did with the field.
pub enum InputEvent {
    /// They pressed Enter. The text is still in the field. In an empty field
    /// Enter leaves it instead, as Escape always does.
    Submitted,
}

/// The text and what is selected in it, in byte offsets.
#[derive(Default)]
struct Line {
    text: String,
    selected: Range<usize>,
    /// The cursor is at the start of the selection, not at its end.
    reversed: bool,
    /// What an input method is still composing.
    marked: Option<Range<usize>>,
}

impl Line {
    fn cursor(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn move_to(&mut self, offset: usize) {
        self.selected = offset..offset;
        self.reversed = false;
    }

    fn select_to(&mut self, offset: usize) {
        let anchor = if self.reversed {
            self.selected.end
        } else {
            self.selected.start
        };
        self.reversed = offset < anchor;
        self.selected = offset.min(anchor)..offset.max(anchor);
    }

    fn before(&self) -> usize {
        let start = self.text[..self.cursor()]
            .grapheme_indices(true)
            .next_back();
        start.map_or(0, |(at, _)| at)
    }

    fn after(&self) -> usize {
        let next = self.text[self.cursor()..].graphemes(true).next();
        self.cursor() + next.map_or(0, str::len)
    }

    /// Put `new` in place of `range`, or else of what is being composed or
    /// selected. Only as much as keeps the text within `limit` characters.
    fn replace(&mut self, range: Option<Range<usize>>, new: &str, limit: usize) -> Range<usize> {
        let range = range
            .or(self.marked.take())
            .unwrap_or(self.selected.clone());
        let kept = self.text.chars().count() - self.text[range.clone()].chars().count();
        let new: String = new
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(limit.saturating_sub(kept))
            .collect();
        self.text.replace_range(range.clone(), &new);
        self.marked = None;
        let placed = range.start..range.start + new.len();
        self.move_to(placed.end);
        placed
    }

    fn utf16(&self, offset: usize) -> usize {
        self.text[..offset].encode_utf16().count()
    }

    fn range_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.utf16(range.start)..self.utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        from_utf16(&self.text, range.start)..from_utf16(&self.text, range.end)
    }
}

/// The byte offset of a UTF-16 offset, which operating systems count in.
fn from_utf16(text: &str, offset: usize) -> usize {
    let mut count = 0;
    let at = text.char_indices().find(|(_, c)| {
        let reached = count >= offset;
        count += c.len_utf16();
        reached
    });
    at.map_or(text.len(), |(at, _)| at)
}

pub struct TextInput {
    focus: FocusHandle,
    line: Line,
    placeholder: SharedString,
    limit: usize,
    /// How far a long text has moved to the left.
    scrolled: Pixels,
    shown: Option<(ShapedLine, Bounds<Pixels>)>,
    dragging: bool,
}

impl EventEmitter<InputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextInput {
    /// `limit` is the most characters it takes.
    /// What an empty field asks for.
    pub fn set_hint(&mut self, hint: &'static str) {
        self.placeholder = hint.into();
    }

    pub fn new(placeholder: &'static str, limit: usize, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            line: Line::default(),
            placeholder: placeholder.into(),
            limit,
            scrolled: px(0.0),
            shown: None,
            dragging: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.line.text
    }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.line = Line::default();
        self.line.replace(None, text, self.limit);
        cx.notify();
    }

    /// Whether what the player types goes here. Shortcuts of a single key must
    /// not fire then.
    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    fn step(&mut self, back: bool, selecting: bool, cx: &mut Context<Self>) {
        let line = &mut self.line;
        let to = if back { line.before() } else { line.after() };
        if selecting {
            line.select_to(to);
        } else if line.selected.is_empty() {
            line.move_to(to);
        } else if back {
            line.move_to(line.selected.start);
        } else {
            line.move_to(line.selected.end);
        }
        cx.notify();
    }

    fn erase(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.line.selected.is_empty() {
            self.step(back, true, cx);
        }
        self.line.replace(None, "", self.limit);
        cx.notify();
    }

    fn copy(&self, cx: &mut Context<Self>) {
        let selected = &self.line.text[self.line.selected.clone()];
        if !selected.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(selected.into()));
        }
    }

    fn index_at(&self, position: Point<Pixels>) -> usize {
        match &self.shown {
            Some((line, bounds)) if !self.line.text.is_empty() => {
                line.closest_index_for_x(position.x - bounds.left() + self.scrolled)
            }
            _ => 0,
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.dragging = true;
        let at = self.index_at(event.position);
        if event.modifiers.shift {
            self.line.select_to(at);
        } else {
            self.line.move_to(at);
        }
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.dragging {
            self.line.select_to(self.index_at(event.position));
            cx.notify();
        }
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.line.range_from_utf16(&range);
        actual.replace(self.line.range_utf16(&range));
        Some(self.line.text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.line.range_utf16(&self.line.selected),
            reversed: self.line.reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let marked = self.line.marked.as_ref()?;
        Some(self.line.range_utf16(marked))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.line.marked = None;
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.line.range_from_utf16(&range));
        self.line.replace(range, text, self.limit);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.line.range_from_utf16(&range));
        let placed = self.line.replace(range, text, self.limit);
        if let Some(selected) = selected {
            // Counted from the start of the new text.
            let new = &self.line.text[placed.clone()];
            let at = |offset| placed.start + from_utf16(new, offset);
            self.line.selected = at(selected.start)..at(selected.end);
        }
        self.line.marked = (!placed.is_empty()).then_some(placed);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.line.range_from_utf16(&range);
        let (line, _) = self.shown.as_ref()?;
        let x = |index| bounds.left() + line.x_for_index(index) - self.scrolled;
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let index = self.index_at(position).min(self.line.text.len());
        Some(self.line.utf16(index))
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("field")
            .key_context(CONTEXT)
            .role(gpui::Role::TextInput)
            .aria_label(self.placeholder.clone())
            .aria_value(self.line.text.clone())
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .w_full()
            .overflow_hidden()
            .on_action(cx.listener(|this, _: &Backspace, _, cx| this.erase(true, cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.erase(false, cx)))
            .on_action(cx.listener(|this, _: &Left, _, cx| this.step(true, false, cx)))
            .on_action(cx.listener(|this, _: &Right, _, cx| this.step(false, false, cx)))
            .on_action(cx.listener(|this, _: &SelectLeft, _, cx| this.step(true, true, cx)))
            .on_action(cx.listener(|this, _: &SelectRight, _, cx| this.step(false, true, cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                this.line.move_to(0);
                this.line.select_to(this.line.text.len());
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Home, _, cx| {
                this.line.move_to(0);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &End, _, cx| {
                this.line.move_to(this.line.text.len());
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &Cut, _, cx| {
                this.copy(cx);
                if !this.line.selected.is_empty() {
                    this.erase(true, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Paste, _, cx| {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    this.line.replace(None, &text, this.limit);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Submit, window, cx| {
                if this.line.text.is_empty() {
                    window.blur(cx);
                    cx.notify();
                } else {
                    cx.emit(InputEvent::Submitted);
                }
            }))
            .on_action(cx.listener(|_, _: &Cancel, window, cx| {
                window.blur(cx);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                if this.is_focused(window) {
                    window.blur(cx);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_move(cx.listener(Self::mouse_move))
            .child(TextLine { input: cx.entity() })
    }
}

/// Paints the text, the cursor and the selection of a field.
struct TextLine {
    input: Entity<TextInput>,
}

impl Element for TextLine {
    type RequestLayoutState = ();
    type PrepaintState = Option<ShapedLine>;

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
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<ShapedLine> {
        let style = window.text_style();
        let input = self.input.read(cx);
        let line = &input.line;
        let run = |len, marked: bool, color| TextRun {
            len,
            font: style.font(),
            color,
            background_color: None,
            underline: marked.then_some(UnderlineStyle {
                color: Some(color),
                thickness: px(1.0),
                wavy: false,
            }),
            strikethrough: None,
        };
        let (text, runs) = if line.text.is_empty() {
            let text = input.placeholder.clone();
            let runs = vec![run(text.len(), false, rgb(theme::soft()).into())];
            (text, runs)
        } else {
            let marked = line.marked.clone().unwrap_or(0..0);
            let parts = [
                (marked.start, false),
                (marked.len(), true),
                (line.text.len() - marked.end, false),
            ];
            let runs = parts
                .into_iter()
                .filter(|(len, _)| *len > 0)
                .map(|(len, marked)| run(len, marked, style.color))
                .collect();
            (SharedString::from(line.text.clone()), runs)
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let shaped = window
            .text_system()
            .shape_line(text, font_size, &runs, None);

        // Keep the cursor in view.
        let cursor = shaped.x_for_index(line.cursor());
        let room = bounds.size.width - px(CURSOR);
        let longest = (shaped.x_for_index(line.text.len()) - room).max(px(0.0));
        self.input.update(cx, |input, _| {
            let least = (cursor - room).max(px(0.0));
            input.scrolled = input.scrolled.max(least).min(cursor).min(longest);
        });
        Some(shaped)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        shaped: &mut Option<ShapedLine>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(shaped) = shaped.take() else { return };
        let input = self.input.read(cx);
        let focus = input.focus.clone();
        let focused = focus.is_focused(window);
        let (selected, cursor) = (input.line.selected.clone(), input.line.cursor());
        let origin = point(bounds.left() - input.scrolled, bounds.top());
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let height = bounds.size.height;
        if focused && !selected.is_empty() {
            let (from, to) = (
                shaped.x_for_index(selected.start),
                shaped.x_for_index(selected.end),
            );
            let area = Bounds::new(point(origin.x + from, origin.y), size(to - from, height));
            window.paint_quad(fill(area, rgba(theme::ally() << 8 | 0x50)));
        }
        let _ = shaped.paint(
            origin,
            window.line_height(),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        if focused && selected.is_empty() {
            let at = point(origin.x + shaped.x_for_index(cursor), origin.y);
            window.paint_quad(fill(
                Bounds::new(at, size(px(CURSOR), height)),
                rgb(theme::accent()),
            ));
        }
        self.input
            .update(cx, |input, _| input.shown = Some((shaped, bounds)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Line {
        let mut line = Line::default();
        line.replace(None, text, 100);
        line
    }

    #[test]
    fn the_cursor_moves_over_whole_characters() {
        // An accent of its own, and a family of joined emoji.
        let mut line = typed("e\u{301}霊👨‍👩‍👧");
        let mut stops = vec![line.cursor()];
        while line.cursor() > 0 {
            line.move_to(line.before());
            stops.push(line.cursor());
        }
        assert_eq!(stops, [line.text.len(), 6, 3, 0]);
        line.move_to(line.after());
        assert_eq!(line.cursor(), 3);
    }

    #[test]
    fn a_selection_turns_around_its_anchor() {
        let mut line = typed("abcdef");
        line.move_to(3);
        line.select_to(5);
        assert_eq!((line.selected.clone(), line.cursor()), (3..5, 5));
        line.select_to(1);
        assert_eq!((line.selected.clone(), line.cursor()), (1..3, 1));
        line.replace(None, "X", 100);
        assert_eq!((&*line.text, line.cursor()), ("aXdef", 2));
    }

    #[test]
    fn the_text_stays_one_line_within_its_limit() {
        let mut line = Line::default();
        line.replace(None, "霊夢\n巫女", 4);
        assert_eq!(line.text, "霊夢 巫");
        line.replace(Some(0.."霊".len()), "魔理沙", 4);
        assert_eq!(line.text, "魔夢 巫");
    }

    #[test]
    fn composed_text_is_replaced_as_a_whole() {
        let mut line = typed("👻");
        let placed = line.replace(None, "れいむ", 100);
        line.marked = Some(placed);
        line.replace(None, "霊夢", 100);
        assert_eq!((&*line.text, &line.marked), ("👻霊夢", &None));
        assert_eq!(line.range_utf16(&(4..10)), 2..4);
        assert_eq!(line.range_from_utf16(&(2..4)), 4..10);
    }
}
