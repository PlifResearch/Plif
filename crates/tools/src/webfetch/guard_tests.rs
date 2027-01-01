use std::net::IpAddr;

use super::*;

fn public(address: &str) -> bool {
    is_public(address.parse::<IpAddr>().unwrap())
}

#[test]
fn private_and_special_ipv4_ranges_are_blocked() {
    for address in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",
        "0.0.0.0",
        "198.18.0.1",
        "224.0.0.1",
        "255.255.255.255",
        "240.0.0.1",
        "192.0.0.8",
    ] {
        assert!(!public(address), "{address} should be blocked");
    }
    assert!(public("8.8.8.8"));
    assert!(public("104.18.0.1"));
}

#[test]
fn ipv6_tricks_that_embed_private_ipv4_are_blocked() {
    for address in [
        "::1",
        "::",
        "::ffff:127.0.0.1",
        "::ffff:7f00:1",
        "::ffff:0:127.0.0.1",
        "::127.0.0.1",
        "64:ff9b::a9fe:a9fe",
        "2002:7f00:1::",
        "2002:a00:1::",
        "fc00::1",
        "fd12::1",
        "fe80::1",
        "2001::1",
        "2001:db8::1",
        "ff02::1",
    ] {
        assert!(!public(address), "{address} should be blocked");
    }
    assert!(public("2606:4700::1111"));
    assert!(public("64:ff9b::808:808"));
    assert!(public("2002:808:808::"));
}

#[test]
fn urls_are_checked_for_scheme_and_literal_hosts() {
    assert!(check_url(&Url::parse("https://example.com/docs").unwrap()).is_ok());
    assert!(check_url(&Url::parse("file:///etc/passwd").unwrap()).is_err());
    assert!(check_url(&Url::parse("http://127.0.0.1:8080/").unwrap()).is_err());
    assert!(check_url(&Url::parse("http://[::1]/").unwrap()).is_err());
    assert!(check_url(&Url::parse("http://169.254.169.254/latest/meta-data").unwrap()).is_err());
}

#[tokio::test]
async fn resolver_refuses_names_that_point_inside() {
    let resolved = PublicResolver.resolve("localhost".parse().unwrap()).await;
    let error = resolved
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(error.contains("local or private"), "{error}");
}
