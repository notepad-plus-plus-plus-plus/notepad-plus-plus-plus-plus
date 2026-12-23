//! PE machine-type reading for the plugin architecture gate.
//!
//! The reference loader refuses a plugin DLL whose PE machine type
//! does not match the host process before calling `LoadLibraryEx`.
//! Reading the machine field from the file bytes is pure parsing, so
//! it lives here, portable and testable; the Windows loader applies
//! the gate with the host process's machine type.

/// PE machine types the bridge distinguishes (values are the
/// `IMAGE_FILE_MACHINE_*` ordinals).
pub mod machine {
    /// x86-64 (the bridge's host type).
    pub const AMD64: u16 = 0x8664;
    /// x86.
    pub const I386: u16 = 0x014C;
    /// ARM64.
    pub const ARM64: u16 = 0xAA64;
    /// Anything else.
    pub const UNKNOWN: u16 = 0;
}

/// The outcome of reading a file's PE header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeHeader {
    /// The machine field, when the file parses as a PE image.
    Machine(u16),
    /// Not a PE image or truncated/malformed: the DOS magic, the PE
    /// signature, or the header extents are missing. The loader treats
    /// this as "cannot load" rather than "wrong architecture".
    Malformed,
}

/// Reads the PE machine type from image bytes.
///
/// Layout: `MZ` magic, `e_lfanew` at offset `0x3C`, `PE\0\0` at
/// `e_lfanew`, machine as the `u16` right after the signature.
/// All multi-byte fields are little-endian.
pub fn read_machine(bytes: &[u8]) -> PeHeader {
    const DOS_MAGIC: &[u8; 2] = b"MZ";
    const PE_SIGNATURE: &[u8; 4] = b"PE\0\0";
    if bytes.len() < 0x40 || &bytes[..2] != DOS_MAGIC {
        return PeHeader::Malformed;
    }
    let lfanew =
        u32::from_le_bytes(bytes[0x3C..0x40].try_into().expect("slice length checked")) as usize;
    let Some(signature_end) = lfanew.checked_add(PE_SIGNATURE.len()) else {
        return PeHeader::Malformed;
    };
    let Some(machine_field) = signature_end.checked_add(2) else {
        return PeHeader::Malformed;
    };
    if machine_field > bytes.len() {
        return PeHeader::Malformed;
    }
    if &bytes[lfanew..signature_end] != PE_SIGNATURE {
        return PeHeader::Malformed;
    }
    let machine = u16::from_le_bytes(
        bytes[signature_end..machine_field]
            .try_into()
            .expect("slice length checked"),
    );
    PeHeader::Machine(machine)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a minimal little-endian PE header image for a machine.
    fn pe_image(machine: u16) -> Vec<u8> {
        let mut b = vec![0u8; 0x40];
        b[..2].copy_from_slice(b"MZ");
        // e_lfanew just past the DOS stub: 0x80.
        b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        b.extend_from_slice(&[0u8; 0x40]); // DOS stub padding
        b.extend_from_slice(b"PE\0\0");
        b.extend_from_slice(&machine.to_le_bytes());
        b
    }

    #[test]
    fn reads_amd64_machine() {
        assert_eq!(
            read_machine(&pe_image(machine::AMD64)),
            PeHeader::Machine(machine::AMD64)
        );
        assert_eq!(
            read_machine(&pe_image(machine::I386)),
            PeHeader::Machine(machine::I386)
        );
        assert_eq!(
            read_machine(&pe_image(machine::ARM64)),
            PeHeader::Machine(machine::ARM64)
        );
    }

    #[test]
    fn rejects_non_pe_files() {
        assert_eq!(read_machine(b""), PeHeader::Malformed);
        assert_eq!(read_machine(b"not a dll"), PeHeader::Malformed);
        assert_eq!(read_machine(&[0u8; 0x40]), PeHeader::Malformed);
    }

    #[test]
    fn rejects_truncated_headers() {
        // DOS magic present but file ends before e_lfanew.
        let mut b = vec![0u8; 0x30];
        b[..2].copy_from_slice(b"MZ");
        assert_eq!(read_machine(&b), PeHeader::Malformed);

        // e_lfanew points past the end.
        let mut b = vec![0u8; 0x40];
        b[..2].copy_from_slice(b"MZ");
        b[0x3C..0x40].copy_from_slice(&0xFFFFu32.to_le_bytes());
        assert_eq!(read_machine(&b), PeHeader::Malformed);

        // Signature reached but machine field truncated.
        let full = pe_image(machine::AMD64);
        assert_eq!(read_machine(&full[..full.len() - 1]), PeHeader::Malformed);
    }

    #[test]
    fn wrong_signature_is_malformed() {
        let mut b = vec![0u8; 0x80];
        b[..2].copy_from_slice(b"MZ");
        b[0x3C..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        b[0x40..0x44].copy_from_slice(b"PX\0\0");
        assert_eq!(read_machine(&b), PeHeader::Malformed);
    }
}
