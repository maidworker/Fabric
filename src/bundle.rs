use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MAGIC: &[u8; 8] = b"FBBUNDL1";
const TRAILER: u64 = 16;

pub const NATIVE: u8 = 1;
pub const HEADLESS: u8 = 2;

pub struct Payload {
    pub flags: u8,
    pub image: Vec<u8>,
}

pub fn trailer_length(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < TRAILER as usize || &bytes[bytes.len() - 8..] != MAGIC {
        return None;
    }
    let mut length = [0u8; 8];
    length.copy_from_slice(&bytes[bytes.len() - 16..bytes.len() - 8]);
    let length = u64::from_le_bytes(length) as usize;
    if length == 0 || length + TRAILER as usize > bytes.len() {
        return None;
    }
    Some(length)
}

pub fn split(bytes: &[u8]) -> Option<(&[u8], Payload)> {
    let length = trailer_length(bytes)?;
    let end = bytes.len() - TRAILER as usize;
    let base = &bytes[..end - length];
    let body = &bytes[end - length..end];
    Some((base, Payload { flags: body[0], image: body[1..].to_vec() }))
}

pub fn assemble(base: &[u8], flags: u8, image: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(base.len() + image.len() + 32);
    out.extend_from_slice(base);
    out.push(flags);
    out.extend_from_slice(image);
    out.extend_from_slice(&((image.len() + 1) as u64).to_le_bytes());
    out.extend_from_slice(MAGIC);
    out
}

pub fn embedded() -> Option<Payload> {
    let path = std::env::current_exe().ok()?;
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    if size < TRAILER {
        return None;
    }
    file.seek(SeekFrom::Start(size - TRAILER)).ok()?;
    let mut tail = [0u8; 16];
    file.read_exact(&mut tail).ok()?;
    if &tail[8..] != MAGIC {
        return None;
    }
    let length = u64::from_le_bytes(tail[..8].try_into().ok()?);
    if length == 0 || length + TRAILER > size {
        return None;
    }
    file.seek(SeekFrom::Start(size - TRAILER - length)).ok()?;
    let mut body = vec![0u8; length as usize];
    file.read_exact(&mut body).ok()?;
    Some(Payload { flags: body[0], image: body[1..].to_vec() })
}

pub fn write_executable(from: &Path, flags: u8, image: &[u8], output: &Path) -> Result<usize, String> {
    let bytes = fs::read(from).map_err(|e| format!("cannot read {}: {e}", from.display()))?;
    let base = match split(&bytes) {
        Some((base, _)) => base,
        None => &bytes[..],
    };
    let bundled = assemble(base, flags, image);
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let _ = fs::remove_file(output);
    fs::write(output, &bundled).map_err(|e| format!("cannot write {}: {e}", output.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(output).map_err(|e| e.to_string())?.permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(output, permissions).map_err(|e| e.to_string())?;
    }
    Ok(bundled.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trailers_round_trip_and_nest_safely() {
        let base = b"base-executable-bytes".to_vec();
        let once = assemble(&base, NATIVE, b"image-one");
        let (found_base, payload) = split(&once).unwrap();
        assert_eq!(found_base, &base[..]);
        assert_eq!(payload.flags, NATIVE);
        assert_eq!(payload.image, b"image-one");
        let twice = assemble(split(&once).unwrap().0, 0, b"image-two");
        let (found_base, payload) = split(&twice).unwrap();
        assert_eq!(found_base, &base[..]);
        assert_eq!(payload.image, b"image-two");
        assert!(split(&base).is_none());
        assert!(split(b"FBBUNDL1").is_none());
    }
}
