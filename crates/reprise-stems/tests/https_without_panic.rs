//! The model fetcher reaches the TLS setup without panicking: ureq has no crypto
//! provider of its own here, the fetcher has to bring one.

#![cfg(feature = "provision-http")]

use std::net::TcpListener;

#[test]
fn an_https_request_fails_instead_of_panicking() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
    let address = listener.local_addr().expect("loopback address");
    std::thread::spawn(move || listener.incoming().for_each(drop));

    let result = reprise_stems::provision::http_fetcher(&format!("https://{address}/model"));

    assert!(result.is_err());
}
