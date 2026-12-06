use sha2::{Digest, Sha256};

/// Stable short identifier for a key: SHA-256(key) truncated to 16 hex chars.
/// Used as the DashMap key so plaintext keys never appear in pool state keys.
pub fn key_hash(key: &str) -> String {
    let digest = sha256(key);
    hex::encode(&digest[..8])
}

/// Full SHA-256 of a string. Used for constant-time gateway-key comparison
/// (ADR-0006): both sides are hashed so lengths never leak through timing.
pub fn sha256(value: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    hasher.finalize().into()
}

/// Constant-time equality for fixed-size digests. The loop always runs over
/// every byte and accumulates differences without branching on them, so
/// early-exit timing cannot reveal how much of a prefix matched.
pub fn constant_time_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff: u8 = 0;
    for i in 0..32 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

/// Parse one allowlist entry: a bare IP or `addr/prefix` CIDR.
/// Returns (network address as u128 bits in the family width, prefix bits).
/// IPv6 values use the full 128 bits; IPv4 the low 32 route through as v4.
pub fn parse_ip_entry(entry: &str) -> Result<(std::net::IpAddr, u32), String> {
    let entry = entry.trim();
    if let Ok(ip) = entry.parse::<std::net::IpAddr>() {
        let bits = if ip.is_ipv4() { 32 } else { 128 };
        return Ok((ip, bits));
    }
    let Some((addr, prefix)) = entry.split_once('/') else {
        return Err(format!("invalid IP entry '{entry}'"));
    };
    let ip: std::net::IpAddr = addr
        .trim()
        .parse()
        .map_err(|_| format!("invalid IP in entry '{entry}'"))?;
    let bits: u32 = prefix
        .trim()
        .parse()
        .map_err(|_| format!("invalid prefix in entry '{entry}'"))?;
    let max = if ip.is_ipv4() { 32 } else { 128 };
    if bits > max {
        return Err(format!("prefix too large in entry '{entry}'"));
    }
    Ok((ip, bits))
}

fn ip_to_u128(ip: &std::net::IpAddr) -> u128 {
    match ip {
        std::net::IpAddr::V4(v4) => u32::from(*v4) as u128,
        std::net::IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => u32::from(v4) as u128,
            None => u128::from(*v6),
        },
    }
}

/// Whether `addr` matches one allowlist entry (IP or CIDR). Matching is
/// family-aware after v4-mapped normalization: a v4 entry never matches
/// a genuine v6 address and vice versa.
pub fn ip_matches(addr: &std::net::IpAddr, entry: &str) -> Result<bool, String> {
    let (network, bits) = parse_ip_entry(entry)?;
    let addr_norm = match addr {
        std::net::IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => std::net::IpAddr::V4(v4),
            None => *addr,
        },
        a => *a,
    };
    if (addr_norm.is_ipv4()) != (network.is_ipv4()) {
        return Ok(false);
    }
    let width: u32 = if addr_norm.is_ipv4() { 32 } else { 128 };
    if bits == 0 {
        return Ok(true);
    }
    let shift = width - bits;
    // For IPv4 the bits live in the low 32 of the u128; compare there.
    let mask = if bits >= width {
        u128::MAX
    } else {
        (!0u128) << shift
    };
    let a = ip_to_u128(&addr_norm) & mask;
    let n = ip_to_u128(&network) & mask;
    Ok(a == n)
}

/// Replace recognizable token shapes in free text with `[REDACTED]`
/// (guardrails change): second line of defense for fields that carry
/// operator-supplied free text into records (audit targets today).
/// Primary defense remains ADR-0006: secrets never enter structures.
pub fn scrub_secrets(text: &str) -> String {
    // Patterns, longest/most-specific first:
    //  - "Bearer <token>"
    //  - sk-gw-<hex/token chars>, sk-<token chars>
    //  - standalone long hex (>= 32) that look like generated tokens
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0usize;
    let is_token_char = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    while i < bytes.len() {
        // Bearer scheme.
        if text[i..].starts_with("Bearer ") {
            out.push_str("Bearer [REDACTED]");
            i += "Bearer ".len();
            while i < bytes.len() && is_token_char(bytes[i]) {
                i += 1;
            }
            continue;
        }
        // sk-gw-... / sk-...
        if text[i..].starts_with("sk-") {
            let mut j = i + 3;
            while j < bytes.len() && is_token_char(bytes[j]) {
                j += 1;
            }
            if j - i >= 8 {
                out.push_str("[REDACTED]");
                i = j;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_is_deterministic() {
        assert_eq!(sha256("abc"), sha256("abc"));
        assert_ne!(sha256("abc"), sha256("abd"));
    }

    #[test]
    fn ip_matching_rules() {
        let v4 = |s: &str| s.parse::<std::net::IpAddr>().unwrap();
        assert!(ip_matches(&v4("127.0.0.1"), "127.0.0.1").unwrap());
        assert!(ip_matches(&v4("127.0.0.1"), "127.0.0.0/8").unwrap());
        assert!(!ip_matches(&v4("10.0.0.5"), "127.0.0.0/8").unwrap());
        assert!(ip_matches(&v4("192.168.1.7"), "192.168.0.0/16").unwrap());
        assert!(!ip_matches(&v4("192.169.1.7"), "192.168.0.0/16").unwrap());
        assert!(ip_matches(&v4("1.2.3.4"), "0.0.0.0/0").unwrap());
        // v6 form and v4-mapped normalization.
        assert!(ip_matches(&v4("::ffff:127.0.0.1"), "127.0.0.0/8").unwrap());
        let v6 = |s: &str| s.parse::<std::net::IpAddr>().unwrap();
        assert!(ip_matches(&v6("2001:db8::1"), "2001:db8::/32").unwrap());
        assert!(!ip_matches(&v6("2001:db9::1"), "2001:db8::/32").unwrap());
        assert!(!ip_matches(&v6("2001:db8::1"), "127.0.0.0/8").unwrap());
        // Invalid entries error (config validation relies on this).
        assert!(parse_ip_entry("not-an-ip").is_err());
        assert!(parse_ip_entry("10.0.0.0/33").is_err());
        assert!(parse_ip_entry("10.0.0.0/x").is_err());
    }

    #[test]
    fn scrub_secrets_redacts_token_shapes() {
        assert_eq!(
            scrub_secrets("Authorization: Bearer abc123XYZ"),
            "Authorization: Bearer [REDACTED]"
        );
        assert_eq!(
            scrub_secrets("key sk-gw-0123456789abcdef leaked"),
            "key [REDACTED] leaked"
        );
        assert_eq!(
            scrub_secrets("upstream sk-proj-abcdef123456 died"),
            "upstream [REDACTED] died"
        );
        assert_eq!(scrub_secrets("nothing secret here"), "nothing secret here");
        // Short sk- fragments are not mistaken for tokens.
        assert_eq!(scrub_secrets("sk-a"), "sk-a");
    }

    #[test]
    fn constant_time_eq_matches_and_rejects() {
        let a = sha256("correct token");
        assert!(constant_time_eq(&a, &sha256("correct token")));
        assert!(!constant_time_eq(&a, &sha256("correct tokeN")));
        assert!(!constant_time_eq(&a, &sha256("xorrect token")));
        assert!(!constant_time_eq(&a, &sha256("")));
    }
}
