//! A stable fingerprint of text. For comparing, never for secrets.

const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

/// 64-bit FNV-1a of length-prefixed UTF-8 parts, as 16 hex digits.
pub fn fingerprint<S: AsRef<str>>(parts: &[S]) -> String {
    let mut hash = OFFSET;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(PRIME);
        }
    };
    for part in parts {
        let bytes = part.as_ref().as_bytes();
        feed(format!("{}:", bytes.len()).as_bytes());
        feed(bytes);
    }
    format!("{hash:016x}")
}
