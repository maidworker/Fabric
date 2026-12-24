// custom compiler - trademarked by wudk

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub struct Sha256 {
    state: [u32; 8],
    buffer: Vec<u8>,
    length: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buffer: Vec::with_capacity(64),
            length: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8]) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        self.length += data.len() as u64;
        self.buffer.extend_from_slice(data);
        let full = self.buffer.len() / 64 * 64;
        for block in self.buffer[..full].chunks_exact(64) {
            Self::compress(&mut self.state, block);
        }
        self.buffer.drain(..full);
    }

    pub fn finish(mut self) -> [u8; 32] {
        let bits = self.length * 8;
        self.buffer.push(0x80);
        while self.buffer.len() % 64 != 56 {
            self.buffer.push(0);
        }
        self.buffer.extend_from_slice(&bits.to_be_bytes());
        for block in self.buffer.chunks_exact(64) {
            Self::compress(&mut self.state, block);
        }
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex(&hasher.finish())
}

pub fn safe_relative(path: &str) -> Result<PathBuf, String> {
    if path.is_empty() || path.contains('\\') || path.contains('\0') {
        return Err(format!("unsafe path `{path}` in archive"));
    }
    let candidate = Path::new(path);
    let mut clean = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            _ => return Err(format!("unsafe path `{path}` in archive")),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(format!("unsafe path `{path}` in archive"));
    }
    Ok(clean)
}

fn is_noise(name: &str) -> bool {
    name.starts_with('.')
        || name.ends_with('~')
        || name.ends_with(".bak")
        || name.contains(".backup")
        || name.ends_with(".fbc")
        || name.ends_with(".fpkg")
        || name.ends_with(".pdb")
        || name.ends_with(".exe")
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .flatten()
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_noise(&name) || name == "target" {
            continue;
        }
        let relative = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let path = entry.path();
        if path.is_dir() {
            walk(&path, &relative, out)?;
        } else if path.is_file() {
            out.push(relative);
        }
    }
    Ok(())
}

pub fn collect_package_files(root: &Path) -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    for directory in ["src", "tests", "examples", "docs"] {
        let path = root.join(directory);
        if path.is_dir() {
            walk(&path, directory, &mut files)?;
        }
    }
    let mut roots = Vec::new();
    for entry in fs::read_dir(root)
        .map_err(|e| format!("cannot read {}: {e}", root.display()))?
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        let upper = name.to_ascii_uppercase();
        let wanted = name == "Fabric.toml"
            || upper.starts_with("README")
            || upper.starts_with("LICENSE")
            || upper.starts_with("CHANGELOG");
        if wanted && entry.path().is_file() && !is_noise(&name) {
            roots.push(name);
        }
    }
    roots.sort();
    files.extend(roots);
    files.sort();
    files.dedup();
    Ok(files)
}

pub fn tree_hash(dir: &Path) -> Result<String, String> {
    fn gather(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), String> {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
            .flatten()
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".git" || name == "target" {
                continue;
            }
            let relative = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
            let path = entry.path();
            if path.is_dir() {
                gather(&path, &relative, out)?;
            } else if path.is_file() {
                out.push(relative);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    gather(dir, "", &mut files)?;
    let mut hasher = Sha256::new();
    for relative in files {
        let data = fs::read(dir.join(&relative)).map_err(|e| format!("cannot read {relative}: {e}"))?;
        hasher.update(relative.as_bytes());
        hasher.update(&[0]);
        hasher.update(&(data.len() as u64).to_le_bytes());
        hasher.update(&data);
    }
    Ok(format!("sha256:{}", hex(&hasher.finish())))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub name: String,
    pub version: String,
    pub entry: String,
    pub files: usize,
    pub body_sha256: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    pub sha256: String,
    pub data: Vec<u8>,
}

const MAGIC_LINE: &str = "FPKG 1";

pub fn encode_archive(name: &str, version: &str, entry: &str, files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (path, data) in files {
        body.extend_from_slice(format!("@ {} {} {}\n", data.len(), sha256_hex(data), path).as_bytes());
        body.extend_from_slice(data);
        body.push(b'\n');
    }
    let mut out = format!(
        "{MAGIC_LINE}\nname: {name}\nversion: {version}\nentry: {entry}\nfiles: {}\nbody-sha256: {}\n\n",
        files.len(),
        sha256_hex(&body)
    )
    .into_bytes();
    out.extend_from_slice(&body);
    out
}

pub fn decode_archive(bytes: &[u8]) -> Result<(Header, Vec<Entry>), String> {
    let split = bytes
        .windows(2)
        .position(|w| w == b"\n\n")
        .ok_or("not a Fabric package: missing header terminator")?;
    let header_text = std::str::from_utf8(&bytes[..split]).map_err(|_| "package header is not UTF-8".to_string())?;
    let body = &bytes[split + 2..];

    let mut lines = header_text.lines();
    if lines.next() != Some(MAGIC_LINE) {
        return Err("not a Fabric package (bad magic line)".into());
    }
    let field = |key: &str, lines: &mut std::str::Lines<'_>| -> Result<String, String> {
        let line = lines.next().ok_or_else(|| format!("package header is missing `{key}`"))?;
        line.strip_prefix(&format!("{key}: "))
            .map(str::to_string)
            .ok_or_else(|| format!("package header expected `{key}:`, found `{line}`"))
    };
    let name = field("name", &mut lines)?;
    let version = field("version", &mut lines)?;
    let entry = field("entry", &mut lines)?;
    let files: usize = field("files", &mut lines)?
        .parse()
        .map_err(|_| "package header has an invalid file count".to_string())?;
    let body_sha256 = field("body-sha256", &mut lines)?;

    if sha256_hex(body) != body_sha256 {
        return Err("package checksum mismatch: the archive is corrupted or was modified".into());
    }

    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    let mut at = 0usize;
    while at < body.len() {
        let line_end = body[at..]
            .iter()
            .position(|b| *b == b'\n')
            .ok_or("truncated record header in package")?;
        let record = std::str::from_utf8(&body[at..at + line_end])
            .map_err(|_| "record header is not UTF-8".to_string())?;
        let mut parts = record.splitn(4, ' ');
        if parts.next() != Some("@") {
            return Err(format!("malformed record header `{record}`"));
        }
        let size: usize = parts
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| format!("malformed size in `{record}`"))?;
        let sha = parts.next().ok_or_else(|| format!("missing checksum in `{record}`"))?;
        let path = parts.next().ok_or_else(|| format!("missing path in `{record}`"))?;
        safe_relative(path)?;
        let start = at + line_end + 1;
        let end = start
            .checked_add(size)
            .filter(|end| *end < body.len() || *end == body.len().saturating_sub(0))
            .ok_or("record size exceeds package length")?;
        if end + 1 > body.len() || body[end] != b'\n' {
            return Err(format!("record for `{path}` is truncated"));
        }
        let data = body[start..end].to_vec();
        if sha256_hex(&data) != sha {
            return Err(format!("checksum mismatch for `{path}`"));
        }
        if !seen.insert(path.to_string()) {
            return Err(format!("duplicate entry `{path}` in package"));
        }
        entries.push(Entry {
            path: path.to_string(),
            sha256: sha.to_string(),
            data,
        });
        at = end + 1;
    }
    if entries.len() != files {
        return Err(format!(
            "package declares {files} file(s) but contains {}",
            entries.len()
        ));
    }
    Ok((
        Header {
            name,
            version,
            entry,
            files,
            body_sha256,
        },
        entries,
    ))
}

pub fn unpack_entries(entries: &[Entry], destination: &Path) -> Result<(), String> {
    for entry in entries {
        let relative = safe_relative(&entry.path)?;
        let target = destination.join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        fs::write(&target, &entry.data).map_err(|e| format!("cannot write {}: {e}", target.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        let million = vec![b'a'; 1_000_000];
        assert_eq!(
            sha256_hex(&million),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn archive_roundtrip_and_tamper_detection() {
        let files = vec![
            ("src/lib.f".to_string(), b"def f() :: {\n}\n".to_vec()),
            ("Fabric.toml".to_string(), b"name = \"x\"\n".to_vec()),
        ];
        let bytes = encode_archive("x", "1.0.0", "src/lib.f", &files);
        let (header, entries) = decode_archive(&bytes).unwrap();
        assert_eq!(header.name, "x");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].data, files[0].1);

        let mut tampered = bytes.clone();
        let last = tampered.len() - 3;
        tampered[last] ^= 0xff;
        assert!(decode_archive(&tampered).is_err());
        assert!(decode_archive(&bytes[..bytes.len() - 5]).is_err());
    }

    #[test]
    fn unsafe_paths_are_rejected() {
        for bad in ["../evil", "/abs", "a/../../b", "a\\b", "", "./", "a/./.."] {
            assert!(safe_relative(bad).is_err(), "{bad}");
        }
        assert!(safe_relative("src/lib.f").is_ok());
    }
}
