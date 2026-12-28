//! Windows' `MULTI_SZ` format: null-terminated UTF-16 strings followed by one more null.

#[must_use]
pub fn encode(items: &[String]) -> Vec<u8> {
    items
        .iter()
        .flat_map(|i| i.encode_utf16().chain([0]))
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[must_use]
pub fn decode(bytes: &[u8]) -> Vec<String> {
    let units: Vec<u16> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    units
        .split(|u| *u == 0)
        .take_while(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let list = ["ab".to_owned(), "c".to_owned()];
        assert_eq!(decode(&encode(&list)), list);
        assert_eq!(encode(&[]).len(), 2);
        assert!(decode(&encode(&[])).is_empty() && decode(&[]).is_empty());
    }
}
