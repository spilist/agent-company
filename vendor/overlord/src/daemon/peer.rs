//! Who may talk to the daemon over loopback. On Linux the owner of the connecting
//! socket is asked of the kernel with `sock_diag`; other systems publish no such
//! lookup, so every connection there is treated as it was before this check existed.

use std::net::{IpAddr, SocketAddr};
use std::os::unix::fs::MetadataExt;

/// Created by `tailscaled` in a root-owned directory, so its owner is the uid that
/// runs the `tailscale serve` proxy and cannot be imitated by another local user.
const TAILSCALED_SOCKET: &str = "/run/tailscale/tailscaled.sock";

#[derive(Debug, PartialEq)]
enum Peer {
    /// The daemon's own user: a local browser or command.
    Own,
    /// The reverse proxy, which names the tailnet user it forwards for.
    Proxy,
    /// Another local user.
    Other,
    /// Not a loopback connection, or a system without this lookup.
    Unknown,
}

pub(super) struct Access {
    /// Where the server really listens, not the configured text: a name may resolve to either family.
    bound: SocketAddr,
    own_uid: u32,
    /// `OVERLORD_PROXY_UID`; the owner of the tailscaled socket when unset.
    proxy_uid: Option<u32>,
    /// `OVERLORD_ALLOWED_LOGINS`, lowercased; empty admits every tailnet user.
    logins: Vec<String>,
}

#[cfg(target_os = "linux")]
mod sock_diag {
    use std::mem::size_of;
    use std::net::{IpAddr, SocketAddr};

    const NETLINK_SOCK_DIAG: i32 = 4;
    const SOCK_DIAG_BY_FAMILY: u16 = 20;
    const NLMSG_ERROR: u16 = 2;
    const NLM_F_REQUEST: u16 = 1;

    #[repr(C)]
    struct Header {
        len: u32,
        kind: u16,
        flags: u16,
        seq: u32,
        pid: u32,
    }

    #[repr(C)]
    struct LinkAddress {
        family: u16,
        pad: u16,
        pid: u32,
        groups: u32,
    }

    #[repr(C)]
    struct SocketId {
        sport: u16,
        dport: u16,
        src: [u8; 16],
        dst: [u8; 16],
        link: u32,
        cookie: [u32; 2],
    }

    #[repr(C)]
    struct Request {
        family: u8,
        protocol: u8,
        ext: u8,
        pad: u8,
        states: u32,
        id: SocketId,
    }

    #[repr(C)]
    struct Packet {
        header: Header,
        request: Request,
    }

    const _: () = assert!(size_of::<Packet>() == 72);

    fn socket_id(client: SocketAddr, server: SocketAddr) -> Option<SocketId> {
        let (src, dst) = match (client.ip(), server.ip()) {
            (IpAddr::V4(c), IpAddr::V4(s)) => {
                let mut src = [0; 16];
                src[..4].copy_from_slice(&c.octets());
                let mut dst = [0; 16];
                dst[..4].copy_from_slice(&s.octets());
                (src, dst)
            }
            (IpAddr::V6(c), IpAddr::V6(s)) => (c.octets(), s.octets()),
            _ => return None,
        };
        Some(SocketId {
            sport: client.port().to_be(),
            dport: server.port().to_be(),
            src,
            dst,
            link: 0,
            cookie: [u32::MAX; 2],
        })
    }

    fn set_timeout(fd: i32) -> bool {
        let timeout = libc::timeval {
            tv_sec: 0,
            tv_usec: 100_000,
        };
        unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_RCVTIMEO,
                (&timeout as *const libc::timeval).cast(),
                size_of::<libc::timeval>() as libc::socklen_t,
            ) == 0
        }
    }

    fn send_query(fd: i32, packet: &Packet, out: &mut [u8]) -> Option<usize> {
        let link = LinkAddress {
            family: libc::AF_NETLINK as u16,
            pad: 0,
            pid: 0,
            groups: 0,
        };
        let bytes: &[u8] = unsafe { std::slice::from_raw_parts((packet as *const Packet).cast(), size_of::<Packet>()) };
        let sent = unsafe {
            libc::sendto(
                fd,
                bytes.as_ptr().cast(),
                bytes.len(),
                0,
                (&link as *const LinkAddress).cast(),
                size_of::<LinkAddress>() as libc::socklen_t,
            )
        };
        if sent != bytes.len() as isize || !set_timeout(fd) {
            return None;
        }
        let mut from = LinkAddress {
            family: 0,
            pad: 0,
            pid: u32::MAX,
            groups: 0,
        };
        let mut from_len = size_of::<LinkAddress>() as libc::socklen_t;
        let got = unsafe {
            libc::recvfrom(
                fd,
                out.as_mut_ptr().cast(),
                out.len(),
                0,
                (&mut from as *mut LinkAddress).cast(),
                &mut from_len,
            )
        };
        // Port 0 is the kernel; another process may send to this socket too.
        (got > 0 && from.pid == 0).then_some(got as usize)
    }

    fn answer_uid(reply: &[u8]) -> Option<u32> {
        if reply.len() < 16 {
            return None;
        }
        let len = u32::from_ne_bytes(reply[0..4].try_into().ok()?);
        let kind = u16::from_ne_bytes(reply[4..6].try_into().ok()?);
        if kind == NLMSG_ERROR || kind != SOCK_DIAG_BY_FAMILY || len < 16 + 72 || len as usize > reply.len() {
            return None;
        }
        if reply[16 + 1] != 1 {
            return None;
        }
        Some(u32::from_ne_bytes(reply[16 + 64..16 + 68].try_into().ok()?))
    }

    pub(super) fn owner(client: SocketAddr, server: SocketAddr) -> Option<u32> {
        let id = socket_id(client, server)?;
        let family = match client.ip() {
            IpAddr::V4(_) => libc::AF_INET as u8,
            IpAddr::V6(_) => libc::AF_INET6 as u8,
        };
        let packet = Packet {
            header: Header {
                len: size_of::<Packet>() as u32,
                kind: SOCK_DIAG_BY_FAMILY,
                flags: NLM_F_REQUEST,
                seq: 0,
                pid: 0,
            },
            request: Request {
                family,
                protocol: 6,
                ext: 0,
                pad: 0,
                states: u32::MAX,
                id,
            },
        };
        let fd = unsafe { libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, NETLINK_SOCK_DIAG) };
        if fd < 0 {
            return None;
        }
        let mut reply = [0u8; 256];
        let got = send_query(fd, &packet, &mut reply);
        unsafe { libc::close(fd) };
        answer_uid(&reply[..got?])
    }
}

#[cfg(not(target_os = "linux"))]
mod sock_diag {
    use std::net::SocketAddr;

    pub(super) fn owner(_: SocketAddr, _: SocketAddr) -> Option<u32> {
        None
    }
}

/// Where the server really listens. Every address at once is refused: it opens the panes
/// to the network, and nothing then says which address a local connection came through.
pub(super) fn bound(server: &tiny_http::Server) -> Result<SocketAddr, &'static str> {
    match server.server_addr().to_ip() {
        Some(address) if address.ip().is_unspecified() => {
            Err("listening on every address is refused; use 127.0.0.1 and tailscale serve")
        }
        Some(address) => Ok(address),
        None => Err("not an IP address"),
    }
}

/// Whether `ip` is an address Tailscale gives a node: 100.64.0.0/10 or fd7a:115c:a1e0::/48.
fn tailnet(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.octets()[0] == 100 && ip.octets()[1] & 0xC0 == 64,
        IpAddr::V6(ip) => ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

/// Whether `ip` is an address of this machine: only those can be bound here.
fn own_address(ip: IpAddr) -> bool {
    std::net::UdpSocket::bind((ip, 0)).is_ok()
}

/// Why the client the proxy forwards for is not another node of the tailnet. The proxy
/// sets `X-Forwarded-For` to the address the connection came from and discards any
/// value the client sent. An address of this machine is some local user; an address
/// outside the tailnet's ranges is a container or a virtual machine on it, which has
/// an address that cannot be bound here, or something that never crossed the tailnet.
fn source_refusal(forwarded: Option<&str>, own: impl Fn(IpAddr) -> bool) -> Option<&'static str> {
    let source = forwarded?.rsplit(',').next().unwrap_or_default().trim();
    match source.parse::<IpAddr>() {
        Ok(ip) if own(ip) => Some("local user not allowed"),
        Ok(ip) if tailnet(ip) => None,
        _ => Some("source is not a tailnet address"),
    }
}

fn parse_logins(list: &str) -> Vec<String> {
    list.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|login| !login.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

impl Access {
    pub(super) fn from_env(bound: SocketAddr) -> Self {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        // An unusable setting admits no proxy rather than falling back to the default one.
        let proxy_uid = var("OVERLORD_PROXY_UID").map(|v| {
            v.trim().parse().unwrap_or_else(|_| {
                eprintln!("overlord: OVERLORD_PROXY_UID is not a uid; no proxy is admitted");
                u32::MAX
            })
        });
        Self {
            bound,
            own_uid: unsafe { libc::getuid() },
            proxy_uid,
            logins: parse_logins(&var("OVERLORD_ALLOWED_LOGINS").unwrap_or_default()),
        }
    }

    fn proxy_uid(&self) -> Option<u32> {
        // Looked up per request: tailscaled may start after the daemon.
        self.proxy_uid
            .or_else(|| std::fs::metadata(TAILSCALED_SOCKET).ok().map(|m| m.uid()))
    }

    fn classify(&self, client: Option<SocketAddr>) -> Peer {
        let Some(client) = client.filter(|c| cfg!(target_os = "linux") && c.ip().is_loopback()) else {
            return Peer::Unknown;
        };
        self.peer_of(sock_diag::owner(client, self.bound))
    }

    fn peer_of(&self, uid: Option<u32>) -> Peer {
        match uid {
            // The proxy first: where it runs as the daemon's user, its requests still name a login.
            Some(uid) if Some(uid) == self.proxy_uid() => Peer::Proxy,
            Some(uid) if uid == self.own_uid => Peer::Own,
            _ => Peer::Other,
        }
    }

    fn admits(&self, peer: &Peer, login: Option<&str>) -> Result<(), &'static str> {
        let listed = |login: &str| self.logins.contains(&login.to_ascii_lowercase());
        match (peer, login) {
            (Peer::Other, _) => Err("local user not allowed"),
            _ if self.logins.is_empty() => Ok(()),
            (Peer::Own, _) | (Peer::Unknown, None) => Ok(()),
            (_, Some(login)) if listed(login) => Ok(()),
            _ => Err("login not allowed"),
        }
    }

    pub(super) fn allows_login(&self, login: &str) -> bool {
        self.logins.is_empty() || self.logins.iter().any(|allowed| allowed == &login.to_ascii_lowercase())
    }

    #[cfg(test)]
    pub(super) fn from_logins(logins: &str) -> Self {
        Self {
            bound: "127.0.0.1:7377".parse().unwrap(),
            own_uid: 0,
            proxy_uid: None,
            logins: parse_logins(logins),
        }
    }

    /// The proxy is believed only for another node of the tailnet. A request that began
    /// on this machine comes from some local user the proxy cannot tell apart, and
    /// carries the machine owner's login whoever sent it. One without `X-Forwarded-For`
    /// did not pass the HTTP proxy at all, and nothing says where it began.
    fn proxy_refusal(peer: &Peer, forwarded: Option<&str>) -> Option<&'static str> {
        match (peer, forwarded) {
            (Peer::Proxy, None) => Some("proxied request names no source"),
            (Peer::Proxy, forwarded) => source_refusal(forwarded, own_address),
            _ => None,
        }
    }

    /// Why a request from `client` is refused, given its `Tailscale-User-Login` and
    /// `X-Forwarded-For` headers.
    pub(super) fn refusal(
        &self,
        client: Option<SocketAddr>,
        login: Option<&str>,
        forwarded: Option<&str>,
    ) -> Option<&'static str> {
        let peer = self.classify(client);
        Self::proxy_refusal(&peer, forwarded).or_else(|| self.admits(&peer, login).err())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn access(logins: &str) -> Access {
        Access {
            bound: "127.0.0.1:7390".parse().unwrap(),
            own_uid: 1000,
            proxy_uid: Some(0),
            logins: parse_logins(logins),
        }
    }

    #[test]
    fn other_local_users_are_refused() {
        let open = access("");
        assert_eq!(open.peer_of(Some(1000)), Peer::Own);
        assert_eq!(open.peer_of(Some(0)), Peer::Proxy);
        assert_eq!(open.peer_of(Some(1001)), Peer::Other);
        assert_eq!(
            open.peer_of(None),
            Peer::Other,
            "an unidentified loopback peer is refused"
        );
        assert_eq!(open.admits(&Peer::Other, None), Err("local user not allowed"));
        for peer in [Peer::Own, Peer::Proxy, Peer::Unknown] {
            assert_eq!(open.admits(&peer, None), Ok(()), "{peer:?}");
        }
    }

    #[test]
    fn configured_logins_bind_the_proxy_but_not_the_daemon_user() {
        let limited = access("Alice@Example.com, bob@example.com");
        assert_eq!(limited.admits(&Peer::Own, None), Ok(()));
        assert_eq!(limited.admits(&Peer::Proxy, Some("alice@example.com")), Ok(()));
        assert_eq!(limited.admits(&Peer::Proxy, Some("BOB@example.com")), Ok(()));
        assert_eq!(
            limited.admits(&Peer::Proxy, Some("eve@example.com")),
            Err("login not allowed")
        );
        assert_eq!(limited.admits(&Peer::Proxy, None), Err("login not allowed"));
        assert_eq!(
            limited.admits(&Peer::Unknown, Some("eve@example.com")),
            Err("login not allowed")
        );
        assert_eq!(limited.admits(&Peer::Unknown, None), Ok(()));
        let plain = access("Alice, bob");
        assert!(plain.allows_login("ALICE"));
        assert!(plain.allows_login("bob"));
        assert!(!plain.allows_login("eve"));
        let open = access("");
        assert!(open.allows_login("eve"));
        assert_eq!(
            limited.admits(&Peer::Other, Some("alice@example.com")),
            Err("local user not allowed")
        );
    }

    #[test]
    fn a_proxy_running_as_the_daemon_user_is_still_the_proxy() {
        let same = Access {
            proxy_uid: Some(1000),
            ..access("alice@example.com")
        };
        assert_eq!(same.peer_of(Some(1000)), Peer::Proxy);
    }

    #[test]
    fn tailnet_addresses_are_the_two_ranges_and_nothing_beside_them() {
        let is = |ip: &str| tailnet(ip.parse().unwrap());
        for inside in [
            "100.64.0.0",
            "100.100.100.100",
            "100.127.255.255",
            "fd7a:115c:a1e0::",
            "fd7a:115c:a1e0:ffff:ffff:ffff:ffff:ffff",
            "::ffff:100.64.0.1",
        ] {
            assert!(is(inside), "{inside}");
        }
        for outside in [
            "100.63.255.255",
            "100.128.0.0",
            "172.17.0.2",
            "192.168.1.7",
            "127.0.0.1",
            "fd7a:115c:a1df:ffff:ffff:ffff:ffff:ffff",
            "fd7a:115c:a1e1::",
            "::1",
        ] {
            assert!(!is(outside), "{outside}");
        }
    }

    #[test]
    fn the_proxy_is_believed_only_for_another_node_of_the_tailnet() {
        let own = |ip: IpAddr| ["100.64.0.9", "fd7a:115c:a1e0::9", "127.0.0.1"].contains(&ip.to_string().as_str());
        let refusal = |forwarded: &str| source_refusal(Some(forwarded), own);
        assert_eq!(refusal("100.64.0.7"), None);
        assert_eq!(
            refusal("192.0.2.7, fd7a:115c:a1e0::7"),
            None,
            "the proxy's entry is the last"
        );
        // This machine's own addresses, tailnet ones included.
        for local in ["100.64.0.9", "fd7a:115c:a1e0::9", "127.0.0.1", "100.64.0.7, 100.64.0.9"] {
            assert_eq!(refusal(local), Some("local user not allowed"), "{local}");
        }
        // A container on this machine cannot be bound here, so it reads as another machine.
        for elsewhere in [
            "172.17.0.2",
            "192.0.2.7",
            "100.64.0.7, 172.17.0.2",
            "100.128.0.1",
            "",
            "somewhere",
        ] {
            assert_eq!(
                refusal(elsewhere),
                Some("source is not a tailnet address"),
                "{elsewhere:?}"
            );
        }
        assert!(own_address("127.0.0.1".parse().unwrap()) && own_address("::1".parse().unwrap()));
        assert!(!own_address("192.0.2.7".parse().unwrap()), "cannot be bound here");
    }

    #[test]
    fn only_the_proxy_is_asked_for_a_source() {
        assert_eq!(
            Access::proxy_refusal(&Peer::Proxy, Some("127.0.0.1")),
            Some("local user not allowed")
        );
        assert_eq!(
            Access::proxy_refusal(&Peer::Proxy, Some("172.17.0.2")),
            Some("source is not a tailnet address")
        );
        // Without the header the request did not pass the HTTP proxy: nothing says where it began.
        assert_eq!(
            Access::proxy_refusal(&Peer::Proxy, None),
            Some("proxied request names no source")
        );
        for peer in [Peer::Own, Peer::Unknown, Peer::Other] {
            assert_eq!(Access::proxy_refusal(&peer, Some("127.0.0.1")), None, "{peer:?}");
            assert_eq!(Access::proxy_refusal(&peer, None), None, "{peer:?}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_real_loopback_connection_is_its_owners_however_the_server_was_told_to_listen() {
        for (listen, client) in [
            ("127.0.0.1:0", "127.0.0.1"),
            ("[::1]:0", "::1"),
            ("localhost:0", "localhost"),
            ("127.0.0.2:0", "127.0.0.2"),
        ] {
            let server = tiny_http::Server::http(listen).unwrap();
            let bound = bound(&server).unwrap();
            let stream = std::net::TcpStream::connect((client, bound.port())).unwrap();
            let from = stream.local_addr().ok();
            let me = Access {
                bound,
                own_uid: unsafe { libc::getuid() },
                proxy_uid: Some(u32::MAX),
                logins: Vec::new(),
            };
            assert_eq!(me.classify(from), Peer::Own, "{listen}");
            assert_eq!(me.refusal(from, None, None), None, "{listen}");
            let stranger = Access {
                own_uid: u32::MAX - 1,
                ..me
            };
            assert_eq!(
                stranger.refusal(from, None, None),
                Some("local user not allowed"),
                "{listen}"
            );
            assert_eq!(stranger.classify(Some("192.0.2.1:9".parse().unwrap())), Peer::Unknown);
        }
        for every in ["0.0.0.0:0", "[::]:0"] {
            assert!(bound(&tiny_http::Server::http(every).unwrap()).is_err(), "{every}");
        }
    }
}
