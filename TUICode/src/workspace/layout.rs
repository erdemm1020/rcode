//! The tree of splits.
use super::PaneId;
use ratatui::layout::Rect;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Axis {
    /// Panes side by side.
    Row,
    /// Panes on top of each other.
    Column,
}

/// Smallest width and height a drag may leave.
const MIN_WIDTH: u16 = 16;
const MIN_HEIGHT: u16 = 3;

/// The limit between two neighbours of a split, which can be dragged.
#[derive(Clone)]
pub struct Border {
    /// The line between side by side panes; the lower tab bar of stacked ones.
    pub rect: Rect,
    pub axis: Axis,
    /// Which split, and the child before the limit.
    path: Vec<usize>,
    index: usize,
}

pub(super) enum Node {
    Leaf(PaneId),
    /// Children with their share of the space.
    Split(Axis, Vec<(u32, Node)>),
}

fn leaf(id: PaneId) -> (u32, Node) {
    (1, Node::Leaf(id))
}

/// Where each child of a split goes.
fn parts(axis: Axis, area: Rect, children: &[(u32, Node)]) -> Vec<Rect> {
    let count = children.len() as u16;
    // Side by side panes need a line between them; stacked ones have tab bars.
    let (total, gap) = match axis {
        Axis::Row => (area.width, 1),
        Axis::Column => (area.height, 0),
    };
    let room = u64::from(total.saturating_sub(gap * (count - 1)));
    let weights: u64 = children.iter().map(|c| u64::from(c.0)).sum::<u64>().max(1);
    let mut sizes: Vec<u64> = children.iter().map(|c| room * u64::from(c.0) / weights).collect();
    // Cells lost to rounding go to the first children.
    let left = room - sizes.iter().sum::<u64>();
    sizes.iter_mut().take(left as usize).for_each(|s| *s += 1);
    let mut offset = 0;
    sizes
        .into_iter()
        .map(|size| {
            let size = size as u16;
            let part = match axis {
                Axis::Row => Rect { x: area.x + offset, width: size, ..area },
                Axis::Column => Rect { y: area.y + offset, height: size, ..area },
            };
            offset += size + gap;
            part.intersection(area)
        })
        .collect()
}

/// Start and length of a part along the axis.
fn span(axis: Axis, part: Rect) -> (u16, u16) {
    match axis {
        Axis::Row => (part.x, part.width),
        Axis::Column => (part.y, part.height),
    }
}

impl Node {
    fn is_leaf(&self, id: PaneId) -> bool {
        matches!(self, Node::Leaf(leaf) if *leaf == id)
    }

    pub fn leaves(&self, out: &mut Vec<PaneId>) {
        match self {
            Node::Leaf(id) => out.push(*id),
            Node::Split(_, children) => children.iter().for_each(|c| c.1.leaves(out)),
        }
    }

    /// Puts pane `new` after `target`, along `axis`.
    pub fn split(&mut self, target: PaneId, new: PaneId, axis: Axis) {
        match self {
            Node::Leaf(id) if *id == target => {
                *self = Node::Split(axis, vec![leaf(target), leaf(new)]);
            }
            Node::Leaf(_) => {}
            Node::Split(own, children) => {
                match children.iter().position(|c| c.1.is_leaf(target)) {
                    Some(i) if *own == axis => {
                        children.insert(i + 1, leaf(new));
                        // A new neighbour shares the space equally again.
                        children.iter_mut().for_each(|c| c.0 = 1);
                    }
                    _ => children.iter_mut().for_each(|c| c.1.split(target, new, axis)),
                }
            }
        }
    }

    /// Removes a pane; a split left with one child is replaced by it.
    pub fn remove(&mut self, target: PaneId) {
        let Node::Split(_, children) = self else { return };
        children.retain(|c| !c.1.is_leaf(target));
        children.iter_mut().for_each(|c| c.1.remove(target));
        if children.len() == 1
            && let Some((_, only)) = children.pop()
        {
            *self = only;
        }
    }

    pub fn areas(
        &self,
        area: Rect,
        path: &mut Vec<usize>,
        panes: &mut Vec<(PaneId, Rect)>,
        borders: &mut Vec<Border>,
    ) {
        let (axis, children) = match self {
            Node::Leaf(id) => return panes.push((*id, area)),
            Node::Split(axis, children) => (*axis, children),
        };
        let rects = parts(axis, area, children);
        for (index, ((_, child), &part)) in children.iter().zip(&rects).enumerate() {
            path.push(index);
            child.areas(part, path, panes, borders);
            path.pop();
            let Some(&next) = rects.get(index + 1) else { continue };
            let rect = match axis {
                Axis::Row => Rect { x: part.right(), width: 1, ..area },
                Axis::Column => Rect { y: next.y, height: 1, ..area },
            };
            let rect = rect.intersection(area);
            borders.push(Border { rect, axis, path: path.clone(), index });
        }
    }

    /// Moves a border to column or row `position`.
    pub fn resize(&mut self, area: Rect, border: &Border, position: u16) {
        let (mut node, mut area) = (self, area);
        for &step in &border.path {
            let Node::Split(axis, children) = node else { return };
            let Some(&part) = parts(*axis, area, children).get(step) else { return };
            let Some(child) = children.get_mut(step) else { return };
            (node, area) = (&mut child.1, part);
        }
        let Node::Split(axis, children) = node else { return };
        let (axis, i) = (*axis, border.index);
        let mut sizes: Vec<u16> =
            parts(axis, area, children).iter().map(|&p| span(axis, p).1).collect();
        if axis != border.axis || i + 1 >= sizes.len() {
            return; // the layout changed since the border was found
        }
        let start = span(axis, parts(axis, area, children)[i]).0;
        let both = sizes[i] + sizes[i + 1];
        let least = if axis == Axis::Row { MIN_WIDTH } else { MIN_HEIGHT };
        if both < 2 * least {
            return;
        }
        sizes[i] = position.saturating_sub(start).clamp(least, both - least);
        sizes[i + 1] = both - sizes[i];
        for (child, size) in children.iter_mut().zip(sizes) {
            child.0 = u32::from(size).max(1);
        }
    }

    /// The path from here to a pane.
    pub fn path_to(&self, target: PaneId) -> Option<Vec<usize>> {
        match self {
            Node::Leaf(id) => (*id == target).then(Vec::new),
            Node::Split(_, children) => children.iter().enumerate().find_map(|(i, c)| {
                let mut path = c.1.path_to(target)?;
                path.insert(0, i);
                Some(path)
            }),
        }
    }

    /// The border to move so that the pane at `path` gains `delta` cells along
    /// `axis`, and where to move it.
    pub fn growth(
        &self,
        area: Rect,
        path: &[usize],
        axis: Axis,
        delta: i16,
    ) -> Option<(Border, u16)> {
        let (mut node, mut area, mut found) = (self, area, None);
        for (depth, &step) in path.iter().enumerate() {
            let Node::Split(own, children) = node else { break };
            let rects = parts(*own, area, children);
            if *own == axis {
                // The nearest split wins; the last child grows backwards.
                let last = step + 1 == children.len();
                let (start, size) = span(axis, *rects.get(step)?);
                // Between side by side panes the border sits one cell before.
                let gap = u16::from(axis == Axis::Row);
                let position = match last {
                    true => start.saturating_sub(gap).saturating_add_signed(-delta),
                    false => (start + size).saturating_add_signed(delta),
                };
                let index = if last { step.checked_sub(1)? } else { step };
                let border =
                    Border { rect: Rect::default(), axis, path: path[..depth].to_vec(), index };
                found = Some((border, position));
            }
            area = *rects.get(step)?;
            node = &children.get(step)?.1;
        }
        found
    }
}
