use std::{
    env,
    net::{IpAddr, Ipv4Addr},
};

const INVALID_PORT: &str = "PORT must be a decimal TCP port from 1 to 65535";
const INVALID_HOST: &str = "HOST must be an IP address to listen on, such as 127.0.0.1";

/// The address the server listens on: every interface unless `HOST` names one.
pub fn host_from_env() -> Result<IpAddr, &'static str> {
    match env::var(image_desk_config::env::HOST) {
        Ok(value) => host(Some(&value)),
        Err(env::VarError::NotPresent) => host(None),
        Err(env::VarError::NotUnicode(_)) => Err(INVALID_HOST),
    }
}

fn host(value: Option<&str>) -> Result<IpAddr, &'static str> {
    value.map_or(Ok(IpAddr::V4(Ipv4Addr::UNSPECIFIED)), |value| {
        value.parse().map_err(|_| INVALID_HOST)
    })
}

pub fn from_env() -> Result<u16, &'static str> {
    match env::var(image_desk_config::env::PORT) {
        Ok(value) => parse(Some(&value)),
        Err(env::VarError::NotPresent) => parse(None),
        Err(env::VarError::NotUnicode(_)) => Err(INVALID_PORT),
    }
}

fn parse(value: Option<&str>) -> Result<u16, &'static str> {
    let Some(value) = value else {
        return Ok(5020);
    };
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(INVALID_PORT);
    }
    value
        .parse::<u16>()
        .ok()
        .filter(|port| *port > 0)
        .ok_or(INVALID_PORT)
}

#[cfg(test)]
mod tests {
    use super::{host, parse};
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    #[test]
    fn absent_host_listens_on_every_interface() {
        assert_eq!(host(None), Ok(IpAddr::V4(Ipv4Addr::UNSPECIFIED)));
    }

    #[test]
    fn a_host_is_an_ip_address_to_listen_on() {
        assert_eq!(host(Some("127.0.0.1")), Ok(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        assert_eq!(host(Some("::1")), Ok(IpAddr::V6(Ipv6Addr::LOCALHOST)));
        assert_eq!(host(Some("0.0.0.0")), Ok(IpAddr::V4(Ipv4Addr::UNSPECIFIED)));
        for value in ["", "localhost", "127.0.0.1:5020", " 127.0.0.1", "256.0.0.1"] {
            let error = host(Some(value)).expect_err(value);
            assert!(error.contains("HOST"), "{value:?}: {error}");
        }
    }

    #[test]
    fn absent_port_defaults_to_5020() {
        assert_eq!(parse(None), Ok(5020));
    }

    #[test]
    fn accepts_decimal_ports_in_range() {
        for (value, port) in [("1", 1), ("3100", 3100), ("65535", 65535), ("03000", 3000)] {
            assert_eq!(parse(Some(value)), Ok(port));
        }
    }

    #[test]
    fn rejects_invalid_and_out_of_range_ports() {
        for value in [
            "",
            "0",
            "65536",
            "abc",
            "-1",
            "+3000",
            " 3000",
            "3000 ",
            "127.0.0.1:3000",
        ] {
            assert!(parse(Some(value)).is_err(), "accepted {value:?}");
        }
    }
}
