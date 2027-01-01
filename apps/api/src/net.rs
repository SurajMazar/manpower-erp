//! Guards for addresses that an administrator types in, so the server cannot be pointed at internal hosts.
use std::net::IpAddr;

pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || v.is_broadcast() || v.is_multicast() || v.is_documentation() || o[0] == 0 || o[0] >= 240 || (o[0] == 100 && (64..128).contains(&o[1])) || (o[0] == 198 && (o[1] == 18 || o[1] == 19)))
        }
        IpAddr::V6(v) => match v.to_ipv4_mapped() { Some(m) => is_public(IpAddr::V4(m)), None => !(v.is_loopback() || v.is_unspecified() || v.is_multicast() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80 || v.segments()[0] == 0x2002 || (v.segments()[0] == 0x64 && v.segments()[1] == 0xff9b)) },
    }
}
pub async fn is_public_host(host: &str) -> bool {
    match tokio::net::lookup_host((host, 443)).await { Ok(a) => { let a: Vec<_> = a.collect(); !a.is_empty() && a.iter().all(|x| is_public(x.ip())) } Err(_) => false }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn internal_addresses_are_refused() {
        for ip in ["127.0.0.1", "10.1.2.3", "192.168.0.1", "172.16.5.5", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "fd00::1", "fe80::1", "::ffff:10.0.0.1", "64:ff9b::a00:1"] { assert!(!is_public(ip.parse().unwrap()), "{ip}"); }
        for ip in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111"] { assert!(is_public(ip.parse().unwrap()), "{ip}"); }
    }
}
