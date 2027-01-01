use std::error::Error;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use plif_protocol::ErrorCode;
use reqwest::Url;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};

use crate::failure::Failure;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BlockedAddress {
    Scheme(String),
    NoHost,
    Private(String),
}

impl BlockedAddress {
    pub(crate) fn explain(&self) -> Failure {
        match self {
            Self::Scheme(_) | Self::NoHost => Failure::arguments(
                format!("{self}."),
                "Give an http or https address. Files on this computer are opened with read.",
            ),
            Self::Private(_) => Failure::new(
                ErrorCode::WebBlockedAddress,
                format!("{self}."),
                "For a server running on this computer, ask it with curl through bash. For a machine on the user's network, ask the user first.",
            ),
        }
    }
}

impl fmt::Display for BlockedAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scheme(scheme) => write!(
                formatter,
                "webfetch opens http and https addresses, not {scheme}:"
            ),
            Self::NoHost => formatter.write_str("the URL has no host"),
            Self::Private(host) => write!(
                formatter,
                "{host} is a local or private network address, and webfetch only reaches the public internet"
            ),
        }
    }
}

impl Error for BlockedAddress {}

pub(crate) fn check_url(url: &Url) -> Result<(), BlockedAddress> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(BlockedAddress::Scheme(url.scheme().to_owned()));
    }
    let host = url.host_str().ok_or(BlockedAddress::NoHost)?;
    let literal = host.trim_start_matches('[').trim_end_matches(']');
    match literal.parse::<IpAddr>() {
        Ok(ip) if !is_public(ip) => Err(BlockedAddress::Private(literal.to_owned())),
        _ => Ok(()),
    }
}

pub(crate) fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    let reserved = ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || a == 0
        || a >= 240
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 192 && b == 88 && c == 99)
        || (a == 198 && (b == 18 || b == 19));
    !reserved
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_v4(v4);
    }
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
        return false;
    }
    let segments = ip.segments();
    let octets = ip.octets();
    let embedded = |offset: usize| {
        Ipv4Addr::new(
            octets[offset],
            octets[offset + 1],
            octets[offset + 2],
            octets[offset + 3],
        )
    };
    match segments {
        [0, 0, 0, 0, 0, 0, _, _] | [0, 0, 0, 0, 0xffff, 0, _, _] => is_public_v4(embedded(12)),
        [0x64, 0xff9b, 0, 0, 0, 0, _, _] => is_public_v4(embedded(12)),
        [0x64, 0xff9b, ..] => false,
        [0x2002, ..] => is_public_v4(embedded(2)),
        [0x2001, 0x0000, ..] | [0x2001, 0x0db8, ..] | [0x2001, 0x0002, 0, ..] => false,
        [0x2001, second, ..] if (0x10..0x20).contains(&second) => false,
        [0x0100, 0, 0, 0, ..] => false,
        [0x3fff, second, ..] if second < 0x1000 => false,
        [first, ..]
            if first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80 || first & 0xffc0 == 0xfec0 =>
        {
            false
        }
        _ => true,
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PublicResolver;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let resolved: Vec<SocketAddr> =
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            let public: Vec<SocketAddr> = resolved
                .into_iter()
                .filter(|address| is_public(address.ip()))
                .collect();
            if public.is_empty() {
                return Err(Box::new(BlockedAddress::Private(host)) as Box<dyn Error + Send + Sync>);
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod tests;
