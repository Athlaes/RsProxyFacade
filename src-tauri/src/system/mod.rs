use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

pub(crate) mod environment;
pub(crate) mod proxy_settings;

/// URL local applications can use to reach a bound HTTP listener.
fn listener_url(address: SocketAddr) -> String {
    format!("http://{}", connectable_address(address))
}

pub(crate) fn connectable_address(mut address: SocketAddr) -> SocketAddr {
    if address.ip().is_unspecified() {
        address.set_ip(if address.is_ipv4() {
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        } else {
            IpAddr::V6(Ipv6Addr::LOCALHOST)
        });
    }
    address
}
