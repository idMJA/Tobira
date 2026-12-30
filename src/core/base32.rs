//! Base32 (RFC 4648, no padding) helpers for Riot Mobile seeds.

const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// Trims, strips spaces and dashes, removes trailing `=` and uppercases.
pub fn clean(input: &str) -> String {
    input
        .trim()
        .replace([' ', '-'], "")
        .trim_end_matches('=')
        .to_ascii_uppercase()
}

pub fn decode(input: &str) -> Result<Vec<u8>, String> {
    let s = clean(input);
    if s.is_empty() {
        return Err("empty secret".to_string());
    }
    let mut out = Vec::with_capacity(s.len() * 5 / 8);
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for c in s.bytes() {
        let Some(v) = ALPHABET.iter().position(|&a| a == c) else {
            return Err(format!("invalid base32 character: {}", c as char));
        };
        buffer = (buffer << 5) | v as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

pub fn is_valid(input: &str) -> bool {
    matches!(decode(input), Ok(v) if !v.is_empty())
}

pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for &b in bytes {
        buffer = (buffer << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((buffer >> bits) & 0x1F) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((buffer << (5 - bits)) & 0x1F) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_padded_and_spaced_secrets() {
        // RFC 4648 test vectors.
        assert_eq!(decode("MZXW6===").unwrap(), b"foo");
        assert_eq!(decode("MZXW6YTBOI======").unwrap(), b"foobar");
        assert_eq!(decode("mzxw 6ytb-oi").unwrap(), b"foobar");
    }

    #[test]
    fn rejects_invalid_characters_and_empty() {
        assert!(decode("").is_err());
        assert!(decode("   ").is_err());
        assert!(decode("ABC1").is_err());
        assert!(!is_valid("A"));
    }

    #[test]
    fn clean_matches_kotlin() {
        assert_eq!(clean("  ab-cd ef== "), "ABCDEF");
    }

    #[test]
    fn round_trips() {
        let data = b"\x00\xffRiotMobileSeed";
        assert_eq!(decode(&encode(data)).unwrap(), data);
    }
}
