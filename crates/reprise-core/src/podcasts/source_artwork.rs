//! Bounded blocking HTTP boundary for podcast, channel, and station artwork.
//!
//! Callers must run this off the UI thread.

use std::fmt;
use std::io::Read;
use std::net::IpAddr;
use std::time::Duration;

use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;

use super::PodcastError;
use crate::net::client::{build_agent_with_resolver, AgentPolicy};

const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;
/// Feeds commonly answer their image URL with a 301 or two (CDN moves, http to https).
const MAX_ARTWORK_REDIRECTS: u32 = 3;

#[derive(Debug)]
struct NonPublicAddress;

impl fmt::Display for NonPublicAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("source artwork resolved to a non-public address")
    }
}

impl std::error::Error for NonPublicAddress {}

#[derive(Debug)]
struct PublicOnlyResolver<R> {
    inner: R,
    /// Production passes [`is_public_ip`]; tests admit their loopback server by name.
    admits: fn(IpAddr) -> bool,
}

impl<R: Resolver> Resolver for PublicOnlyResolver<R> {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let addresses = self.inner.resolve(uri, config, timeout)?;
        // ureq dials only what is returned here, so a dropped address is never connected to.
        // Dropping rather than failing keeps a host usable when DNS64 adds a NAT64 address.
        let mut admitted = self.empty();
        for address in addresses.iter() {
            if (self.admits)(address.ip()) {
                admitted.push(*address);
            }
        }
        if admitted.is_empty() {
            return Err(ureq::Error::Other(Box::new(NonPublicAddress)));
        }
        Ok(admitted)
    }
}

pub fn fetch(url: &str) -> Result<Vec<u8>, PodcastError> {
    let url = validate_remote_url(url)?;
    fetch_with_resolver(&url, DefaultResolver::default(), is_public_ip)
}

/// Artwork hosts must be public: a few redirects, no proxy, statuses read by the caller.
///
/// The redirect limit is safe because the guard does not rest on it: every connection,
/// including each redirect hop, resolves through [`PublicOnlyResolver`], and ureq never
/// follows a redirect to a non-HTTP(S) scheme.
const fn agent_policy() -> AgentPolicy {
    AgentPolicy {
        timeout: HTTP_TIMEOUT,
        status_as_error: false,
        https_only: false,
        max_redirects: Some(MAX_ARTWORK_REDIRECTS),
        proxy_from_env: false,
    }
}

fn fetch_with_resolver(
    url: &url::Url,
    resolver: impl Resolver,
    admits: fn(IpAddr) -> bool,
) -> Result<Vec<u8>, PodcastError> {
    let response = build_agent_with_resolver(
        agent_policy(),
        PublicOnlyResolver {
            inner: resolver,
            admits,
        },
    )
    .get(url.as_str())
    .call()
    .map_err(classify_transport)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(PodcastError::HttpStatus(status));
    }
    read_bounded(response.into_body().into_reader())
}

fn validate_remote_url(value: &str) -> Result<url::Url, PodcastError> {
    let url = url::Url::parse(value).map_err(|error| PodcastError::Parse(error.to_string()))?;
    let Some(host) = url.host() else {
        return Err(PodcastError::Parse(
            "source artwork must use HTTP or HTTPS".into(),
        ));
    };
    let (local_name, unsafe_literal) = match host {
        url::Host::Domain(host) => {
            let host = host.to_ascii_lowercase();
            (
                host == "localhost"
                    || host.ends_with(".localhost")
                    || host.ends_with(".local")
                    || host.ends_with(".internal"),
                false,
            )
        }
        url::Host::Ipv4(ip) => (false, !is_public_ip(ip.into())),
        url::Host::Ipv6(ip) => (false, !is_public_ip(ip.into())),
    };
    if !matches!(url.scheme(), "http" | "https") || local_name || unsafe_literal {
        return Err(PodcastError::Parse(
            "source artwork must use a public HTTP or HTTPS host".into(),
        ));
    }
    Ok(url)
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [first, second, third, _] = ip.octets();
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_documentation()
                && !ip.is_multicast()
                && !ip.is_unspecified()
                && first != 0
                && !(first == 100 && (64..=127).contains(&second))
                && !(first == 198 && (18..=19).contains(&second))
                // IETF protocol assignments, 192.0.0.0/24.
                && !(first == 192 && second == 0 && third == 0)
                // Reserved 240.0.0.0/4, broadcast included.
                && first < 240
        }
        IpAddr::V6(ip) => {
            let first = ip.segments()[0];
            // IPv4-compatible ::/96, IPv4-translated ::ffff:0:0:0/96, NAT64 64:ff9b::/96 and
            // its local-use 64:ff9b:1::/48, Teredo 2001::/32 and 6to4 2002::/16 can all carry
            // a private IPv4 target, so each is refused whole.
            let embeds_ipv4 = matches!(
                ip.segments(),
                [0, 0, 0, 0, 0 | 0xffff, 0, _, _]
                    | [0x64, 0xff9b, 0, 0, 0, 0, _, _]
                    | [0x64, 0xff9b, 1, ..]
                    | [0x2001, 0, ..]
                    | [0x2002, ..]
            );
            !embeds_ipv4
                && !ip.is_loopback()
                && !ip.is_multicast()
                && !ip.is_unspecified()
                && first & 0xfe00 != 0xfc00
                && first & 0xffc0 != 0xfe80
                // Deprecated site-local fec0::/10, still routed inside some networks.
                && first & 0xffc0 != 0xfec0
                && !(ip.segments()[0] == 0x2001 && ip.segments()[1] == 0x0db8)
                && ip
                    .to_ipv4_mapped()
                    .is_none_or(|mapped| is_public_ip(mapped.into()))
        }
    }
}

fn read_bounded(mut reader: impl Read) -> Result<Vec<u8>, PodcastError> {
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take((MAX_IMAGE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| PodcastError::Body(error.to_string()))?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(PodcastError::Body(
            "source artwork exceeds the 4 MiB limit".into(),
        ));
    }
    Ok(bytes)
}

fn classify_transport(error: ureq::Error) -> PodcastError {
    match error {
        ureq::Error::Other(error) if error.is::<NonPublicAddress>() => {
            PodcastError::Parse("source artwork resolved to a non-public address".into())
        }
        ureq::Error::Timeout(_) => PodcastError::Timeout,
        other if other.to_string().to_ascii_lowercase().contains("timeout") => {
            PodcastError::Timeout
        }
        other => PodcastError::Transport(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::SocketAddr;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use super::*;

    #[derive(Debug)]
    struct FixedResolver {
        address: SocketAddr,
        calls: Arc<AtomicUsize>,
    }

    impl ureq::unversioned::resolver::Resolver for FixedResolver {
        fn resolve(
            &self,
            _uri: &ureq::http::Uri,
            _config: &ureq::config::Config,
            _timeout: ureq::unversioned::transport::NextTimeout,
        ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let mut addresses = self.empty();
            addresses.push(self.address);
            Ok(addresses)
        }
    }

    #[test]
    fn artwork_agent_bounds_redirects_refuses_proxies_and_reads_statuses_itself() {
        assert_eq!(
            super::agent_policy(),
            super::AgentPolicy {
                timeout: std::time::Duration::from_secs(15),
                status_as_error: false,
                https_only: false,
                max_redirects: Some(MAX_ARTWORK_REDIRECTS),
                proxy_from_env: false,
            }
        );
    }

    /// Maps each test host name to its own address, like DNS would; an IP literal maps to itself.
    #[derive(Debug)]
    struct NamedResolver {
        hosts: Vec<(&'static str, SocketAddr)>,
    }

    impl ureq::unversioned::resolver::Resolver for NamedResolver {
        fn resolve(
            &self,
            uri: &ureq::http::Uri,
            _config: &ureq::config::Config,
            _timeout: ureq::unversioned::transport::NextTimeout,
        ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
            let mut addresses = self.empty();
            if let (Some(ip), Some(port)) = (
                uri.host().and_then(|host| host.parse::<IpAddr>().ok()),
                uri.port_u16(),
            ) {
                addresses.push(SocketAddr::new(ip, port));
            }
            for (name, address) in &self.hosts {
                if uri.host() == Some(name) {
                    addresses.push(*address);
                }
            }
            Ok(addresses)
        }
    }

    const REDIRECT_PORT_PLACEHOLDER: &str = "{port}";
    const IMAGE_BYTES: &[u8] = b"PNG-redirected-artwork";

    /// Serves canned responses by request path and counts the connections it accepted.
    fn serve(routes: Vec<(&'static str, String)>) -> (u16, Arc<AtomicUsize>) {
        // Wildcard bind: a leaked hop to 127.0.0.2 must reach this listener to be counted.
        let listener = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let accepted = Arc::new(AtomicUsize::new(0));
        let counter = accepted.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                counter.fetch_add(1, Ordering::SeqCst);
                let mut buffer = [0_u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
                let path = request.split_whitespace().nth(1).unwrap_or("/");
                let head = routes.iter().find(|(route, _)| *route == path).map_or_else(
                    || "HTTP/1.1 404 Not Found\r\n".to_owned(),
                    |(_, head)| head.replace(REDIRECT_PORT_PLACEHOLDER, &port.to_string()),
                );
                let _ = stream.write_all(head.as_bytes());
            }
        });
        (port, accepted)
    }

    fn redirect(location: &str) -> String {
        format!("HTTP/1.1 301 Moved Permanently\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
    }

    fn image() -> String {
        let mut response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            IMAGE_BYTES.len()
        );
        response.push_str(std::str::from_utf8(IMAGE_BYTES).unwrap());
        response
    }

    fn only_server_address(ip: IpAddr) -> bool {
        ip == IpAddr::from([127, 0, 0, 1])
    }

    #[test]
    fn source_artwork_follows_a_redirect_between_public_hosts() {
        let (port, accepted) = serve(vec![
            (
                "/show.jpg",
                redirect("http://cdn.example.test:{port}/final.png"),
            ),
            ("/final.png", image()),
        ]);
        let server: SocketAddr = ([127, 0, 0, 1], port).into();
        let resolver = NamedResolver {
            hosts: vec![("feed.example.test", server), ("cdn.example.test", server)],
        };
        let url =
            validate_remote_url(&format!("http://feed.example.test:{port}/show.jpg")).unwrap();

        let bytes = fetch_with_resolver(&url, resolver, only_server_address).unwrap();

        assert_eq!(bytes, IMAGE_BYTES);
        assert_eq!(accepted.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn source_artwork_refuses_a_redirect_to_a_non_public_host() {
        let (port, accepted) = serve(vec![(
            "/show.jpg",
            redirect("http://internal.example.test:{port}/secret.png"),
        )]);
        let resolver = NamedResolver {
            hosts: vec![
                ("feed.example.test", ([127, 0, 0, 1], port).into()),
                ("internal.example.test", ([127, 0, 0, 2], port).into()),
            ],
        };
        let url =
            validate_remote_url(&format!("http://feed.example.test:{port}/show.jpg")).unwrap();

        let result = fetch_with_resolver(&url, resolver, only_server_address);

        assert_eq!(
            accepted.load(Ordering::SeqCst),
            1,
            "only the first hop connects"
        );
        assert!(matches!(
            result,
            Err(PodcastError::Parse(message))
                if message == "source artwork resolved to a non-public address"
        ));
    }

    #[test]
    fn source_artwork_refuses_a_redirect_to_an_ip_literal() {
        let (port, accepted) = serve(vec![("/show.jpg", redirect("http://127.0.0.2:{port}/"))]);
        let resolver = NamedResolver {
            hosts: vec![("feed.example.test", ([127, 0, 0, 1], port).into())],
        };
        let url =
            validate_remote_url(&format!("http://feed.example.test:{port}/show.jpg")).unwrap();

        let result = fetch_with_resolver(&url, resolver, only_server_address);

        assert_eq!(
            accepted.load(Ordering::SeqCst),
            1,
            "only the first hop connects"
        );
        assert!(matches!(
            result,
            Err(PodcastError::Parse(message))
                if message == "source artwork resolved to a non-public address"
        ));
    }

    #[test]
    fn source_artwork_rejects_local_and_oversized_inputs() {
        assert!(validate_remote_url("https://images.test/show.jpg").is_ok());
        assert!(validate_remote_url("file:///home/user/secret").is_err());
        assert!(validate_remote_url("http://127.0.0.1/private").is_err());
        assert!(validate_remote_url("http://[::1]/private").is_err());
        assert!(validate_remote_url("https://artwork.local/private").is_err());

        let oversized = std::io::repeat(1).take((MAX_IMAGE_BYTES + 1) as u64);
        assert!(read_bounded(oversized).is_err());
    }

    fn admits(address: &str) -> bool {
        is_public_ip(address.parse().unwrap())
    }

    #[test]
    fn source_artwork_refuses_the_nat64_prefix() {
        assert!(!admits("64:ff9b::808:808"));
        assert!(!admits("64:ff9b::a00:1"), "embeds 10.0.0.1");
    }

    #[test]
    fn source_artwork_refuses_the_6to4_prefix() {
        assert!(!admits("2002:808:808::1"));
        assert!(!admits("2002:a00:1::1"), "embeds 10.0.0.1");
    }

    #[test]
    fn source_artwork_refuses_translated_tunnelled_and_site_local_ranges() {
        assert!(!admits("64:ff9b:1::a00:1"), "local-use NAT64 prefix");
        assert!(
            !admits("64:ff9b:1:ffff::1"),
            "end of the local-use NAT64 prefix"
        );
        assert!(!admits("::ffff:0:a00:1"), "IPv4-translated 10.0.0.1");
        assert!(!admits("2001::1"), "Teredo");
        assert!(!admits("2001:0:ffff::1"), "end of Teredo");
        assert!(!admits("fec0::1"), "site-local");
        assert!(!admits("feff::1"), "end of site-local");
        assert!(admits("64:ff9b:2::1"), "past the NAT64 prefixes");
        assert!(admits("::ffff:1:0:0"), "past the IPv4-translated prefix");
        assert!(admits("2001:1::1"), "first block past Teredo");
        assert!(!admits("::ffff:10.0.0.1"), "mapped private IPv4");
        assert!(
            admits("2001:4860:4860::8888"),
            "2001: beyond Teredo is public"
        );
    }

    #[test]
    fn source_artwork_refuses_ipv4_compatible_addresses() {
        assert!(!admits("::808:808"));
        assert!(!admits("::a00:1"));
    }

    #[test]
    fn source_artwork_refuses_the_ietf_protocol_assignments_block() {
        assert!(!admits("192.0.0.1"));
        assert!(!admits("192.0.0.255"));
    }

    #[test]
    fn source_artwork_refuses_the_reserved_class_e_block() {
        assert!(!admits("240.0.0.1"));
        assert!(!admits("255.255.255.254"));
    }

    #[test]
    fn source_artwork_admits_the_neighbours_of_the_refused_ranges() {
        for address in [
            "192.0.1.1",
            "223.255.255.255",
            "::ffff:8.8.8.8",
            "2001:4860:4860::8888",
            "2003::1",
            "64:ff9c::1",
        ] {
            assert!(admits(address), "{address}");
        }
    }

    /// A DNS64 network answers for an IPv4-only host with its A record and a NAT64 address.
    #[test]
    fn source_artwork_drops_only_the_refused_addresses_of_a_mixed_answer() {
        let (refused_port, refused) = serve(vec![("/show.jpg", image())]);
        let (port, accepted) = serve(vec![("/show.jpg", image())]);
        let resolver = NamedResolver {
            hosts: vec![
                ("feed.example.test", ([127, 0, 0, 2], refused_port).into()),
                ("feed.example.test", ([127, 0, 0, 1], port).into()),
            ],
        };
        let url =
            validate_remote_url(&format!("http://feed.example.test:{port}/show.jpg")).unwrap();

        let bytes = fetch_with_resolver(&url, resolver, only_server_address).unwrap();

        assert_eq!(bytes, IMAGE_BYTES);
        assert_eq!(accepted.load(Ordering::SeqCst), 1);
        assert_eq!(refused.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn source_artwork_connect_refuses_a_private_resolver_answer() {
        let url = validate_remote_url("http://artwork.example.test/image.jpg").unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let resolver = FixedResolver {
            address: "127.0.0.1:80".parse().unwrap(),
            calls: calls.clone(),
        };

        let result = fetch_with_resolver(&url, resolver, is_public_ip);

        assert!(matches!(
            result,
            Err(PodcastError::Parse(message))
                if message == "source artwork resolved to a non-public address"
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
