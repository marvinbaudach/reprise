//! `NET-1a`: a release-cover cell asks the gate before it fetches, whatever
//! stands in for the network. A shut gate leaves `started` clear, so the cell
//! can still fetch once the gate opens.

use super::*;

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn net_1a_a_release_cover_cell_fetches_only_while_the_gate_is_open() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let fetches = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let recorded = fetches.clone();
    let _observer = override_cover_fetch(move |mbid| {
        recorded.borrow_mut().push(mbid.to_owned());
        reprise_core::cover_download::ReleaseGroupCover::Fallback
    });
    let _state = override_cover_state(|_| reprise_core::cover_download::CoverState::Unknown);
    let cover = LazyReleaseCover::new_unbound(40);
    let mbid = "11111111-1111-1111-1111-111111111111";
    cover.set_release(mbid, "Falling Leaves");
    let start = || {
        start_fetch(
            &cover.picture,
            &cover.mbid,
            &cover.artist,
            &cover.started,
            &cover.portrait_request,
        );
    };

    super::super::release_cover_gate::set_network_allowed(false);
    start();
    assert!(
        fetches.borrow().is_empty(),
        "a shut gate must keep the cell off the network"
    );
    assert!(cover.started.text().is_empty());

    super::super::release_cover_gate::set_network_allowed(true);
    start();
    assert_eq!(fetches.borrow().as_slice(), [mbid]);
}
