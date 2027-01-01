#![forbid(unsafe_code)]

#[path = "../src/gui_scroll_anchor_prototype.rs"]
mod gui_scroll_anchor_prototype;
use gui_scroll_anchor_prototype::*;

fn item(key: u32, height: u32) -> Measurement {
    Measurement { key, height }
}

fn anchor(key: u32, offset: u32) -> Option<Anchor> {
    Some(Anchor { key, offset })
}

#[test]
fn expanding_note_list_preserves_the_visible_note_offset() {
    let before = [item(1, 40), item(2, 80), item(3, 60)];
    let after = [item(9, 20), item(1, 100), item(2, 100), item(3, 60)];
    let state = reanchor(&before, 40, 55, &after, 40).unwrap();
    assert_eq!(state.top, 135);
    assert_eq!(state.anchor, anchor(2, 15));
    assert_eq!(state.content_height, 280);
}

#[test]
fn removal_and_zero_height_fall_back_in_old_order() {
    let before = [item(1, 50), item(2, 60), item(3, 40), item(4, 80)];
    let after = [item(1, 50), item(2, 0), item(4, 80), item(3, 40)];
    let result = reanchor(&before, 20, 60, &after, 20).unwrap();
    assert_eq!(result.top, 130);
    assert_eq!(result.anchor, anchor(3, 0));
    let after = [item(1, 50)];
    let result = reanchor(&before, 10, 60, &after, 10).unwrap();
    assert_eq!(result.anchor, anchor(1, 0));
    let after = [item(10, 100)];
    let result = reanchor(&before, 10, 60, &after, 10).unwrap();
    assert_eq!(result.anchor, anchor(10, 60));
}

#[test]
fn shrinking_anchor_clamps_offset_and_viewport_resize_clamps_bottom() {
    let before = [item(1, 20), item(2, 100), item(3, 100)];
    let after = [item(1, 20), item(2, 10), item(3, 100)];
    let result = reanchor(&before, 10, 105, &after, 10).unwrap();
    assert_eq!(result.anchor, anchor(2, 9));
    let result = reanchor(&before, 10, 105, &after, 120).unwrap();
    assert_eq!(result.top, 10);
    assert_eq!(result.anchor, anchor(1, 10));
    let result = reanchor(&before, 10, 105, &after, 200).unwrap();
    assert_eq!(result.top, 0);
}

#[test]
fn empty_zero_height_and_zero_viewport_are_defined() {
    assert_eq!(scroll(&[], 20, 90).unwrap().anchor, None);
    assert_eq!(scroll(&[item(1, 0)], 20, 90).unwrap().anchor, None);
    let result = scroll(&[item(1, 0), item(2, 100)], 20, 0).unwrap();
    assert_eq!(result.anchor, anchor(2, 0));
    let result = reanchor(&[item(1, 100)], 20, 40, &[item(1, 100)], 0).unwrap();
    assert_eq!(result.top, 0);
    assert_eq!(result.anchor, None);
    let result = reanchor(&[item(1, 100)], 0, 40, &[item(1, 100)], 20).unwrap();
    assert_eq!(result.anchor, anchor(1, 0));
}

#[test]
fn duplicate_overflow_and_viewport_limits_reject_both_snapshots() {
    assert_eq!(
        scroll(&[item(1, 0), item(1, 1)], 20, 0),
        Err(Error::DuplicateKey(1))
    );
    let max = [item(1, u32::MAX)];
    assert_eq!(scroll(&max, 1, u32::MAX).unwrap().top, u32::MAX - 1);
    assert_eq!(
        scroll(&[item(1, u32::MAX), item(2, 1)], 1, 0),
        Err(Error::HeightOverflow)
    );
    assert!(scroll(&max, MAX_VIEWPORT, 0).is_ok());
    assert_eq!(
        scroll(&max, MAX_VIEWPORT + 1, 0),
        Err(Error::ViewportTooLarge)
    );
    assert_eq!(
        reanchor(&max, 1, 0, &[item(2, 1), item(2, 2)], 1),
        Err(Error::DuplicateKey(2))
    );
    assert_eq!(
        reanchor(&max, MAX_VIEWPORT + 1, 0, &max, 1),
        Err(Error::ViewportTooLarge)
    );
}

#[test]
fn exact_measurement_budget_is_accepted_and_one_over_is_rejected() {
    let mut items: Vec<_> = (0..MAX_ITEMS as u32).map(|key| item(key, 1)).collect();
    let result = scroll(&items, 1, u32::MAX).unwrap();
    assert_eq!(result.anchor, anchor(MAX_ITEMS as u32 - 1, 0));
    assert_eq!(reanchor(&items, 1, 200, &items, 1).unwrap().top, 200);
    items.push(item(MAX_ITEMS as u32, 1));
    assert_eq!(scroll(&items, 1, 0), Err(Error::TooManyItems));
    assert_eq!(reanchor(&[], 1, 0, &items, 1), Err(Error::TooManyItems));
}

#[test]
fn identical_layout_is_idempotent_and_scroll_range_is_clamped() {
    let items = [item(1, 3), item(2, 0), item(3, 7), item(4, 9)];
    for viewport in 0..=21 {
        for top in 0..=25 {
            assert_eq!(
                reanchor(&items, viewport, top, &items, viewport).unwrap(),
                scroll(&items, viewport, top).unwrap()
            );
        }
    }
}
