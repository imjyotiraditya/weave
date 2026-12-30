//! Recording the nodes that changed.

use super::difference::add_difference;
use super::part::{Painted, Part, Placement};
use crate::geometry::Rect;
use crate::graphics::image::Images;
use crate::graphics::paint::{PaintContext, Recorder};
use crate::graphics::region::Region;
use crate::theme::Theme;
use crate::tree::node::{RING_GAP, RING_WIDTH};
use crate::tree::{Node, NodeId, Tree};

pub struct NodePainter<'a> {
    pub images: &'a mut Images,
    pub recorder: &'a mut Recorder,
    pub theme: &'a Theme,
    pub scale: f32,
    /// Redraw every node, changed or not.
    pub all: bool,
}

impl NodePainter<'_> {
    /// Brings a node and everything inside it up to date. Returns the area they
    /// cover on screen.
    pub fn visit(&mut self, tree: &mut Tree, id: NodeId, parent: Placement) -> Rect {
        let Some(node) = tree.nodes.get_mut(id) else {
            return Rect::ZERO;
        };
        let mut placement = parent.of(node);
        if !node.style.enabled {
            placement.opacity *= self.theme.components.interaction.disabled_opacity;
        }
        let before = node.painted.as_ref().map(|p| p.placement);
        let stale = self.all || node.paint_dirty || before != Some(placement);
        if !stale && !node.child_dirty {
            return node.painted.as_ref().map_or(Rect::ZERO, |p| p.reach);
        }
        node.child_dirty = false;
        if !placement.shows(node.bounds, self.scale) {
            // Whatever changes inside waits until it shows again.
            tree.erase(id);
            return Rect::ZERO;
        }
        if stale {
            self.paint(node, &mut tree.damage, placement);
        }
        node.paint_dirty = false;
        let inside = placement.inside(node, self.scale);
        let children = std::mem::take(&mut node.children);
        let mut reach = Rect::ZERO;
        for &child in &children {
            reach = reach.union(&self.visit(tree, child, inside));
        }
        let node = &mut tree.nodes[id];
        node.children = children;
        if let Some(painted) = &mut node.painted {
            reach = reach.union(&painted.visible);
            painted.reach = reach;
        }
        reach
    }

    /// Brings what the node shows up to date and adds what that changes.
    fn paint(&mut self, node: &mut Node, damage: &mut Region, placement: Placement) {
        let own = node.rect.outset(node.outset());
        let in_view = placement.shows(own, self.scale);
        let redraw = self.all || node.paint_dirty;
        let old = node.painted.take();
        let new = match old {
            _ if !in_view => {
                damage.add(old.map_or(Rect::ZERO, |p| p.visible));
                Painted::new(None, placement, self.scale)
            }
            Some(Painted {
                parts: parts @ Some(_),
                visible,
                ..
            }) if !redraw => {
                damage.add(visible);
                let moved = Painted::new(parts, placement, self.scale);
                damage.add(moved.visible);
                moved
            }
            old => {
                let new = Painted::new(Some(self.record(node)), placement, self.scale);
                match old {
                    Some(old) => {
                        add_difference(damage, &old, &new, self.scale);
                        self.recorder.reuse(old.parts.unwrap_or_default());
                    }
                    None => damage.add(new.visible),
                }
                new
            }
        };
        node.painted = Some(new);
    }

    fn record(&mut self, node: &Node) -> Vec<Part> {
        let style = &node.style;
        let (padding, corners) = if self.theme.right_to_left {
            (style.padding.mirrored(), style.corners.mirrored())
        } else {
            (style.padding, style.corners)
        };
        let mut cx = PaintContext {
            recorder: self.recorder,
            images: self.images,
            theme: self.theme,
            scale: self.scale,
            bounds: node.rect.inset(padding),
            corners,
            pressed: node.pressed,
            hovered: node.hovered,
        };
        if style.elevation > 0.0 {
            cx.shadow(node.rect, corners, style.elevation);
        }
        if !style.background.is_transparent() {
            cx.fill_rect(node.rect, corners, style.background);
        }
        let highlight = cx.highlight_opacity();
        if highlight > 0.0 && node.is_interactive() {
            let color = style.highlight.unwrap_or(self.theme.colors.text);
            if !color.is_transparent() {
                cx.fill_rect(node.rect, corners, color.with_opacity(highlight));
            }
        }
        if let Some(border) = style.border {
            cx.stroke_rect(node.rect, corners, border.width, border.color);
        }
        node.element.paint(&mut cx);
        if node.focus_ring {
            let reach = RING_GAP + RING_WIDTH;
            let corners = corners.map(|radius| radius + reach);
            cx.stroke_rect(
                node.rect.outset(reach),
                corners,
                RING_WIDTH,
                self.theme.colors.accent,
            );
        }
        self.recorder.finish()
    }
}
