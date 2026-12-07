//! `NET-1a` for the Updates popover: New Releases fetches need the module
//! **and** the global online-sources gate.

use crate::ui::updates::news_fetch_allowed;
use reprise_core::modules::{self, NEW_RELEASES_MODULE};

#[test]
fn net_1a_new_releases_fetch_needs_the_gate_and_the_module() {
    let db = crate::test_db::open_fresh().unwrap();
    reprise_core::online_sources::set_enabled(&db, false).unwrap();
    modules::set_enabled(&db, &NEW_RELEASES_MODULE, true).unwrap();
    assert!(
        !news_fetch_allowed(&db),
        "the module alone must not start a fetch while the gate is shut"
    );

    reprise_core::online_sources::set_enabled(&db, true).unwrap();
    assert!(news_fetch_allowed(&db));

    modules::set_enabled(&db, &NEW_RELEASES_MODULE, false).unwrap();
    assert!(
        !news_fetch_allowed(&db),
        "an open gate must not override a module that is off"
    );
}
