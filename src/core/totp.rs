//! Riot Mobile TOTP: HMAC-SHA256, 6 digits, 30 second period.

use hmac::{Hmac, Mac};
use sha2::Sha256;

use super::base32;

pub const PERIOD: i64 = 30;
pub const DIGITS: u32 = 6;

type HmacSha256 = Hmac<Sha256>;

pub fn code(secret_base32: &str, epoch_seconds: i64) -> Result<String, String> {
    let key = base32::decode(secret_base32)?;
    let counter = epoch_seconds.div_euclid(PERIOD);
    Ok(hotp(&key, counter, DIGITS))
}

pub fn hotp(key: &[u8], counter: i64, digits: u32) -> String {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key length");
    let msg = (counter as u64).to_be_bytes();
    mac.update(&msg);
    let hash = mac.finalize().into_bytes();
    let offset = (hash[hash.len() - 1] & 0x0F) as usize;
    let binary = (((hash[offset] & 0x7F) as u32) << 24)
        | ((hash[offset + 1] as u32) << 16)
        | ((hash[offset + 2] as u32) << 8)
        | (hash[offset + 3] as u32);
    let modulus = 10u32.pow(digits);
    format!("{:0width$}", binary % modulus, width = digits as usize)
}

pub fn seconds_remaining(epoch_seconds: i64) -> i64 {
    let rem = epoch_seconds.rem_euclid(PERIOD);
    if rem == 0 { PERIOD } else { PERIOD - rem }
}

pub fn format_code(code: &str) -> String {
    if code.len() == 6 {
        format!("{} {}", &code[..3], &code[3..])
    } else {
        code.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_rfc_6238_sha256_vector() {
        // RFC 6238 Appendix B, SHA-256 (8 digits).
        let key = b"12345678901234567890123456789012";
        assert_eq!(hotp(key, 59 / 30, 8), "46119246");
        assert_eq!(hotp(key, 1111111109 / 30, 8), "68084774");
        assert_eq!(hotp(key, 1234567890 / 30, 8), "91819424");
        assert_eq!(hotp(key, 2000000000 / 30, 8), "90698825");
        assert_eq!(hotp(key, 20000000000 / 30, 8), "77737706");
    }

    #[test]
    fn six_digit_truncation_matches_kotlin() {
        let key = b"12345678901234567890123456789012";
        assert_eq!(hotp(key, 59 / 30, 6), "119246");
        assert_eq!(hotp(key, 1111111109 / 30, 6), "084774");
        assert_eq!(hotp(key, 1234567890 / 30, 6), "819424");
        assert_eq!(hotp(key, 2000000000 / 30, 6), "698825");
        assert_eq!(hotp(key, 20000000000 / 30, 6), "737706");
    }

    #[test]
    fn code_round_trips_through_base32() {
        let secret = base32::encode(b"12345678901234567890123456789012");
        assert_eq!(secret, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA");
        assert_eq!(code(&secret, 59).unwrap(), "119246");
    }

    #[test]
    fn seconds_remaining_matches_kotlin() {
        assert_eq!(seconds_remaining(0), 30);
        assert_eq!(seconds_remaining(1), 29);
        assert_eq!(seconds_remaining(29), 1);
        assert_eq!(seconds_remaining(30), 30);
        assert_eq!(seconds_remaining(31), 29);
        assert_eq!(seconds_remaining(-1), 1);
    }

    #[test]
    fn formats_three_three() {
        assert_eq!(format_code("123456"), "123 456");
        assert_eq!(format_code("12345"), "12345");
    }
}
