use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use crate::text::{push_crc_upper, push_hex_lower};

/// Supported checksum algorithms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    Crc32,
    Md5,
}

impl Algorithm {
    pub fn name(self) -> &'static str {
        match self {
            Algorithm::Crc32 => "CRC32",
            Algorithm::Md5 => "MD5",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Algorithm::Crc32 => "sfv",
            Algorithm::Md5 => "md5",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "sfv" | "crc" => Some(Algorithm::Crc32),
            "md5" => Some(Algorithm::Md5),
            _ => None,
        }
    }
}

pub const BUFFER_SIZE: usize = 128 * 1024;

/// Compute a checksum for a file, returning a hex string matching the
/// convention of the algorithm (CRC32 is uppercase, MD5 lowercase).
pub fn checksum_file(path: &Path, algorithm: Algorithm) -> io::Result<String> {
    let mut buffer = vec![0u8; BUFFER_SIZE];
    checksum_file_with_buffer(path, algorithm, &mut buffer)
}

/// Same as [`checksum_file`], but reuses a caller-provided read buffer so
/// verifying many files does not allocate per file.
pub fn checksum_file_with_buffer(
    path: &Path,
    algorithm: Algorithm,
    buffer: &mut [u8],
) -> io::Result<String> {
    let mut file = File::open(path)?;

    match algorithm {
        Algorithm::Crc32 => {
            let mut hasher = crc32fast::Hasher::new();
            loop {
                let n = file.read(buffer)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buffer[..n]);
            }
            let mut text = String::with_capacity(8);
            push_crc_upper(&mut text, hasher.finalize());
            Ok(text)
        }
        Algorithm::Md5 => {
            let mut context = md5::Context::new();
            loop {
                let n = file.read(buffer)?;
                if n == 0 {
                    break;
                }
                context.consume(&buffer[..n]);
            }
            let mut text = String::with_capacity(32);
            push_hex_lower(&mut text, &context.finalize().0);
            Ok(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_file(name: &str, content: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("rsfv-test-{}-{}", std::process::id(), name));
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(content).unwrap();
        path
    }

    #[test]
    fn crc32_of_hello() {
        let path = temp_file("crc32-hello.txt", b"hello");
        assert_eq!(checksum_file(&path, Algorithm::Crc32).unwrap(), "3610A686");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn md5_of_hello() {
        let path = temp_file("md5-hello.txt", b"hello");
        assert_eq!(
            checksum_file(&path, Algorithm::Md5).unwrap(),
            "5d41402abc4b2a76b9719d911017c592"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn empty_file_checksums() {
        let path = temp_file("empty.bin", b"");
        assert_eq!(checksum_file(&path, Algorithm::Crc32).unwrap(), "00000000");
        assert_eq!(
            checksum_file(&path, Algorithm::Md5).unwrap(),
            "d41d8cd98f00b204e9800998ecf8427e"
        );
        let _ = std::fs::remove_file(path);
    }
}
