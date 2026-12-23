use std::net::SocketAddr;

use thiserror::Error;

const CROCKFORD_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const STEAM_PREFIX: &str = "ORB-";
const UDP_PREFIX: &str = "LOC-";
const STEAM_PAYLOAD_CHARS: usize = 16; // 64-bit SteamId + 16-bit CRC-16 = 80 bits = 16 * 5-bit chars

/// Structured validation error returned when parsing a `RoomCode`.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RoomCodeError {
    #[error("Room Code is empty")]
    Empty,
    #[error("invalid Room Code length: expected {expected} characters, got {got}")]
    InvalidLength { expected: usize, got: usize },
    #[error("invalid character '{0}' (expected Crockford Base32: 0-9, A-Z excluding I, L, O, U)")]
    InvalidCharacter(char),
    #[error("Room Code checksum mismatch — check for a typo")]
    ChecksumMismatch,
    #[error("invalid UDP address '{0}' (expected ip:port, e.g. 127.0.0.1:27015)")]
    InvalidAddress(String),
    #[error("unrecognized Room Code format '{0}' (expected ORB-XXXX-XXXX-XXXX-XXXX, LOC-ip:port, or ip:port)")]
    UnrecognizedFormat(String),
}

/// Shareable session identifier encoding either a 64-bit Steam P2P host ID or a direct UDP endpoint.
///
/// Steam P2P codes encode the full 64-bit host `SteamId` losslessly together with a 16-bit
/// CRC-16/CCITT-FALSE integrity checksum in unambiguous Crockford Base32 (`I`, `L`, `O`, `U` excluded),
/// formatted as `ORB-XXXX-XXXX-XXXX-XXXX`.
///
/// Local/direct UDP codes format as `LOC-<ip:port>` and also accept raw `<ip:port>` strings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomCode {
    SteamP2P(u64),
    Udp(String),
}

impl RoomCode {
    /// Constructs a validated UDP `RoomCode` from a parsed `SocketAddr`.
    pub fn udp(addr: SocketAddr) -> Self {
        Self::Udp(addr.to_string())
    }

    /// Formats the `RoomCode` into its canonical shareable string.
    pub fn encode(&self) -> String {
        match self {
            Self::SteamP2P(steam_id) => encode_steam_code(*steam_id),
            Self::Udp(addr) => format!("{UDP_PREFIX}{addr}"),
        }
    }

    /// Parses a trimmed, case-insensitive `RoomCode` string.
    ///
    /// - `ORB-...` accepts optional dashes or spaces between Base32 characters, rejects `I`/`L`/`O`/`U`,
    ///   and verifies the 16-bit integrity checksum.
    /// - `LOC-<addr>` and bare `<addr>` validate `SocketAddr` parsing.
    pub fn parse(raw: &str) -> Result<Self, RoomCodeError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(RoomCodeError::Empty);
        }

        if let Some(body) = strip_prefix_ascii_case(trimmed, STEAM_PREFIX) {
            let steam_id = decode_steam_code(body)?;
            return Ok(Self::SteamP2P(steam_id));
        }

        if let Some(body) = strip_prefix_ascii_case(trimmed, UDP_PREFIX) {
            let addr_text = body.trim();
            let addr = addr_text
                .parse::<SocketAddr>()
                .map_err(|_| RoomCodeError::InvalidAddress(addr_text.to_string()))?;
            return Ok(Self::Udp(addr.to_string()));
        }

        if let Ok(addr) = trimmed.parse::<SocketAddr>() {
            return Ok(Self::Udp(addr.to_string()));
        }

        Err(RoomCodeError::UnrecognizedFormat(trimmed.to_string()))
    }
}

fn strip_prefix_ascii_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() < prefix.len() {
        return None;
    }
    let (head, tail) = s.split_at_checked(prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then_some(tail)
}

fn crc16_ccitt_false(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in bytes {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn encode_steam_code(steam_id: u64) -> String {
    let id_bytes = steam_id.to_be_bytes();
    let checksum = crc16_ccitt_false(&id_bytes);
    let mut payload = [0u8; 10];
    payload[..8].copy_from_slice(&id_bytes);
    payload[8..10].copy_from_slice(&checksum.to_be_bytes());

    let mut chars = String::with_capacity(STEAM_PAYLOAD_CHARS);
    let mut bit_buf: u32 = 0;
    let mut bits_in_buf: u32 = 0;
    for &byte in &payload {
        bit_buf = (bit_buf << 8) | (byte as u32);
        bits_in_buf += 8;
        while bits_in_buf >= 5 {
            bits_in_buf -= 5;
            let idx = ((bit_buf >> bits_in_buf) & 0x1F) as usize;
            chars.push(CROCKFORD_ALPHABET[idx] as char);
        }
    }
    debug_assert_eq!(bits_in_buf, 0);
    debug_assert_eq!(chars.len(), STEAM_PAYLOAD_CHARS);

    format!(
        "{STEAM_PREFIX}{}-{}-{}-{}",
        &chars[0..4],
        &chars[4..8],
        &chars[8..12],
        &chars[12..16]
    )
}

fn decode_crockford_char(ch: char) -> Result<u8, RoomCodeError> {
    let upper = ch.to_ascii_uppercase();
    let val = match upper {
        '0' => 0,
        '1' => 1,
        '2' => 2,
        '3' => 3,
        '4' => 4,
        '5' => 5,
        '6' => 6,
        '7' => 7,
        '8' => 8,
        '9' => 9,
        'A' => 10,
        'B' => 11,
        'C' => 12,
        'D' => 13,
        'E' => 14,
        'F' => 15,
        'G' => 16,
        'H' => 17,
        'J' => 18,
        'K' => 19,
        'M' => 20,
        'N' => 21,
        'P' => 22,
        'Q' => 23,
        'R' => 24,
        'S' => 25,
        'T' => 26,
        'V' => 27,
        'W' => 28,
        'X' => 29,
        'Y' => 30,
        'Z' => 31,
        _ => return Err(RoomCodeError::InvalidCharacter(ch)),
    };
    Ok(val)
}

fn decode_steam_code(body: &str) -> Result<u64, RoomCodeError> {
    let cleaned: Vec<char> = body
        .chars()
        .filter(|c| *c != '-' && !c.is_whitespace())
        .collect();
    if cleaned.len() != STEAM_PAYLOAD_CHARS {
        return Err(RoomCodeError::InvalidLength {
            expected: STEAM_PAYLOAD_CHARS,
            got: cleaned.len(),
        });
    }

    let mut payload = [0u8; 10];
    let mut bit_buf: u32 = 0;
    let mut bits_in_buf: u32 = 0;
    let mut out_idx = 0;
    for ch in cleaned {
        let val = decode_crockford_char(ch)?;
        bit_buf = (bit_buf << 5) | (val as u32);
        bits_in_buf += 5;
        while bits_in_buf >= 8 {
            bits_in_buf -= 8;
            payload[out_idx] = ((bit_buf >> bits_in_buf) & 0xFF) as u8;
            out_idx += 1;
        }
    }
    debug_assert_eq!(out_idx, 10);
    debug_assert_eq!(bits_in_buf, 0);

    let id_bytes: [u8; 8] = payload[..8].try_into().expect("8-byte SteamId slice");
    let got_crc = u16::from_be_bytes([payload[8], payload[9]]);
    let expected_crc = crc16_ccitt_false(&id_bytes);
    if got_crc != expected_crc {
        return Err(RoomCodeError::ChecksumMismatch);
    }

    Ok(u64::from_be_bytes(id_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_p2p_roundtrips_arbitrary_u64_values() {
        let ids = [
            0u64,
            1,
            42,
            0x0110_0001_0000_0001,
            76561198000000001,
            76561198999999999,
            0xDEAD_BEEF_CAFE_BABE,
            u64::MAX,
        ];
        for id in ids {
            let code = RoomCode::SteamP2P(id);
            let encoded = code.encode();
            assert!(
                encoded.starts_with("ORB-") && encoded.len() == 23,
                "unexpected format for {id}: {encoded}"
            );
            assert!(
                !encoded[4..]
                    .chars()
                    .any(|c| matches!(c, 'I' | 'L' | 'O' | 'U')),
                "forbidden Crockford Base32 char in {encoded}"
            );
            assert_eq!(RoomCode::parse(&encoded), Ok(code));
        }
    }

    #[test]
    fn steam_p2p_accepts_lowercase_whitespace_and_missing_dashes() {
        let id = 76561198012345678u64;
        let encoded = RoomCode::SteamP2P(id).encode();
        let messy = format!("  {}  ", encoded.to_ascii_lowercase().replace('-', " "));
        // Re-add required ORB- prefix while leaving spaces inside body.
        let with_prefix = format!("orb-{}", &messy.trim()[4..]);
        assert_eq!(RoomCode::parse(&with_prefix), Ok(RoomCode::SteamP2P(id)));

        let compact = format!("ORB-{}", encoded[4..].replace('-', ""));
        assert_eq!(RoomCode::parse(&compact), Ok(RoomCode::SteamP2P(id)));
    }

    #[test]
    fn steam_p2p_single_character_mutation_fails_checksum() {
        let encoded = RoomCode::SteamP2P(76561198098765432).encode();
        let mut chars: Vec<char> = encoded.chars().collect();
        // Flip the first payload char to a different valid Crockford char.
        chars[4] = if chars[4] == '0' { '1' } else { '0' };
        let mutated: String = chars.into_iter().collect();
        assert_eq!(RoomCode::parse(&mutated), Err(RoomCodeError::ChecksumMismatch));
    }

    #[test]
    fn steam_p2p_rejects_forbidden_characters_and_bad_lengths() {
        let base = RoomCode::SteamP2P(12345).encode();
        for forbidden in ['I', 'L', 'O', 'U', 'i', 'l', 'o', 'u'] {
            let mut chars: Vec<char> = base.chars().collect();
            chars[4] = forbidden;
            let bad: String = chars.into_iter().collect();
            assert_eq!(
                RoomCode::parse(&bad),
                Err(RoomCodeError::InvalidCharacter(forbidden))
            );
        }
        assert_eq!(
            RoomCode::parse("ORB-1234-5678"),
            Err(RoomCodeError::InvalidLength {
                expected: 16,
                got: 8,
            })
        );
    }

    #[test]
    fn udp_codes_roundtrip_loc_prefix_and_bare_socket_addr() {
        let raw = "127.0.0.1:27015";
        let code = RoomCode::Udp(raw.to_string());
        assert_eq!(code.encode(), "LOC-127.0.0.1:27015");
        assert_eq!(RoomCode::parse("LOC-127.0.0.1:27015"), Ok(code.clone()));
        assert_eq!(RoomCode::parse("  loc- 127.0.0.1:27015  "), Ok(code.clone()));
        assert_eq!(RoomCode::parse("127.0.0.1:27015"), Ok(code.clone()));
        assert_eq!(RoomCode::parse("  127.0.0.1:27015 "), Ok(code));
    }

    #[test]
    fn parse_rejects_empty_and_malformed_inputs() {
        assert_eq!(RoomCode::parse(""), Err(RoomCodeError::Empty));
        assert_eq!(RoomCode::parse("   "), Err(RoomCodeError::Empty));
        assert!(matches!(
            RoomCode::parse("LOC-not-an-addr"),
            Err(RoomCodeError::InvalidAddress(_))
        ));
        assert!(matches!(
            RoomCode::parse("LOC-127.0.0.1:99999"),
            Err(RoomCodeError::InvalidAddress(_))
        ));
        assert!(matches!(
            RoomCode::parse("HELLO-WORLD"),
            Err(RoomCodeError::UnrecognizedFormat(_))
        ));
        assert!(matches!(
            RoomCode::parse("76561198000000001"),
            Err(RoomCodeError::UnrecognizedFormat(_))
        ));
    }
}
