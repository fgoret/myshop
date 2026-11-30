//! IPv4 address with site allow-lists, ported from spider6 `misc.IPAddress`.
//!
//! `is_internal` mirrors the source's site-name → allow-list mapping (the
//! `$marina_allowed_ip_addrs` / `$bamboo_allowed_ip_addrs` spider4 variables).

/// An IPv4 address. Mirrors the `IPAddress` case class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IPAddress {
    a: u32,
    b: u32,
    c: u32,
    d: u32,
}

/// Should match the `$marina_allowed_ip_addrs` variable in spider4.
const MARINA_IP: &[&str] = &[
    "180.180.124.228",
    "61.91.85.82",
    "61.91.85.81",
    "61.90.140.211",
    "117.121.216.152",
    "117.121.216.153",
    "203.144.164.19",
    "117.121.216.157",
    "115.31.175.13",
    "115.31.146.141",
    "203.155.182.54",
    "203.155.182.59",
    "203.155.182.60",
    "203.155.182.61",
    "203.155.182.55",
    "203.155.182.56",
    "203.155.182.57",
    "223.27.241.125",
    "115.31.146.149",
    "117.121.216.158",
    "115.31.179.114",
    "115.31.179.118",
    "117.121.216.148",
    "223.207.70.153",
    "223.27.224.189",
    "115.31.179.133",
    "103.10.231.152",
    "116.58.241.37",
    "110.77.251.88",
    "103.10.231.35",
    "101.109.143.94",
    "49.228.136.246",
    "49.228.142.17",
    "117.121.216.148",
    "49.228.138.97",
    "180.183.249.237",
    "101.108.92.89",
    "118.173.125.0",
    "61.19.76.210",
    "49.228.142.19",
    "119.42.83.135",
    "118.174.196.214",
    "180.183.243.97",
    "184.22.173.63",
    "184.22.189.100",
    "184.22.156.253",
    "184.22.190.54",
    "127.0.0.1",
    "127.0.1.1",
];

/// Should match the `$bamboo_allowed_ip_addrs` in spider4.
const BAMBOO_MART_IP: &[&str] = &[
    "180.180.124.228",
    "61.91.85.82",
    "61.91.85.81",
    "61.90.140.211",
    "117.121.216.152",
    "117.121.216.153",
    "203.144.164.19",
    "117.121.216.157",
    "115.31.175.13",
    "115.31.146.141",
    "203.155.182.54",
    "203.155.182.59",
    "203.155.182.60",
    "203.155.182.61",
    "203.155.182.55",
    "203.155.182.56",
    "203.155.182.57",
    "223.27.241.125",
    "115.31.146.149",
    "117.121.216.158",
    "115.31.179.114",
    "115.31.179.118",
    "223.27.224.70",
    "223.27.224.69",
    "115.31.160.82",
    "223.27.218.158",
    "223.207.70.153",
    "182.52.139.106",
    "182.52.138.136",
    "223.207.147.157",
    "223.207.71.185",
    "182.52.138.136",
    "115.31.146.147",
    "223.27.224.189",
    "115.31.179.134",
    "115.31.179.133",
    "103.10.231.152",
    "116.58.241.37",
    "110.77.251.88",
    "103.10.231.135",
    "101.109.143.94",
    "49.228.136.246",
    "49.228.142.17",
    "117.121.216.148",
    "49.228.138.97",
    "184.22.167.170",
    "49.228.140.2",
    "49.228.142.21",
    "49.228.142.19",
    "49.228.142.20",
    "49.228.141.139",
    "49.228.141.41",
    "49.228.142.24",
    "49.228.142.23",
    "180.183.249.237",
    "49.228.142.25",
    "49.229.53.31",
    "101.108.92.89",
    "101.109.74.50",
    "118.173.125.0",
    "61.19.76.210",
    "49.228.142.19",
    "119.42.83.135",
    "118.174.196.214",
    "180.183.243.97",
    "184.22.173.63",
    "184.22.189.100",
    "184.22.156.253",
    "127.0.0.1",
    "127.0.1.1",
];

const PATONG_RESORT_IP: &[&str] = &["223.27.252.253", "14.207.79.53", "127.0.0.1", "127.0.1.1"];

impl IPAddress {
    /// Mirrors `IPAddress.empty` (`0.0.0.0`).
    pub const EMPTY: IPAddress = IPAddress {
        a: 0,
        b: 0,
        c: 0,
        d: 0,
    };

    /// Parse an IPv4 string into an `IPAddress`. Returns `None` when the input
    /// is not exactly four octets each in `0..=255`. Mirrors `IPAddress.parse`.
    pub fn parse(s: &str) -> Option<IPAddress> {
        let parts: Vec<&str> = s.trim().split('.').collect();
        if parts.len() != 4 {
            return None;
        }
        let mut octets = [0u32; 4];
        for i in 0..4 {
            let v = match parts[i].parse::<i32>() {
                Ok(v) => v,
                Err(_) => return None,
            };
            if !(0..=255).contains(&v) {
                return None;
            }
            octets[i] = v as u32;
        }
        Some(IPAddress {
            a: octets[0],
            b: octets[1],
            c: octets[2],
            d: octets[3],
        })
    }

    /// The source's `require(a >= 0 && a <= 255)` invariants, for direct
    /// construction. Panics when an octet is out of range.
    pub fn new(a: u32, b: u32, c: u32, d: u32) -> Self {
        assert!((0..=255).contains(&a), "a out of range: {a}");
        assert!((0..=255).contains(&b), "b out of range: {b}");
        assert!((0..=255).contains(&c), "c out of range: {c}");
        assert!((0..=255).contains(&d), "d out of range: {d}");
        Self { a, b, c, d }
    }

    /// Whether the address belongs to the allow-list for `site_name`. Mirrors
    /// `isInternal`.
    pub fn is_internal(&self, site_name: &str) -> bool {
        let list = match site_name {
            "marina.spidersystem.com" | "marina6" | "spider4" | "spidertest.spidersystem.com" => {
                MARINA_IP
            }
            "bamboomart.spidersystem.com"
            | "bamboomart6"
            | "bamboohouse.spidersystem.com"
            | "bamboohouse6" => BAMBOO_MART_IP,
            "presort6" | "patongresort6.spidersystem.com" => PATONG_RESORT_IP,
            _ => return false,
        };
        list.contains(&self.to_string().as_str())
    }

    /// The address plus `/I` (internal) or `/E` (external). Mirrors
    /// `descriptionForSite`.
    pub fn description_for_site(&self, site_name: &str) -> String {
        let suffix = if self.is_internal(site_name) {
            "/I"
        } else {
            "/E"
        };
        format!("{self}{suffix}")
    }
}

impl std::fmt::Display for IPAddress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}.{}", self.a, self.b, self.c, self.d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_valid() {
        assert_eq!(IPAddress::parse("0.0.0.0"), Some(IPAddress::EMPTY));
        let ip = IPAddress::parse("180.180.124.228").unwrap();
        assert_eq!(ip.to_string(), "180.180.124.228");
        assert!(ip.is_internal("marina6"));
    }

    #[test]
    fn parse_invalid() {
        assert_eq!(IPAddress::parse("1.2.3"), None);
        assert_eq!(IPAddress::parse("1.2.3.4.5"), None);
        assert_eq!(IPAddress::parse("300.0.0.1"), None);
        assert_eq!(IPAddress::parse("-1.0.0.1"), None);
        assert_eq!(IPAddress::parse("1.2.3.x"), None);
    }

    #[test]
    fn is_internal_per_site() {
        let marina = IPAddress::parse("180.180.124.228").unwrap();
        assert!(marina.is_internal("marina.spidersystem.com"));
        assert!(marina.is_internal("spider4"));
        let bamboo = IPAddress::parse("223.27.224.70").unwrap();
        assert!(bamboo.is_internal("bamboohouse6"));
        assert!(!bamboo.is_internal("marina6"));
        let patong = IPAddress::parse("14.207.79.53").unwrap();
        assert!(patong.is_internal("presort6"));
        assert!(!patong.is_internal("marina6"));
    }

    #[test]
    fn description_for_site() {
        let ip = IPAddress::parse("180.180.124.228").unwrap();
        assert_eq!(ip.description_for_site("marina6"), "180.180.124.228/I");
        let other = IPAddress::parse("8.8.8.8").unwrap();
        assert_eq!(other.description_for_site("marina6"), "8.8.8.8/E");
    }
}
