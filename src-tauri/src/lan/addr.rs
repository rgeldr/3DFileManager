use std::net::{IpAddr, Ipv4Addr};

/// Network adapter class used for address policy (§3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterKind {
    Ethernet,
    WiFi,
    Vpn,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressPolicy {
    AllowedPrivate,
    AllowedCgnatVpnOnly,
    Rejected,
}

/// Parse an IPv4 literal or IPv4-mapped IPv6 (`::ffff:x.x.x.x`). Pure IPv6 is rejected.
pub fn parse_ipv4_only(input: &str) -> Result<Ipv4Addr, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Address is required.".into());
    }
    if let Ok(v4) = trimmed.parse::<Ipv4Addr>() {
        return Ok(v4);
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => Ok(v4),
            IpAddr::V6(v6) => v6.to_ipv4_mapped().ok_or_else(|| "IPv6 is not supported.".into()),
        };
    }
    Err("Invalid IPv4 address.".into())
}

pub fn classify_ipv4(ip: Ipv4Addr) -> AddressPolicy {
    let octets = ip.octets();
    if ip.is_loopback() {
        return AddressPolicy::Rejected;
    }
  // RFC 1918 + link-local
    if octets[0] == 10 {
        return AddressPolicy::AllowedPrivate;
    }
    if octets[0] == 172 && (16..=31).contains(&octets[1]) {
        return AddressPolicy::AllowedPrivate;
    }
    if octets[0] == 192 && octets[1] == 168 {
        return AddressPolicy::AllowedPrivate;
    }
    if octets[0] == 169 && octets[1] == 254 {
        return AddressPolicy::AllowedPrivate;
    }
    // CGNAT — only when the route adapter is VPN (checked separately)
    if octets[0] == 100 && (64..=127).contains(&octets[1]) {
        return AddressPolicy::AllowedCgnatVpnOnly;
    }
    AddressPolicy::Rejected
}

pub fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    matches!(classify_ipv4(ip), AddressPolicy::Rejected) && !ip.is_loopback()
}

/// Whether `ip` may be used on a connection whose local adapter is `local_kind`.
pub fn address_allowed_on_adapter(ip: Ipv4Addr, local_kind: AdapterKind, allow_loopback: bool) -> bool {
    if ip.is_loopback() {
        return allow_loopback;
    }
    match classify_ipv4(ip) {
        AddressPolicy::AllowedPrivate => {
            matches!(local_kind, AdapterKind::Ethernet | AdapterKind::WiFi | AdapterKind::Vpn)
        }
        AddressPolicy::AllowedCgnatVpnOnly => local_kind == AdapterKind::Vpn,
        AddressPolicy::Rejected => false,
    }
}

/// Peer address must pass adapter rules; virtual-only adapters are dropped.
pub fn accept_inbound_peer(peer: Ipv4Addr, local_kind: AdapterKind) -> bool {
    if matches!(local_kind, AdapterKind::Other) {
        return false;
    }
    address_allowed_on_adapter(peer, local_kind, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> Ipv4Addr {
        parse_ipv4_only(s).unwrap()
    }

    #[test]
    fn rfc1918_and_link_local_allowed_on_ethernet() {
        for addr in ["10.0.0.1", "172.16.0.1", "192.168.1.10", "169.254.1.1"] {
            assert!(address_allowed_on_adapter(ip(addr), AdapterKind::Ethernet, false));
            assert!(address_allowed_on_adapter(ip(addr), AdapterKind::WiFi, false));
        }
    }

    #[test]
    fn cgnat_only_on_vpn_adapter() {
        let cgnat = ip("100.64.0.1");
        assert!(address_allowed_on_adapter(cgnat, AdapterKind::Vpn, false));
        assert!(!address_allowed_on_adapter(cgnat, AdapterKind::Ethernet, false));
        assert!(!address_allowed_on_adapter(cgnat, AdapterKind::WiFi, false));
    }

    #[test]
    fn public_and_ipv6_rejected() {
        assert!(!address_allowed_on_adapter(ip("8.8.8.8"), AdapterKind::Ethernet, false));
        assert!(parse_ipv4_only("2001:db8::1").is_err());
        let mapped = parse_ipv4_only("::ffff:192.168.1.10").unwrap();
        assert_eq!(mapped, ip("192.168.1.10"));
    }

    #[test]
    fn other_adapter_drops_peer() {
        assert!(!accept_inbound_peer(ip("192.168.1.5"), AdapterKind::Other));
    }
}