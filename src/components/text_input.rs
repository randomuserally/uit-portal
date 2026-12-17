use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, Hsla, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ShapedLine, SharedString, TextRun,
    UTF16Selection, UnderlineStyle, Window, canvas, div, fill, point, prelude::*, px, rgb, rgba,
    size,
};

#[derive(Clone, Debug)]
pub enum TextInputEvent {
    Changed,
    Submit,
    Cancel,
}

#[derive(Clone, Debug)]
struct LayoutSnapshot {
    bounds: Bounds<Pixels>,
    line_height: Pixels,
    lines: Vec<(Range<usize>, ShapedLine)>,
    scroll_x: Pixels,
}

pub struct TextInput {
    focus_handle: FocusHandle,
    content: String,
    placeholder: String,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    multiline: bool,
    selecting: bool,
    text_color: Hsla,
    placeholder_color: Hsla,
    selection_color: Hsla,
    cursor_color: Hsla,
    font_size: f32,
    min_height: f32,
    scroll_x: Pixels,
    last_layout: Rc<RefCell<Option<LayoutSnapshot>>>,
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextInput {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: String::new(),
            placeholder: String::new(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            multiline: false,
            selecting: false,
            text_color: rgb(0xe4f0f4).into(),
            placeholder_color: rgb(0x64748b).into(),
            selection_color: rgba(0x38bdf855).into(),
            cursor_color: rgb(0x38bdf8).into(),
            font_size: 12.0,
            min_height: 22.0,
            scroll_x: px(0.0),
            last_layout: Rc::new(RefCell::new(None)),
        }
    }

    pub fn value(&self) -> &str {
        &self.content
    }

    pub fn set_value(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let next = text.into();
        let len = next.len();
        self.content = next;
        self.selected_range = len..len;
        self.selection_reversed = false;
        self.marked_range = None;
        self.scroll_x = px(0.0);
        cx.notify();
    }

    pub fn set_multiline(&mut self, multiline: bool) {
        self.multiline = multiline;
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<String>) {
        self.placeholder = placeholder.into();
    }

    pub fn set_style(
        &mut self,
        text_color: Hsla,
        placeholder_color: Hsla,
        selection_color: Hsla,
        cursor_color: Hsla,
        font_size: f32,
        min_height: f32,
    ) {
        self.text_color = text_color;
        self.placeholder_color = placeholder_color;
        self.selection_color = selection_color;
        self.cursor_color = cursor_color;
        self.font_size = font_size.max(9.0);
        self.min_height = min_height.max(18.0);
    }

    pub fn focus(&self, window: &mut Window) {
        window.focus(&self.focus_handle);
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selected_range = 0..self.content.len();
        self.selection_reversed = false;
        self.marked_range = None;
        cx.notify();
    }

    /// Inserts a snippet at the current cursor / replaces current selection, then emits `Changed`.
    pub fn insert_at_cursor(&mut self, snippet: &str, cx: &mut Context<Self>) {
        let range = self
            .marked_range
            .take()
            .unwrap_or_else(|| self.selected_range.clone());
        let start = self.clamp_to_char_boundary(range.start);
        let end = self.clamp_to_char_boundary(range.end);
        let sanitized = if self.multiline {
            snippet.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            snippet.replace(['\r', '\n'], " ")
        };
        self.content.replace_range(start..end, &sanitized);
        let new_cursor = start + sanitized.len();
        self.selected_range = new_cursor..new_cursor;
        self.selection_reversed = false;
        cx.emit(TextInputEvent::Changed);
        cx.notify();
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn clamp_to_char_boundary(&self, offset: usize) -> usize {
        let mut idx = offset.min(self.content.len());
        while idx > 0 && !self.content.is_char_boundary(idx) {
            idx -= 1;
        }
        idx
    }

    fn prev_char_boundary(&self, offset: usize) -> usize {
        let clamped = self.clamp_to_char_boundary(offset);
        self.content[..clamped]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next_char_boundary(&self, offset: usize) -> usize {
        let clamped = self.clamp_to_char_boundary(offset);
        self.content[clamped..]
            .chars()
            .next()
            .map(|c| clamped + c.len_utf8())
            .unwrap_or(self.content.len())
    }

    fn prev_word_boundary(&self, offset: usize) -> usize {
        let mut idx = self.clamp_to_char_boundary(offset);
        // Skip trailing whitespace / punctuation
        while idx > 0 {
            let prev = self.prev_char_boundary(idx);
            let ch = self.content[prev..idx].chars().next().unwrap_or(' ');
            if is_word_char(ch) {
                break;
            }
            idx = prev;
        }
        // Skip word chars
        while idx > 0 {
            let prev = self.prev_char_boundary(idx);
            let ch = self.content[prev..idx].chars().next().unwrap_or(' ');
            if !is_word_char(ch) {
                break;
            }
            idx = prev;
        }
        idx
    }

    fn next_word_boundary(&self, offset: usize) -> usize {
        let mut idx = self.clamp_to_char_boundary(offset);
        let len = self.content.len();
        // Skip leading non-word chars
        while idx < len {
            let next = self.next_char_boundary(idx);
            let ch = self.content[idx..next].chars().next().unwrap_or(' ');
            if is_word_char(ch) {
                break;
            }
            idx = next;
        }
        // Skip word chars
        while idx < len {
            let next = self.next_char_boundary(idx);
            let ch = self.content[idx..next].chars().next().unwrap_or(' ');
            if !is_word_char(ch) {
                break;
            }
            idx = next;
        }
        idx
    }

    fn line_start_for(&self, offset: usize) -> usize {
        let clamped = self.clamp_to_char_boundary(offset);
        self.content[..clamped]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0)
    }

    fn line_end_for(&self, offset: usize) -> usize {
        let clamped = self.clamp_to_char_boundary(offset);
        self.content[clamped..]
            .find('\n')
            .map(|i| clamped + i)
            .unwrap_or(self.content.len())
    }

    fn word_range_at(&self, offset: usize) -> Range<usize> {
        let clamped = self.clamp_to_char_boundary(offset);
        if self.content.is_empty() {
            return 0..0;
        }
        let mut start = clamped;
        let mut end = clamped;
        let probe_char = self.content[clamped..]
            .chars()
            .next()
            .or_else(|| self.content[..clamped].chars().next_back())
            .unwrap_or(' ');
        let target_is_word = is_word_char(probe_char);

        while start > 0 {
            let prev = self.prev_char_boundary(start);
            let ch = self.content[prev..start].chars().next().unwrap_or(' ');
            if is_word_char(ch) != target_is_word {
                break;
            }
            start = prev;
        }
        while end < self.content.len() {
            let next = self.next_char_boundary(end);
            let ch = self.content[end..next].chars().next().unwrap_or(' ');
            if is_word_char(ch) != target_is_word {
                break;
            }
            end = next;
        }
        start..end
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let clamped = self.clamp_to_char_boundary(offset);
        self.selected_range = clamped..clamped;
        self.selection_reversed = false;
        self.marked_range = None;
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let clamped = self.clamp_to_char_boundary(offset);
        if self.selection_reversed {
            self.selected_range.start = clamped;
        } else {
            self.selected_range.end = clamped;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.marked_range = None;
        cx.notify();
    }

    fn move_vertical(&mut self, delta_lines: isize, select: bool, cx: &mut Context<Self>) {
        let Some(snapshot) = self.last_layout.borrow().clone() else {
            return;
        };
        if snapshot.lines.is_empty() {
            return;
        }
        let cursor = self.cursor_offset();
        let current_line_idx = snapshot
            .lines
            .iter()
            .position(|(r, _)| cursor >= r.start && cursor <= r.end)
            .unwrap_or(snapshot.lines.len().saturating_sub(1));

        let (cur_range, cur_shaped) = &snapshot.lines[current_line_idx];
        let local_offset = cursor.saturating_sub(cur_range.start).min(cur_shaped.len());
        let cursor_x = cur_shaped.x_for_index(local_offset);

        let target_line_idx = (current_line_idx as isize + delta_lines)
            .clamp(0, (snapshot.lines.len() - 1) as isize) as usize;

        if target_line_idx == current_line_idx {
            let edge = if delta_lines < 0 {
                0
            } else {
                self.content.len()
            };
            if select {
                self.select_to(edge, cx);
            } else {
                self.move_to(edge, cx);
            }
            return;
        }

        let (target_range, target_shaped) = &snapshot.lines[target_line_idx];
        let target_local = target_shaped.closest_index_for_x(cursor_x);
        let target_offset = (target_range.start + target_local).min(target_range.end);
        if select {
            self.select_to(target_offset, cx);
        } else {
            self.move_to(target_offset, cx);
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        let Some(snapshot) = self.last_layout.borrow().clone() else {
            return self.content.len();
        };
        if snapshot.lines.is_empty() {
            return 0;
        }
        let rel_y = f32::from(position.y - snapshot.bounds.origin.y).max(0.0);
        let lh = f32::from(snapshot.line_height).max(1.0);
        let line_idx = ((rel_y / lh).floor() as usize).min(snapshot.lines.len() - 1);
        let (range, shaped) = &snapshot.lines[line_idx];
        let rel_x = position.x - snapshot.bounds.origin.x + snapshot.scroll_x;
        let local = if rel_x <= px(0.0) {
            0
        } else {
            shaped.closest_index_for_x(rel_x)
        };
        self.clamp_to_char_boundary((range.start + local).min(range.end))
    }

    fn delete_selection_or_range(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let start = self.clamp_to_char_boundary(range.start);
        let end = self.clamp_to_char_boundary(range.end);
        if start == end {
            return;
        }
        self.content.replace_range(start..end, "");
        self.selected_range = start..start;
        self.selection_reversed = false;
        self.marked_range = None;
        cx.emit(TextInputEvent::Changed);
        cx.notify();
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let shift = ks.modifiers.shift;

        // Never swallow Ctrl+Shift+R (global UI reset failsafe).
        if ctrl && shift && key.eq_ignore_ascii_case("r") {
            return;
        }

        // Clipboard & Select All shortcuts
        if ctrl && !ks.modifiers.alt {
            match key.to_ascii_lowercase().as_str() {
                "a" => {
                    cx.stop_propagation();
                    self.select_all(cx);
                    return;
                }
                "c" => {
                    cx.stop_propagation();
                    if !self.selected_range.is_empty() {
                        let start = self.clamp_to_char_boundary(self.selected_range.start);
                        let end = self.clamp_to_char_boundary(self.selected_range.end);
                        let slice = self.content[start..end].to_string();
                        cx.write_to_clipboard(ClipboardItem::new_string(slice));
                    }
                    return;
                }
                "x" => {
                    cx.stop_propagation();
                    if !self.selected_range.is_empty() {
                        let start = self.clamp_to_char_boundary(self.selected_range.start);
                        let end = self.clamp_to_char_boundary(self.selected_range.end);
                        let slice = self.content[start..end].to_string();
                        cx.write_to_clipboard(ClipboardItem::new_string(slice));
                        self.delete_selection_or_range(start..end, cx);
                    }
                    return;
                }
                "v" => {
                    cx.stop_propagation();
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        self.insert_at_cursor(&text, cx);
                    }
                    return;
                }
                _ => {}
            }
        }

        match key {
            "left" => {
                cx.stop_propagation();
                if shift {
                    let target = if ctrl {
                        self.prev_word_boundary(self.cursor_offset())
                    } else {
                        self.prev_char_boundary(self.cursor_offset())
                    };
                    self.select_to(target, cx);
                } else if !self.selected_range.is_empty() {
                    self.move_to(self.selected_range.start, cx);
                } else {
                    let target = if ctrl {
                        self.prev_word_boundary(self.cursor_offset())
                    } else {
                        self.prev_char_boundary(self.cursor_offset())
                    };
                    self.move_to(target, cx);
                }
            }
            "right" => {
                cx.stop_propagation();
                if shift {
                    let target = if ctrl {
                        self.next_word_boundary(self.cursor_offset())
                    } else {
                        self.next_char_boundary(self.cursor_offset())
                    };
                    self.select_to(target, cx);
                } else if !self.selected_range.is_empty() {
                    self.move_to(self.selected_range.end, cx);
                } else {
                    let target = if ctrl {
                        self.next_word_boundary(self.cursor_offset())
                    } else {
                        self.next_char_boundary(self.cursor_offset())
                    };
                    self.move_to(target, cx);
                }
            }
            "up" => {
                cx.stop_propagation();
                if self.multiline {
                    self.move_vertical(-1, shift, cx);
                } else if shift {
                    self.select_to(0, cx);
                } else {
                    self.move_to(0, cx);
                }
            }
            "down" => {
                cx.stop_propagation();
                if self.multiline {
                    self.move_vertical(1, shift, cx);
                } else if shift {
                    self.select_to(self.content.len(), cx);
                } else {
                    self.move_to(self.content.len(), cx);
                }
            }
            "home" => {
                cx.stop_propagation();
                let target = if ctrl {
                    0
                } else {
                    self.line_start_for(self.cursor_offset())
                };
                if shift {
                    self.select_to(target, cx);
                } else {
                    self.move_to(target, cx);
                }
            }
            "end" => {
                cx.stop_propagation();
                let target = if ctrl {
                    self.content.len()
                } else {
                    self.line_end_for(self.cursor_offset())
                };
                if shift {
                    self.select_to(target, cx);
                } else {
                    self.move_to(target, cx);
                }
            }
            "backspace" => {
                cx.stop_propagation();
                if !self.selected_range.is_empty() {
                    let range = self.selected_range.clone();
                    self.delete_selection_or_range(range, cx);
                } else {
                    let cursor = self.cursor_offset();
                    let start = if ctrl {
                        self.prev_word_boundary(cursor)
                    } else {
                        self.prev_char_boundary(cursor)
                    };
                    self.delete_selection_or_range(start..cursor, cx);
                }
            }
            "delete" => {
                cx.stop_propagation();
                if !self.selected_range.is_empty() {
                    let range = self.selected_range.clone();
                    self.delete_selection_or_range(range, cx);
                } else {
                    let cursor = self.cursor_offset();
                    let end = if ctrl {
                        self.next_word_boundary(cursor)
                    } else {
                        self.next_char_boundary(cursor)
                    };
                    self.delete_selection_or_range(cursor..end, cx);
                }
            }
            "enter" => {
                cx.stop_propagation();
                if self.multiline {
                    self.insert_at_cursor("\n", cx);
                } else {
                    cx.emit(TextInputEvent::Submit);
                }
            }
            "escape" => {
                cx.stop_propagation();
                self.marked_range = None;
                window.blur();
                cx.emit(TextInputEvent::Cancel);
            }
            // Do NOT call stop_propagation() on printable chars or "space":
            // On Windows, GPUI only calls TranslateMessage() -> WM_CHAR / IME
            // when KeyDown is NOT stopped (propagate == true).
            _ => {}
        }
    }

    fn handle_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus_handle);
        self.selecting = true;
        let offset = self.index_for_mouse_position(event.position);
        if event.modifiers.shift {
            self.select_to(offset, cx);
        } else if event.click_count >= 3 {
            if self.multiline {
                let start = self.line_start_for(offset);
                let end = self.line_end_for(offset);
                self.selected_range = start..end;
                self.selection_reversed = false;
                cx.notify();
            } else {
                self.select_all(cx);
            }
        } else if event.click_count == 2 {
            self.selected_range = self.word_range_at(offset);
            self.selection_reversed = false;
            cx.notify();
        } else {
            self.move_to(offset, cx);
        }
    }

    fn handle_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selecting && event.pressed_button == Some(MouseButton::Left) {
            let offset = self.index_for_mouse_position(event.position);
            self.select_to(offset, cx);
        }
    }

    fn handle_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.selecting = false;
    }

    pub fn offset_from_utf16(&self, offset_utf16: usize) -> usize {
        utf16_to_utf8_offset(&self.content, offset_utf16)
    }

    pub fn offset_to_utf16(&self, offset_utf8: usize) -> usize {
        utf8_to_utf16_offset(&self.content, offset_utf8)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn range_to_utf16(&self, range_utf8: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range_utf8.start)..self.offset_to_utf16(range_utf8.end)
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        adjusted_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());

        let start = self.clamp_to_char_boundary(range.start);
        let end = self.clamp_to_char_boundary(range.end);

        let sanitized = if self.multiline {
            new_text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            new_text.replace(['\r', '\n'], " ")
        };

        self.content.replace_range(start..end, &sanitized);
        let new_cursor = start + sanitized.len();
        self.selected_range = new_cursor..new_cursor;
        self.selection_reversed = false;
        self.marked_range = None;

        cx.emit(TextInputEvent::Changed);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());

        let start = self.clamp_to_char_boundary(range.start);
        let end = self.clamp_to_char_boundary(range.end);

        let sanitized = if self.multiline {
            new_text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            new_text.replace(['\r', '\n'], " ")
        };

        self.content.replace_range(start..end, &sanitized);
        if sanitized.is_empty() {
            self.marked_range = None;
        } else {
            self.marked_range = Some(start..(start + sanitized.len()));
        }

        self.selected_range = new_selected_range_utf16
            .as_ref()
            .map(|r| {
                let rel_start = utf16_to_utf8_offset(&sanitized, r.start);
                let rel_end = utf16_to_utf8_offset(&sanitized, r.end);
                (start + rel_start)..(start + rel_end)
            })
            .unwrap_or_else(|| (start + sanitized.len())..(start + sanitized.len()));
        self.selection_reversed = false;

        cx.emit(TextInputEvent::Changed);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let snapshot = self.last_layout.borrow().clone()?;
        let range = self.range_from_utf16(&range_utf16);
        for (idx, (line_range, shaped)) in snapshot.lines.iter().enumerate() {
            if range.start >= line_range.start && range.start <= line_range.end {
                let local_start = range.start.saturating_sub(line_range.start).min(shaped.len());
                let local_end = range
                    .end
                    .min(line_range.end)
                    .saturating_sub(line_range.start)
                    .min(shaped.len());
                let start_x = shaped.x_for_index(local_start) - snapshot.scroll_x;
                let end_x = shaped.x_for_index(local_end) - snapshot.scroll_x;
                let y = bounds.origin.y + snapshot.line_height * (idx as f32);
                return Some(Bounds::from_corners(
                    point(bounds.origin.x + start_x, y),
                    point(bounds.origin.x + end_x.max(start_x + px(2.0)), y + snapshot.line_height),
                ));
            }
        }
        Some(Bounds::new(
            bounds.origin,
            size(px(2.0), snapshot.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let utf8_idx = self.index_for_mouse_position(point);
        Some(self.offset_to_utf16(utf8_idx))
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let focus_handle = self.focus_handle.clone();
        let is_focused = focus_handle.is_focused(window);
        let content = self.content.clone();
        let placeholder = self.placeholder.clone();
        let selected_range = self.selected_range.clone();
        let cursor_offset = self.cursor_offset();
        let marked_range = self.marked_range.clone();
        let multiline = self.multiline;
        let text_color = self.text_color;
        let placeholder_color = self.placeholder_color;
        let selection_color = self.selection_color;
        let cursor_color = self.cursor_color;
        let font_size = px(self.font_size);
        let line_height = px((self.font_size * 1.45).round());
        let line_count = if multiline {
            content.split('\n').count().max(1)
        } else {
            1
        };
        let desired_height = (f32::from(line_height) * line_count as f32).max(self.min_height);
        let last_layout = self.last_layout.clone();
        let prev_scroll_x = self
            .last_layout
            .borrow()
            .as_ref()
            .map(|s| s.scroll_x)
            .unwrap_or(self.scroll_x);

        div()
            .w_full()
            .min_h(px(desired_height))
            .overflow_hidden()
            .cursor(CursorStyle::IBeam)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::handle_mouse_down))
            .on_mouse_move(cx.listener(Self::handle_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::handle_mouse_up))
            .child(
                canvas(
                    move |bounds, window, _cx| {
                        let style = window.text_style();
                        let font = style.font();
                        let mut lines: Vec<(Range<usize>, ShapedLine)> = Vec::new();

                        if content.is_empty() {
                            let placeholder_str: SharedString = placeholder.clone().into();
                            let run = TextRun {
                                len: placeholder_str.len(),
                                font: font.clone(),
                                color: placeholder_color,
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            };
                            let shaped = window.text_system().shape_line(
                                placeholder_str,
                                font_size,
                                &[run],
                                None,
                            );
                            // Empty content still has a single logical range 0..0 for hit-testing
                            let empty_shaped = window.text_system().shape_line(
                                SharedString::default(),
                                font_size,
                                &[],
                                None,
                            );
                            lines.push((0..0, empty_shaped));
                            return (bounds, lines, Some(shaped));
                        }

                        let mut line_start = 0usize;
                        for raw_line in content.split('\n') {
                            let line_end = line_start + raw_line.len();
                            let line_str: SharedString = raw_line.to_string().into();

                            let mut runs = Vec::new();
                            if let Some(marked) = &marked_range {
                                let m_start = marked.start.clamp(line_start, line_end) - line_start;
                                let m_end = marked.end.clamp(line_start, line_end) - line_start;
                                if m_start > 0 {
                                    runs.push(TextRun {
                                        len: m_start,
                                        font: font.clone(),
                                        color: text_color,
                                        background_color: None,
                                        underline: None,
                                        strikethrough: None,
                                    });
                                }
                                if m_end > m_start {
                                    runs.push(TextRun {
                                        len: m_end - m_start,
                                        font: font.clone(),
                                        color: text_color,
                                        background_color: None,
                                        underline: Some(UnderlineStyle {
                                            color: Some(text_color),
                                            thickness: px(1.0),
                                            wavy: false,
                                        }),
                                        strikethrough: None,
                                    });
                                }
                                if m_end < raw_line.len() {
                                    runs.push(TextRun {
                                        len: raw_line.len() - m_end,
                                        font: font.clone(),
                                        color: text_color,
                                        background_color: None,
                                        underline: None,
                                        strikethrough: None,
                                    });
                                }
                            } else if !raw_line.is_empty() {
                                runs.push(TextRun {
                                    len: raw_line.len(),
                                    font: font.clone(),
                                    color: text_color,
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                });
                            }

                            let shaped = window.text_system().shape_line(
                                line_str,
                                font_size,
                                &runs,
                                None,
                            );
                            lines.push((line_start..line_end, shaped));
                            line_start = line_end + 1;
                        }

                        (bounds, lines, None)
                    },
                    move |bounds, (_, lines, placeholder_line), window, cx| {
                        // Register native OS / IME input handler for this focused input.
                        window.handle_input(
                            &focus_handle,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );

                        // Compute horizontal scroll for single-line inputs so cursor stays visible.
                        let mut scroll_x = if multiline { px(0.0) } else { prev_scroll_x };
                        if !multiline {
                            if let Some((line_range, shaped)) = lines.first() {
                                let local_cursor = cursor_offset
                                    .saturating_sub(line_range.start)
                                    .min(shaped.len());
                                let cursor_x = shaped.x_for_index(local_cursor);
                                let view_w = (bounds.size.width - px(4.0)).max(px(16.0));
                                if cursor_x < scroll_x {
                                    scroll_x = cursor_x;
                                } else if cursor_x > scroll_x + view_w {
                                    scroll_x = cursor_x - view_w;
                                }
                                if shaped.width <= view_w {
                                    scroll_x = px(0.0);
                                }
                            }
                        }

                        *last_layout.borrow_mut() = Some(LayoutSnapshot {
                            bounds,
                            line_height,
                            lines: lines.clone(),
                            scroll_x,
                        });

                        // Paint placeholder if empty
                        if let Some(ph) = placeholder_line {
                            let _ = ph.paint(bounds.origin, line_height, window, cx);
                        } else {
                            // 1. Selection highlight quads
                            if !selected_range.is_empty() {
                                for (idx, (line_range, shaped)) in lines.iter().enumerate() {
                                    if selected_range.end <= line_range.start
                                        || selected_range.start > line_range.end
                                    {
                                        continue;
                                    }
                                    let sel_start = selected_range
                                        .start
                                        .max(line_range.start)
                                        - line_range.start;
                                    let sel_end = selected_range
                                        .end
                                        .min(line_range.end)
                                        - line_range.start;
                                    let x0 = shaped.x_for_index(sel_start) - scroll_x;
                                    let mut x1 = shaped.x_for_index(sel_end) - scroll_x;
                                    // Highlight newline break if selection spans past end of line
                                    if selected_range.end > line_range.end {
                                        x1 += px(6.0);
                                    }
                                    if x1 > x0 {
                                        let y = bounds.origin.y + line_height * (idx as f32);
                                        let quad_bounds = Bounds::from_corners(
                                            point(bounds.origin.x + x0.max(px(0.0)), y),
                                            point(
                                                (bounds.origin.x + x1).min(bounds.right()),
                                                y + line_height,
                                            ),
                                        );
                                        window.paint_quad(fill(quad_bounds, selection_color));
                                    }
                                }
                            }

                            // 2. Shaped text lines
                            for (idx, (_, shaped)) in lines.iter().enumerate() {
                                let origin = point(
                                    bounds.origin.x - scroll_x,
                                    bounds.origin.y + line_height * (idx as f32),
                                );
                                let _ = shaped.paint(origin, line_height, window, cx);
                            }
                        }

                        // 3. Cursor caret when focused
                        if is_focused {
                            for (idx, (line_range, shaped)) in lines.iter().enumerate() {
                                if cursor_offset >= line_range.start
                                    && cursor_offset <= line_range.end
                                {
                                    let local = cursor_offset
                                        .saturating_sub(line_range.start)
                                        .min(shaped.len());
                                    let cx_pos = shaped.x_for_index(local) - scroll_x;
                                    let y = bounds.origin.y + line_height * (idx as f32);
                                    let caret_bounds = Bounds::new(
                                        point(
                                            (bounds.origin.x + cx_pos).clamp(
                                                bounds.origin.x,
                                                (bounds.right() - px(1.5)).max(bounds.origin.x),
                                            ),
                                            y + px(1.0),
                                        ),
                                        size(px(1.5), (line_height - px(2.0)).max(px(10.0))),
                                    );
                                    window.paint_quad(fill(caret_bounds, cursor_color));
                                    break;
                                }
                            }
                        }
                    },
                )
                .w_full()
                .h(px(desired_height)),
            )
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub fn utf16_to_utf8_offset(text: &str, offset_utf16: usize) -> usize {
    let mut utf8_offset = 0;
    let mut utf16_count = 0;
    for ch in text.chars() {
        if utf16_count >= offset_utf16 {
            break;
        }
        utf16_count += ch.len_utf16();
        utf8_offset += ch.len_utf8();
    }
    utf8_offset
}

pub fn utf8_to_utf16_offset(text: &str, offset_utf8: usize) -> usize {
    let mut utf16_offset = 0;
    let mut utf8_count = 0;
    for ch in text.chars() {
        if utf8_count >= offset_utf8 {
            break;
        }
        utf8_count += ch.len_utf8();
        utf16_offset += ch.len_utf16();
    }
    utf16_offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_utf8_roundtrip_with_vietnamese_diacritics_and_emoji() {
        let sample = "Tiếng Việt có dấu 🎓 #0a627d";
        for (byte_idx, _) in sample.char_indices() {
            let u16_idx = utf8_to_utf16_offset(sample, byte_idx);
            let back = utf16_to_utf8_offset(sample, u16_idx);
            assert_eq!(back, byte_idx);
        }
        let end_u16 = utf8_to_utf16_offset(sample, sample.len());
        assert_eq!(utf16_to_utf8_offset(sample, end_u16), sample.len());
        // Out-of-bounds clamps cleanly without panicking
        assert_eq!(utf16_to_utf8_offset(sample, 9999), sample.len());
    }

    #[test]
    fn vietnamese_word_char_classification() {
        assert!(is_word_char('ế'));
        assert!(is_word_char('ư'));
        assert!(is_word_char('đ'));
        assert!(is_word_char('_'));
        assert!(!is_word_char(' '));
        assert!(!is_word_char('.'));
    }
}
