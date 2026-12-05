//! Holds a Fonts view on the same font while its layout changes: the preview size slider changes
//! the row height and, in the grid, how many cards share a row, and a plain pixel offset would
//! then show different fonts.
//!
//! Invariant: while the layout keeps changing (a slider drag), the held font does not move, so
//! dragging there and back returns to the same place. It is read from the scroll offset again
//! only on a frame whose layout matches the last one, which is when the user has scrolled.

use egui::{Context, Id};

/// What decides where an item sits in a scrolled view of even rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Layout {
    /// Items per row.
    pub columns: usize,
    /// Distance from one row's top to the next row's.
    pub pitch: f32,
}

impl Layout {
    /// The first item of the row at the top of the view, and how far that row is scrolled past
    /// (0 to 1).
    fn top(self, offset: f32) -> (usize, f32) {
        let rows = if self.pitch > 0.0 { (offset / self.pitch).max(0.0) } else { 0.0 };
        (rows.floor() as usize * self.columns, rows.fract())
    }

    /// The offset that puts `item`'s row at the top of the view, scrolled past by `part`.
    fn offset(self, item: usize, part: f32) -> f32 {
        ((item / self.columns.max(1)) as f32 + part) * self.pitch
    }
}

#[derive(Clone, Copy)]
struct Held {
    layout: Layout,
    item: usize,
    part: f32,
}

/// The scroll offset to force this frame: `Some` when the layout differs from the last frame's.
pub(super) fn restore(ctx: &Context, id: Id, now: Layout) -> Option<f32> {
    let held = ctx.data(|data| data.get_temp::<Held>(id))?;
    (held.layout != now).then(|| now.offset(held.item, held.part))
}

/// Records the frame's layout, and the font at the top of the view unless the layout just changed.
pub(super) fn remember(ctx: &Context, id: Id, now: Layout, offset: f32) {
    ctx.data_mut(|data| {
        let (item, part) = match data.get_temp::<Held>(id) {
            Some(held) if held.layout != now => (held.item, held.part),
            _ => now.top(offset),
        };
        data.insert_temp(id, Held { layout: now, item, part });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &Context, id: Id, layout: Layout, scrolled: f32) -> f32 {
        let offset = restore(ctx, id, layout).unwrap_or(scrolled);
        remember(ctx, id, layout, offset);
        offset
    }

    #[test]
    fn the_top_font_stays_in_the_top_row_when_the_layout_changes() {
        let (ctx, id) = (Context::default(), Id::unique("held"));
        let three = Layout { columns: 3, pitch: 174.0 };
        let offset = frame(&ctx, id, three, 174.0 * 40.5);
        let (item, _) = three.top(offset);
        for layout in [Layout { columns: 2, pitch: 210.0 }, Layout { columns: 1, pitch: 300.0 }, Layout { columns: 6, pitch: 174.0 }] {
            let (first, _) = layout.top(frame(&ctx, id, layout, offset));
            assert!((first..first + layout.columns).contains(&item), "{layout:?}: item {item} left the top row, which starts at {first}");
        }
    }

    #[test]
    fn a_drag_there_and_back_returns_to_the_same_offset() {
        let (ctx, id) = (Context::default(), Id::unique("held"));
        let start = Layout { columns: 3, pitch: 174.0 };
        let before = frame(&ctx, id, start, 174.0 * 7.25);
        for layout in [Layout { columns: 2, pitch: 190.0 }, Layout { columns: 1, pitch: 274.0 }, Layout { columns: 2, pitch: 190.0 }] {
            frame(&ctx, id, layout, before);
        }
        let after = frame(&ctx, id, start, before);
        assert!((after - before).abs() < 0.5, "the view moved from {before} to {after}");
    }

    #[test]
    fn scrolling_with_no_layout_change_is_left_alone() {
        let (ctx, id) = (Context::default(), Id::unique("held"));
        let layout = Layout { columns: 3, pitch: 174.0 };
        frame(&ctx, id, layout, 0.0);
        assert_eq!(restore(&ctx, id, layout), None);
    }
}
