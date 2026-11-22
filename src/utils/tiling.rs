use std::{cell::RefCell, rc::Rc};

use crate::state::CONFIG;
use smithay::{
    desktop::{layer_map_for_output, Window, WindowSurface},
    utils::{Logical, Physical, Point, Rectangle, Size},
};
use tracing::debug;

use super::{
    binarytree::{BinaryTree, HorizontalOrVertical},
    workspace::{FerriteWindow, Workspace},
};

pub fn bsp_update_layout(workspace: &mut Workspace) {
    let gaps = CONFIG.gaps;
    // Snapshot the currently rendered locations so layout changes can be animated.
    let old_rendered: Vec<(Window, Point<i32, Logical>)> = workspace
        .ferritewindows()
        .map(|m| (m.window.clone(), m.rec.loc))
        .collect();

    //recalculate the size and location of the windows

    let mut output = layer_map_for_output(workspace.outputs().next().unwrap()).non_exclusive_zone();
    // Tiled windows stop below the top bar and above the dock.
    let top_bar_h = crate::topbar::reserved_height();
    output.loc.y += top_bar_h;
    output.size.h -= top_bar_h;
    output.size.h -= crate::dock::reserved_height();
    let output_full = workspace
        .outputs()
        .next()
        .unwrap()
        .current_mode()
        .unwrap()
        .size;

    match &mut workspace.layout_tree {
        BinaryTree::Empty => {}
        BinaryTree::Window(w) => {
            w.borrow_mut().rec = Rectangle {
                loc: Point::from((
                    gaps.0 + gaps.1 + output.loc.x,
                    gaps.0 + gaps.1 + output.loc.y,
                )),
                size: Size::from((
                    output.size.w - ((gaps.0 + gaps.1) * 2),
                    output.size.h - ((gaps.0 + gaps.1) * 2),
                )),
            };
        }
        BinaryTree::Split {
            left,
            right,
            split,
            ratio,
        } => {
            if let BinaryTree::Window(w) = left.as_mut() {
                generate_layout(
                    right.as_mut(),
                    w,
                    Rectangle {
                        loc: Point::from((gaps.0 + output.loc.x, gaps.0 + output.loc.y)),
                        size: Size::from((
                            output.size.w - (gaps.0 * 2),
                            output.size.h - (gaps.0 * 2),
                        )),
                    },
                    *split,
                    *ratio,
                    Size::from((output_full.w - gaps.0, output_full.h - gaps.0)),
                    gaps,
                )
            }
        }
    }
    debug!("{:#?}", workspace.layout_tree);
    workspace.apply_layout_animation(&old_rendered);
    for ferritewindow in workspace.ferritewindows() {
        match ferritewindow.window.underlying_surface() {
            WindowSurface::Wayland(w) => {
                w.with_pending_state(|state| {
                    state.size = Some(ferritewindow.rec.size);
                });
                w.send_configure();
            }
            WindowSurface::X11(x) => x.configure(Some(ferritewindow.rec)).unwrap(),
        }
    }
}

pub fn generate_layout(
    tree: &mut BinaryTree,
    lastwin: &Rc<RefCell<FerriteWindow>>,
    lastgeo: Rectangle<i32, Logical>,
    split: HorizontalOrVertical,
    ratio: f32,
    output: Size<i32, Physical>,
    gaps: (i32, i32),
) {
    let size = match split {
        HorizontalOrVertical::Horizontal => {
            Size::from(((lastgeo.size.w as f32 * ratio) as i32, lastgeo.size.h))
        }
        HorizontalOrVertical::Vertical => {
            Size::from((lastgeo.size.w, (lastgeo.size.h as f32 * ratio) as i32))
        }
    };

    let loc: Point<i32, Logical> = match split {
        HorizontalOrVertical::Horizontal => Point::from((lastgeo.loc.x, output.h - size.h)),
        HorizontalOrVertical::Vertical => Point::from((output.w - size.w, lastgeo.loc.y)),
    };

    let recgapped = Rectangle {
        size: Size::from((size.w - (gaps.1 * 2), (size.h - (gaps.1 * 2)))),
        loc: Point::from((loc.x + gaps.1, loc.y + gaps.1)),
    };

    lastwin.borrow_mut().rec = recgapped;

    let loc = match split {
        HorizontalOrVertical::Horizontal => Point::from((output.w - size.w, lastgeo.loc.y)),
        HorizontalOrVertical::Vertical => Point::from((lastgeo.loc.x, output.h - size.h)),
    };

    let rec = Rectangle { size, loc };
    let recgapped = Rectangle {
        size: Size::from((size.w - (gaps.1 * 2), (size.h - (gaps.1 * 2)))),
        loc: Point::from((loc.x + gaps.1, loc.y + gaps.1)),
    };
    match tree {
        BinaryTree::Empty => {}
        BinaryTree::Window(w) => w.borrow_mut().rec = recgapped,
        BinaryTree::Split {
            split,
            ratio,
            left,
            right,
        } => {
            if let BinaryTree::Window(w) = left.as_mut() {
                w.borrow_mut().rec = rec;
                generate_layout(right.as_mut(), w, rec, *split, *ratio, output, gaps)
            }
        }
    }
}
