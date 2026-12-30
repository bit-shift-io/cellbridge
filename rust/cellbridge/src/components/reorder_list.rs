//! A list whose rows are reordered by dragging a grip at their left edge. Taps
//! and scrolling anywhere else keep working, so a row's own buttons still do
//! their job. Adapted from qlaunch's group editor, without its edge scrolling:
//! the lists here are short enough to sit on screen.

use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Layout, Renderer, Shell, layout, mouse, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector, touch, window};

pub struct Entry<'a, M> {
    pub id: String,
    pub content: Element<'a, M>,
}

/// Where a list sits and how it is cut up. Rows all share one height.
#[derive(Clone, Copy)]
pub struct Metrics {
    pub row_height: f32,
    pub gap: f32,
    /// The grip's width: the part of a row that starts a drag.
    pub grip_width: f32,
    /// The window y at which the page's scrollable starts. Touch positions are in
    /// window coordinates, the layout is in scrolled content coordinates.
    pub scrollable_top: f32,
}

pub struct ReorderList<'a, M> {
    entries: Vec<Entry<'a, M>>,
    metrics: Metrics,
    /// Called once on release with the row's id and the place it was dropped in.
    on_move: Box<dyn Fn(String, usize) -> M + 'a>,
}

impl<'a, M> ReorderList<'a, M> {
    pub fn new(entries: Vec<Entry<'a, M>>, metrics: Metrics, on_move: impl Fn(String, usize) -> M + 'a) -> Self {
        Self { entries, metrics, on_move: Box::new(on_move) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Pointer {
    Mouse,
    Touch(touch::Finger),
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    index: usize,
    pointer: Pointer,
    /// The pointer in window coordinates.
    position: Point,
    grab_offset: f32,
}

#[derive(Default)]
struct State {
    keys: Vec<String>,
    drag: Option<Drag>,
}

fn stride(m: Metrics) -> f32 { m.row_height + m.gap }

/// How far the page is scrolled: the viewport's top in content coordinates is the
/// scrollable's window top plus the scroll.
pub fn scroll_offset(viewport: Rectangle, m: Metrics) -> f32 { (viewport.y - m.scrollable_top).max(0.0) }

/// The place a row dragged to `pointer_y` (window) would be dropped in.
pub fn destination(pointer_y: f32, grab_offset: f32, list_top: f32, offset: f32, count: usize, m: Metrics) -> usize {
    let top = pointer_y + offset - grab_offset - list_top;
    (((top + m.row_height / 2.0) / stride(m)).floor().max(0.0) as usize).min(count.saturating_sub(1))
}

/// How far a row is shifted while another is dragged: the dragged row follows the
/// pointer, the rows it passes make room.
pub fn shift(dragged: usize, target: usize, pointer_top: f32, count: usize, index: usize, m: Metrics) -> f32 {
    if index == dragged {
        pointer_top.clamp(0.0, count.saturating_sub(1) as f32 * stride(m)) - index as f32 * stride(m)
    } else if dragged < index && index <= target {
        -stride(m)
    } else if target <= index && index < dragged {
        stride(m)
    } else {
        0.0
    }
}

fn row_shift(drag: Option<Drag>, bounds: Rectangle, count: usize, index: usize, offset: f32, m: Metrics) -> Vector {
    let Some(d) = drag else { return Vector::ZERO };
    let target = destination(d.position.y, d.grab_offset, bounds.y, offset, count, m);
    let pointer_top = d.position.y + offset - d.grab_offset - bounds.y;
    Vector::new(0.0, shift(d.index, target, pointer_top, count, index, m))
}

impl<M: Clone> Widget<M, iced::Theme, iced::Renderer> for ReorderList<'_, M> {
    fn size(&self) -> Size<Length> { Size::new(Length::Fill, Length::Shrink) }

    fn tag(&self) -> tree::Tag { tree::Tag::of::<State>() }

    fn state(&self) -> tree::State {
        tree::State::new(State { keys: self.entries.iter().map(|e| e.id.clone()).collect(), drag: None })
    }

    fn children(&self) -> Vec<Tree> { self.entries.iter().map(|e| Tree::new(&e.content)).collect() }

    fn diff(&self, tree: &mut Tree) {
        let keys: Vec<_> = self.entries.iter().map(|e| e.id.clone()).collect();
        let state = tree.state.downcast_mut::<State>();
        if state.keys != keys {
            state.keys = keys;
            state.drag = None;
            tree.children = self.children();
        } else {
            tree.diff_children(&self.entries.iter().map(|e| &e.content).collect::<Vec<_>>());
        }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let m = self.metrics;
        let height = if self.entries.is_empty() { 0.0 } else { self.entries.len() as f32 * stride(m) - m.gap };
        let size = limits.resolve(Length::Fill, height, Size::ZERO);
        let children = self.entries.iter_mut().zip(&mut tree.children).enumerate().map(|(index, (entry, tree))| {
            entry.content.as_widget_mut()
                .layout(tree, renderer, &layout::Limits::new(Size::new(size.width, m.row_height), Size::new(size.width, m.row_height)))
                .move_to(Point::new(0.0, index as f32 * stride(m)))
        }).collect();
        layout::Node::with_children(size, children)
    }

    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &iced::Theme, style: &renderer::Style,
            layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let Some(clip) = layout.bounds().intersection(viewport) else { return };
        let drag = tree.state.downcast_ref::<State>().drag;
        // The lifted row is drawn last so it floats above the rows it passes.
        let order = (0..self.entries.len()).filter(|i| drag.is_none_or(|d| d.index != *i)).chain(drag.map(|d| d.index));
        let offset = scroll_offset(*viewport, self.metrics);
        renderer.with_layer(clip, |renderer| {
            for index in order {
                let by = row_shift(drag, layout.bounds(), self.entries.len(), index, offset, self.metrics);
                let child_viewport = Rectangle::new(viewport.position() - by, viewport.size());
                renderer.with_translation(by, |renderer| {
                    self.entries[index].content.as_widget().draw(
                        &tree.children[index], renderer, theme, style, layout.child(index),
                        if drag.is_some() { mouse::Cursor::Unavailable } else { cursor }, &child_viewport,
                    );
                });
            }
        });
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer,
              clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, viewport: &Rectangle) {
        let m = self.metrics;
        let state = tree.state.downcast_mut::<State>();
        let offset = scroll_offset(*viewport, m);
        if let Some(mut drag) = state.drag {
            let moved = match event {
                Event::Touch(touch::Event::FingerMoved { id, position }) if drag.pointer == Pointer::Touch(*id) => Some(*position),
                Event::Mouse(mouse::Event::CursorMoved { position }) if drag.pointer == Pointer::Mouse => Some(*position - Vector::new(0.0, offset)),
                _ => None,
            };
            if let Some(position) = moved { drag.position = position; }
            let released = match event {
                Event::Touch(touch::Event::FingerLifted { id, position }) if drag.pointer == Pointer::Touch(*id) => { drag.position = *position; true }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if drag.pointer == Pointer::Mouse => true,
                _ => false,
            };
            let cancelled = matches!(event, Event::Touch(touch::Event::FingerLost { id, .. }) if drag.pointer == Pointer::Touch(*id))
                || matches!(event, Event::Window(window::Event::Unfocused));
            if released || cancelled {
                state.drag = None;
                if released && !cancelled {
                    let target = destination(drag.position.y, drag.grab_offset, layout.bounds().y, offset, self.entries.len(), m);
                    if target != drag.index {
                        shell.publish((self.on_move)(self.entries[drag.index].id.clone(), target));
                    }
                }
            } else {
                state.drag = Some(drag);
            }
            if moved.is_some() || released || cancelled { shell.request_redraw(); }
            if matches!(event, Event::Touch(_) | Event::Mouse(_)) { shell.capture_event(); }
            return;
        }
        let press = match event {
            Event::Touch(touch::Event::FingerPressed { id, position }) => Some((Pointer::Touch(*id), *position)),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => cursor.position().map(|p| (Pointer::Mouse, p - Vector::new(0.0, offset))),
            _ => None,
        };
        if let Some((pointer, position)) = press.filter(|(_, p)| viewport.contains(*p + Vector::new(0.0, offset))) {
            let content = position + Vector::new(0.0, offset);
            for (index, child) in layout.children().enumerate() {
                let grip = Rectangle { width: m.grip_width, ..child.bounds() };
                if grip.contains(content) {
                    state.drag = Some(Drag { index, pointer, position, grab_offset: content.y - child.bounds().y });
                    shell.capture_event();
                    shell.request_redraw();
                    return;
                }
            }
        }
        for ((entry, tree), child) in self.entries.iter_mut().zip(&mut tree.children).zip(layout.children()) {
            entry.content.as_widget_mut().update(tree, event, child, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        if tree.state.downcast_ref::<State>().drag.is_some() { return mouse::Interaction::Grabbing; }
        for (index, child) in layout.children().enumerate() {
            let grip = Rectangle { width: self.metrics.grip_width, ..child.bounds() };
            if cursor.is_over(grip) && cursor.is_over(*viewport) { return mouse::Interaction::Grab; }
            let interaction = self.entries[index].content.as_widget().mouse_interaction(&tree.children[index], child, cursor, viewport, renderer);
            if interaction != mouse::Interaction::None { return interaction; }
        }
        mouse::Interaction::None
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn iced::advanced::widget::Operation) {
        for ((entry, tree), child) in self.entries.iter_mut().zip(&mut tree.children).zip(layout.children()) {
            entry.content.as_widget_mut().operate(tree, child, renderer, operation);
        }
    }
}

impl<'a, M: Clone + 'a> From<ReorderList<'a, M>> for Element<'a, M> {
    fn from(list: ReorderList<'a, M>) -> Self { Element::new(list) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: Metrics = Metrics { row_height: 80.0, gap: 8.0, grip_width: 56.0, scrollable_top: 100.0 };

    #[test]
    fn dragging_a_row_down_past_its_neighbours_lands_after_them() {
        // Rows are 88 apart. Grabbed 40 into row 0, list top at 200, no scroll.
        assert_eq!(destination(200.0 + 40.0, 40.0, 200.0, 0.0, 4, M), 0, "not moved");
        assert_eq!(destination(200.0 + 40.0 + 88.0, 40.0, 200.0, 0.0, 4, M), 1);
        assert_eq!(destination(200.0 + 40.0 + 200.0, 40.0, 200.0, 0.0, 4, M), 2);
        assert_eq!(destination(5000.0, 40.0, 200.0, 0.0, 4, M), 3, "clamped to the last place");
        assert_eq!(destination(0.0, 40.0, 200.0, 0.0, 4, M), 0, "clamped to the first place");
    }

    #[test]
    fn scrolling_shifts_the_content_coordinates_of_a_window_position() {
        // Scrolled 150: a finger at window y 340 is over content y 490.
        let viewport = Rectangle { x: 0.0, y: 100.0 + 150.0, width: 1200.0, height: 1500.0 };
        assert_eq!(scroll_offset(viewport, M), 150.0);
        assert_eq!(destination(340.0, 0.0, 400.0, scroll_offset(viewport, M), 4, M), 1);
        assert_eq!(scroll_offset(Rectangle { y: 40.0, ..viewport }, M), 0.0, "never negative");
    }

    #[test]
    fn rows_make_room_for_the_dragged_row_and_close_ranks_behind_it() {
        let stride = 88.0;
        // Row 0 dragged to place 2: rows 1 and 2 move up one place, row 3 stays.
        assert_eq!([0, 1, 2, 3].map(|i| shift(0, 2, 2.0 * stride, 4, i, M)), [2.0 * stride, -stride, -stride, 0.0]);
        // Row 3 dragged to place 1: rows 1 and 2 move down.
        assert_eq!([0, 1, 2, 3].map(|i| shift(3, 1, stride, 4, i, M)), [0.0, stride, stride, stride - 3.0 * stride]);
        // The dragged row cannot leave the list.
        assert_eq!(shift(0, 0, -500.0, 4, 0, M), 0.0);
        assert_eq!(shift(0, 3, 9000.0, 4, 0, M), 3.0 * stride);
    }

    #[test]
    fn the_widget_builds_for_empty_and_filled_lists() {
        #[derive(Clone)]
        struct Moved;
        let empty: Element<'_, Moved> = ReorderList::new(vec![], M, |_, _| Moved).into();
        let filled: Element<'_, Moved> = ReorderList::new(
            vec![Entry { id: "a".into(), content: iced::widget::text("a").into() }, Entry { id: "b".into(), content: iced::widget::text("b").into() }],
            M, |_, _| Moved).into();
        drop((empty, filled));
    }
}
