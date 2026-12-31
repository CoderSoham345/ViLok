#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExactDecimal {
    pub unscaled: i128,
    pub scale: u32,
}

impl ExactDecimal {
    pub fn integer(value: i128) -> Self {
        Self {
            unscaled: value,
            scale: 0,
        }
    }

    pub fn new(unscaled: i128, scale: u32) -> Self {
        Self { unscaled, scale }
    }

    pub const MAX_SCALE: u32 = 18;

    pub fn to_exact_byte(self, one_based_index: usize) -> Result<u8, BytesError> {
        if self.scale > Self::MAX_SCALE {
            return Err(BytesError::new(format!(
                "Decimal scale {} at index {one_based_index} exceeds maximum scale {}",
                self.scale,
                Self::MAX_SCALE
            )));
        }
        let mut unscaled = self.unscaled;
        let mut scale = self.scale;
        while scale > 0 {
            if unscaled % 10 != 0 {
                return Err(BytesError::new(format!(
                    "Byte value at index {one_based_index} must be a whole integer in 0..=255, not a fractional number"
                )));
            }
            unscaled /= 10;
            scale -= 1;
        }
        if (0..=255).contains(&unscaled) {
            Ok(unscaled as u8)
        } else {
            Err(BytesError::new(format!(
                "Byte value at index {one_based_index} is out of range (expected 0..=255, got {unscaled})"
            )))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BytesError {
    pub message: String,
}

impl BytesError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByteSeq {
    bytes: Vec<u8>,
}

impl ByteSeq {
    pub fn from_decimals(inputs: &[ExactDecimal], max_bytes: usize) -> Result<Self, BytesError> {
        if inputs.len() > max_bytes {
            return Err(BytesError::new(format!(
                "Byte sequence exceeds limit ({} bytes > {} bytes)",
                inputs.len(),
                max_bytes
            )));
        }

        let mut out = Vec::with_capacity(inputs.len());
        for (pos, item) in inputs.iter().enumerate() {
            out.push(item.to_exact_byte(pos + 1)?);
        }

        Ok(Self { bytes: out })
    }

    pub fn from_utf8_text(text: &str, max_bytes: usize) -> Result<Self, BytesError> {
        let len = text.len();
        if len > max_bytes {
            return Err(BytesError::new(format!(
                "UTF-8 byte length exceeds limit ({len} bytes > {max_bytes} bytes)"
            )));
        }
        let mut out = Vec::with_capacity(len);
        out.extend_from_slice(text.as_bytes());
        Ok(Self { bytes: out })
    }

    pub fn to_utf8_text(&self, max_bytes: usize) -> Result<String, BytesError> {
        let len = self.bytes.len();
        if len > max_bytes {
            return Err(BytesError::new(format!(
                "Decoded text exceeds limit ({len} bytes > {max_bytes} bytes)"
            )));
        }
        std::str::from_utf8(&self.bytes)
            .map(str::to_owned)
            .map_err(|err| {
                BytesError::new(format!(
                    "Invalid UTF-8 byte sequence at byte index {}",
                    err.valid_up_to() + 1
                ))
            })
    }

    pub fn byte_len(&self) -> usize {
        self.bytes.len()
    }

    pub fn byte_at_one_based(&self, index: usize) -> Result<u8, BytesError> {
        if index == 0 || index > self.bytes.len() {
            return Err(BytesError::new(format!(
                "Byte index {index} is out of range for length {}",
                self.bytes.len()
            )));
        }
        Ok(self.bytes[index - 1])
    }

    /// Encode the immutable bytes as lowercase hex, bounding the resulting text.
    pub fn to_hex(&self, max_bytes: usize) -> Result<String, BytesError> {
        let len = self
            .bytes
            .len()
            .checked_mul(2)
            .ok_or_else(|| BytesError::new("Hex text length exceeds limit"))?;
        if len > max_bytes {
            return Err(BytesError::new(format!(
                "Hex text exceeds limit ({len} bytes > {max_bytes} bytes)"
            )));
        }
        let mut out = String::new();
        out.try_reserve_exact(len)
            .map_err(|_| BytesError::new("Could not reserve hex text"))?;
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for &byte in &self.bytes {
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 15)]));
        }
        Ok(out)
    }

    /// Decode only pairs of ASCII hex digits; bound the decoded bytes.
    pub fn from_hex(text: &str, max_bytes: usize) -> Result<Self, BytesError> {
        if !text.len().is_multiple_of(2) {
            return Err(BytesError::new(
                "Hex text must contain an even number of digits",
            ));
        }
        let len = text.len() / 2;
        if len > max_bytes {
            return Err(BytesError::new(format!(
                "Decoded bytes exceed limit ({len} bytes > {max_bytes} bytes)"
            )));
        }
        fn nibble(byte: u8) -> Option<u8> {
            match byte {
                b'0'..=b'9' => Some(byte - b'0'),
                b'a'..=b'f' => Some(byte - b'a' + 10),
                b'A'..=b'F' => Some(byte - b'A' + 10),
                _ => None,
            }
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(len)
            .map_err(|_| BytesError::new("Could not reserve decoded bytes"))?;
        for (index, pair) in text.as_bytes().as_chunks::<2>().0.iter().enumerate() {
            let high = nibble(pair[0]).ok_or_else(|| {
                BytesError::new(format!("Invalid hex digit at byte index {}", index * 2 + 1))
            })?;
            let low = nibble(pair[1]).ok_or_else(|| {
                BytesError::new(format!("Invalid hex digit at byte index {}", index * 2 + 2))
            })?;
            bytes.push((high << 4) | low);
        }
        Ok(Self { bytes })
    }

    /// Join two byte sequences without modifying either input.
    pub fn concat(&self, other: &Self, max_bytes: usize) -> Result<Self, BytesError> {
        let len = self
            .bytes
            .len()
            .checked_add(other.bytes.len())
            .ok_or_else(|| BytesError::new("Concatenated byte length exceeds limit"))?;
        if len > max_bytes {
            return Err(BytesError::new(format!(
                "Concatenated bytes exceed limit ({len} bytes > {max_bytes} bytes)"
            )));
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(len)
            .map_err(|_| BytesError::new("Could not reserve concatenated bytes"))?;
        bytes.extend_from_slice(&self.bytes);
        bytes.extend_from_slice(&other.bytes);
        Ok(Self { bytes })
    }

    /// Slice a zero-based, half-open byte range (not a character range).
    pub fn slice(&self, start: usize, end: usize, max_bytes: usize) -> Result<Self, BytesError> {
        let selected = self.bytes.get(start..end).ok_or_else(|| {
            BytesError::new(format!(
                "Byte slice {start}..{end} is out of range for length {}",
                self.bytes.len()
            ))
        })?;
        if selected.len() > max_bytes {
            return Err(BytesError::new(format!(
                "Byte slice exceeds limit ({} bytes > {max_bytes} bytes)",
                selected.len()
            )));
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(selected.len())
            .map_err(|_| BytesError::new("Could not reserve byte slice"))?;
        bytes.extend_from_slice(selected);
        Ok(Self { bytes })
    }

    #[allow(dead_code)]
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }
}
