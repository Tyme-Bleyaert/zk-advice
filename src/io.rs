//! Raw little-endian hint encoding primitives.
//!
//! `HintReader` borrows its input and performs no allocation. Composite raw
//! verifiers borrow their encoded witnesses and allocate only returned results.
//!
//! All integers are little-endian. Composite formats contain no length prefixes
//! when the length is determined by the public input.

use alloc::vec::Vec;

use crate::{U256, VerifyError};

/// A cursor over a prover-controlled byte slice.
#[derive(Clone, Debug)]
pub struct HintReader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> HintReader<'a> {
    /// Creates a reader over `bytes`.
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    /// Returns the number of unread bytes.
    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.bytes.len() - self.position
    }

    /// Reads exactly `N` bytes.
    pub fn read_array<const N: usize>(&mut self) -> Result<[u8; N], VerifyError> {
        let end = self
            .position
            .checked_add(N)
            .ok_or(VerifyError::UnexpectedEnd)?;
        let source = self
            .bytes
            .get(self.position..end)
            .ok_or(VerifyError::UnexpectedEnd)?;
        let mut output = [0; N];
        output.copy_from_slice(source);
        self.position = end;
        Ok(output)
    }

    /// Reads a little-endian `u32`.
    pub fn read_u32(&mut self) -> Result<u32, VerifyError> {
        Ok(u32::from_le_bytes(self.read_array()?))
    }

    /// Reads a little-endian `u64`.
    pub fn read_u64(&mut self) -> Result<u64, VerifyError> {
        Ok(u64::from_le_bytes(self.read_array()?))
    }

    /// Reads a little-endian `u128`.
    pub fn read_u128(&mut self) -> Result<u128, VerifyError> {
        Ok(u128::from_le_bytes(self.read_array()?))
    }

    /// Reads a little-endian 256-bit unsigned integer.
    pub fn read_u256(&mut self) -> Result<U256, VerifyError> {
        Ok(U256::from_le_bytes(self.read_array()?))
    }

    /// Rejects a stream unless every byte has been consumed.
    pub fn finish(self) -> Result<(), VerifyError> {
        if self.remaining() == 0 {
            Ok(())
        } else {
            Err(VerifyError::TrailingBytes)
        }
    }
}

/// A little-endian raw hint encoder.
#[derive(Clone, Debug, Default)]
pub struct HintWriter {
    bytes: Vec<u8>,
}

impl HintWriter {
    /// Creates an empty encoder.
    #[must_use]
    pub const fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    /// Creates an encoder with space for at least `capacity` bytes.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(capacity),
        }
    }

    /// Appends raw bytes without a length prefix.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// Appends a little-endian `u32`.
    pub fn write_u32(&mut self, value: u32) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Appends a little-endian `u64`.
    pub fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Appends a little-endian `u128`.
    pub fn write_u128(&mut self, value: u128) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Appends a little-endian 256-bit unsigned integer.
    pub fn write_u256(&mut self, value: U256) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Borrows the encoded bytes.
    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    /// Consumes the encoder and returns its bytes.
    #[must_use]
    pub fn into_vec(self) -> Vec<u8> {
        self.bytes
    }
}
