use std::io;

/// Append a decimal integer without pulling in `core::fmt`.
pub fn push_usize(out: &mut String, mut value: usize) {
    if value == 0 {
        out.push('0');
        return;
    }
    let mut buffer = [0u8; 20];
    let mut index = buffer.len();
    while value > 0 {
        index -= 1;
        buffer[index] = b'0' + (value % 10) as u8;
        value /= 10;
    }
    for &byte in &buffer[index..] {
        out.push(byte as char);
    }
}

fn push_u64(out: &mut String, mut value: u64) {
    if value == 0 {
        out.push('0');
        return;
    }
    let mut buffer = [0u8; 20];
    let mut index = buffer.len();
    while value > 0 {
        index -= 1;
        buffer[index] = b'0' + (value % 10) as u8;
        value /= 10;
    }
    for &byte in &buffer[index..] {
        out.push(byte as char);
    }
}

fn push_i32(out: &mut String, value: i32) {
    if value < 0 {
        out.push('-');
        push_u64(out, value.unsigned_abs() as u64);
    } else {
        push_u64(out, value as u64);
    }
}

/// Append an elapsed time from milliseconds, with 1 or 3 decimal places.
pub fn push_millis(out: &mut String, millis: u64, decimals: usize) {
    if decimals == 1 {
        let tenths = (millis + 50) / 100;
        push_u64(out, tenths / 10);
        out.push('.');
        out.push((b'0' + (tenths % 10) as u8) as char);
    } else {
        push_u64(out, millis / 1000);
        out.push('.');
        let fraction = (millis % 1000) as u32;
        out.push((b'0' + (fraction / 100) as u8) as char);
        out.push((b'0' + ((fraction / 10) % 10) as u8) as char);
        out.push((b'0' + (fraction % 10) as u8) as char);
    }
}

/// Append lowercase hex bytes. Used for MD5 digests.
pub fn push_hex_lower(out: &mut String, bytes: &[u8]) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
}

/// Append an uppercase 32-bit CRC.
pub fn push_crc_upper(out: &mut String, value: u32) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for shift in (0..32).step_by(4).rev() {
        out.push(HEX[((value >> shift) & 0x0f) as usize] as char);
    }
}

/// Human-readable I/O error without using the formatting machinery.
pub fn io_error_text(error: &io::Error) -> String {
    let mut out = String::new();
    out.push_str(match error.kind() {
        io::ErrorKind::NotFound => "file not found",
        io::ErrorKind::PermissionDenied => "access denied",
        io::ErrorKind::AlreadyExists => "already exists",
        io::ErrorKind::InvalidInput => "invalid input",
        io::ErrorKind::InvalidData => "invalid data",
        io::ErrorKind::UnexpectedEof => "unexpected end of file",
        io::ErrorKind::WriteZero => "could not write file",
        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock => "operation interrupted",
        _ => "I/O error",
    });
    if let Some(code) = error.raw_os_error() {
        out.push_str(" (OS ");
        push_i32(&mut out, code);
        out.push(')');
    }
    out
}
