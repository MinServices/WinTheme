use windows::Win32::Foundation::{POINT, RECT};

use super::dock_smart_hide::{
    compute_dock_slide_rects, evaluate_smart_hide_decision, is_cursor_near_dock_edge, rects_intersect,
};

#[test]
fn smart_hide_only_hides_when_overlapping_or_auto_hide_without_cursor() {
    assert!(!evaluate_smart_hide_decision(false, false, false, false, true));
    assert!(!evaluate_smart_hide_decision(false, true, false, false, false));
    assert!(evaluate_smart_hide_decision(false, true, false, false, true));
    assert!(!evaluate_smart_hide_decision(false, true, true, false, true));
    assert!(!evaluate_smart_hide_decision(false, true, false, true, true));
    assert!(evaluate_smart_hide_decision(true, false, false, false, false));
    assert!(!evaluate_smart_hide_decision(true, false, true, false, false));
}

#[test]
fn rects_intersect_handles_overlap_and_touching_edges() {
    let dock = RECT {
        left: 600,
        top: 990,
        right: 1320,
        bottom: 1070,
    };
    let touching_above = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 990,
    };
    let maximized_overlap = RECT {
        left: 0,
        top: 28,
        right: 1920,
        bottom: 1080,
    };
    assert!(!rects_intersect(touching_above, dock));
    assert!(rects_intersect(maximized_overlap, dock));
}

#[test]
fn cursor_near_dock_edge_triggers_within_edge_band_around_dock() {
    let mon = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let dock = RECT {
        left: 640,
        top: 992,
        right: 1280,
        bottom: 1070,
    };
    // Moving mouse comfortably near the Dock bottom region (e.g. 28px-50px up) reveals immediately.
    assert!(is_cursor_near_dock_edge(POINT { x: 960, y: 1052 }, mon, dock, 0));
    assert!(is_cursor_near_dock_edge(POINT { x: 610, y: 1030 }, mon, dock, 0));
    // Far above Dock or well outside Dock horizontal span does not prematurely reveal.
    assert!(!is_cursor_near_dock_edge(POINT { x: 960, y: 900 }, mon, dock, 0));
    assert!(!is_cursor_near_dock_edge(POINT { x: 200, y: 1078 }, mon, dock, 0));
}

#[test]
fn dock_slide_rects_ease_offscreen_when_hidden_and_settle_at_rest() {
    let back = RECT {
        left: 640,
        top: 992,
        right: 1280,
        bottom: 1070,
    };
    let front = RECT {
        left: 640,
        top: 964,
        right: 1280,
        bottom: 1070,
    };
    let (h_back, h_front, h_alpha) = compute_dock_slide_rects(back, front, 0, 0.0);
    assert!(h_back.top > back.top);
    assert!(h_front.top > front.top);
    assert_eq!(h_alpha, 0);

    let (m_back, _, m_alpha) = compute_dock_slide_rects(back, front, 0, 0.5);
    assert!(m_back.top > back.top && m_back.top < h_back.top);
    assert!(m_alpha > 180 && m_alpha < 255);

    let (r_back, r_front, r_alpha) = compute_dock_slide_rects(back, front, 0, 1.0);
    assert_eq!(r_back.top, back.top);
    assert_eq!(r_front.top, front.top);
    assert_eq!(r_alpha, 255);
}
