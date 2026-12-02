//! Security validation for ONNX model files and SHA-256 integrity checks.
//!
//! Parses ONNX protobuf wire fields without external codegen so `asr-core` can
//! reject malicious `external_data.location` path-traversal references before
//! passing any `.onnx` file to ONNX Runtime.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::AsrError;

/// Validate a relative ONNX `external_data.location` value so it cannot escape the model directory.
pub fn is_safe_external_data_location(location: &str) -> bool {
    if location.is_empty() {
        return false;
    }
    if location.contains('\0')
        || location.contains('/')
        || location.contains('\\')
        || location.contains("..")
    {
        return false;
    }
    !location.starts_with('.')
}

/// Compute lowercase hex SHA-256 digest of a file using streaming reads.
pub fn sha256_file(path: &Path) -> Result<String, AsrError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    Ok(hex)
}

/// Verify a file matches an expected SHA-256 hex digest (case-insensitive).
pub fn verify_sha256(path: &Path, expected_hex: &str) -> Result<(), AsrError> {
    let actual = sha256_file(path)?;
    let expected = expected_hex.trim().to_ascii_lowercase();
    if actual != expected {
        return Err(AsrError::ChecksumMismatch {
            path: path.display().to_string(),
            expected,
            actual,
        });
    }
    Ok(())
}

/// Inspect an `.onnx` protobuf file and verify that `model_path` and every
/// `external_data.location` stay strictly inside `model_dir` without symlinks.
pub fn validate_onnx_model(model_path: &Path, model_dir: &Path) -> Result<Vec<String>, AsrError> {
    let canonical_dir = fs::canonicalize(model_dir)?;
    ensure_no_symlink_escape(model_path, &canonical_dir)?;

    let bytes = fs::read(model_path)?;
    let mut locations = Vec::new();
    extract_external_data_locations(&bytes, &mut locations)?;

    for loc in &locations {
        if !is_safe_external_data_location(loc) {
            return Err(AsrError::UnsafeExternalData(format!(
                "rejected location '{loc}' in {}",
                model_path.display()
            )));
        }
        let target = model_dir.join(loc);
        ensure_no_symlink_escape(&target, &canonical_dir)?;
    }

    Ok(locations)
}

fn ensure_no_symlink_escape(path: &Path, canonical_dir: &Path) -> Result<(), AsrError> {
    let meta = fs::symlink_metadata(path).map_err(|e| {
        AsrError::UnsafeExternalData(format!("cannot stat {}: {e}", path.display()))
    })?;
    if meta.file_type().is_symlink() {
        return Err(AsrError::UnsafeExternalData(format!(
            "symlinks are forbidden in model directory: {}",
            path.display()
        )));
    }
    let canonical_file = fs::canonicalize(path)?;
    if !canonical_file.starts_with(canonical_dir) {
        return Err(AsrError::UnsafeExternalData(format!(
            "path escapes model directory: {}",
            path.display()
        )));
    }
    Ok(())
}

fn extract_external_data_locations(
    model_bytes: &[u8],
    out: &mut Vec<String>,
) -> Result<(), AsrError> {
    // ModelProto: field 7 = GraphProto
    for (field, wire, payload) in ProtoIter::new(model_bytes) {
        if field == 7 && wire == 2 {
            scan_graph_proto(payload?, out)?;
        } else {
            payload?;
        }
    }
    Ok(())
}

fn scan_graph_proto(graph_bytes: &[u8], out: &mut Vec<String>) -> Result<(), AsrError> {
    // GraphProto: field 1 = repeated NodeProto, field 5 = repeated TensorProto (initializer)
    for (field, wire, payload) in ProtoIter::new(graph_bytes) {
        let data = payload?;
        if wire != 2 {
            continue;
        }
        match field {
            5 => scan_tensor_proto(data, out)?,
            1 => scan_node_proto(data, out)?,
            _ => {}
        }
    }
    Ok(())
}

fn scan_node_proto(node_bytes: &[u8], out: &mut Vec<String>) -> Result<(), AsrError> {
    // NodeProto: field 5 = repeated AttributeProto
    for (field, wire, payload) in ProtoIter::new(node_bytes) {
        let data = payload?;
        if field == 5 && wire == 2 {
            scan_attribute_proto(data, out)?;
        }
    }
    Ok(())
}

fn scan_attribute_proto(attr_bytes: &[u8], out: &mut Vec<String>) -> Result<(), AsrError> {
    // AttributeProto: field 5 = t (TensorProto), field 6 = g (GraphProto),
    // field 10 = tensors (repeated TensorProto), field 11 = graphs (repeated GraphProto)
    for (field, wire, payload) in ProtoIter::new(attr_bytes) {
        let data = payload?;
        if wire != 2 {
            continue;
        }
        match field {
            5 | 10 => scan_tensor_proto(data, out)?,
            6 | 11 => scan_graph_proto(data, out)?,
            _ => {}
        }
    }
    Ok(())
}

fn scan_tensor_proto(tensor_bytes: &[u8], out: &mut Vec<String>) -> Result<(), AsrError> {
    // TensorProto: field 13 = repeated StringStringEntryProto external_data
    for (field, wire, payload) in ProtoIter::new(tensor_bytes) {
        let data = payload?;
        if field == 13 && wire == 2 {
            if let Some(loc) = parse_external_data_entry(data)? {
                out.push(loc);
            }
        }
    }
    Ok(())
}

fn parse_external_data_entry(entry_bytes: &[u8]) -> Result<Option<String>, AsrError> {
    let mut key: Option<&[u8]> = None;
    let mut val: Option<&[u8]> = None;
    for (field, wire, payload) in ProtoIter::new(entry_bytes) {
        let data = payload?;
        if wire != 2 {
            continue;
        }
        match field {
            1 => key = Some(data),
            2 => val = Some(data),
            _ => {}
        }
    }
    if key == Some(b"location") {
        let raw = val.ok_or_else(|| {
            AsrError::UnsafeExternalData("empty external_data location value".to_string())
        })?;
        let loc = std::str::from_utf8(raw).map_err(|_| {
            AsrError::UnsafeExternalData("non-UTF-8 external_data location".to_string())
        })?;
        return Ok(Some(loc.to_string()));
    }
    Ok(None)
}

struct ProtoIter<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ProtoIter<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn read_varint(&mut self) -> Result<u64, AsrError> {
        let mut result = 0_u64;
        let mut shift = 0_u32;
        while self.pos < self.buf.len() {
            let b = self.buf[self.pos];
            self.pos += 1;
            result |= u64::from(b & 0x7f) << shift;
            if (b & 0x80) == 0 {
                return Ok(result);
            }
            shift += 7;
            if shift >= 64 {
                return Err(AsrError::InvalidModel(
                    "malformed protobuf varint".to_string(),
                ));
            }
        }
        Err(AsrError::InvalidModel(
            "unexpected EOF in protobuf varint".to_string(),
        ))
    }
}

impl<'a> Iterator for ProtoIter<'a> {
    type Item = (u32, u8, Result<&'a [u8], AsrError>);

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos >= self.buf.len() {
            return None;
        }
        let tag = match self.read_varint() {
            Ok(t) => t,
            Err(e) => {
                self.pos = self.buf.len();
                return Some((0, 0, Err(e)));
            }
        };
        let field = (tag >> 3) as u32;
        let wire = (tag & 0x07) as u8;
        let payload = match wire {
            0 => match self.read_varint() {
                Ok(_) => Ok(&self.buf[0..0]),
                Err(e) => {
                    self.pos = self.buf.len();
                    Err(e)
                }
            },
            1 => {
                if self.pos + 8 > self.buf.len() {
                    self.pos = self.buf.len();
                    Err(AsrError::InvalidModel("truncated 64-bit field".to_string()))
                } else {
                    let s = &self.buf[self.pos..self.pos + 8];
                    self.pos += 8;
                    Ok(s)
                }
            }
            2 => match self.read_varint() {
                Ok(len) => {
                    let len_usize = usize::try_from(len).unwrap_or(usize::MAX);
                    if len_usize > self.buf.len().saturating_sub(self.pos) {
                        self.pos = self.buf.len();
                        Err(AsrError::InvalidModel(
                            "truncated length-delimited field".to_string(),
                        ))
                    } else {
                        let s = &self.buf[self.pos..self.pos + len_usize];
                        self.pos += len_usize;
                        Ok(s)
                    }
                }
                Err(e) => {
                    self.pos = self.buf.len();
                    Err(e)
                }
            },
            5 => {
                if self.pos + 4 > self.buf.len() {
                    self.pos = self.buf.len();
                    Err(AsrError::InvalidModel("truncated 32-bit field".to_string()))
                } else {
                    let s = &self.buf[self.pos..self.pos + 4];
                    self.pos += 4;
                    Ok(s)
                }
            }
            other => {
                self.pos = self.buf.len();
                Err(AsrError::InvalidModel(format!(
                    "unsupported protobuf wire type {other}"
                )))
            }
        };
        Some((field, wire, payload))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn encode_bytes_field(field: u32, payload: &[u8], out: &mut Vec<u8>) {
        encode_varint((u64::from(field) << 3) | 2, out);
        encode_varint(payload.len() as u64, out);
        out.extend_from_slice(payload);
    }

    fn build_synthetic_onnx(location: &str) -> Vec<u8> {
        let mut entry = Vec::new();
        encode_bytes_field(1, b"location", &mut entry);
        encode_bytes_field(2, location.as_bytes(), &mut entry);

        let mut tensor = Vec::new();
        encode_bytes_field(13, &entry, &mut tensor);

        let mut graph = Vec::new();
        encode_bytes_field(5, &tensor, &mut graph);

        let mut model = Vec::new();
        encode_bytes_field(7, &graph, &mut model);
        model
    }

    fn make_temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("push2text_guard_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn accepts_safe_external_data_inside_model_dir() {
        let dir = make_temp_dir("ok");
        let model_path = dir.join("model.onnx");
        let weights_path = dir.join("model.weights");
        fs::write(&weights_path, b"dummy weights").unwrap();
        fs::write(&model_path, build_synthetic_onnx("model.weights")).unwrap();

        let locs = validate_onnx_model(&model_path, &dir).unwrap();
        assert_eq!(locs, vec!["model.weights".to_string()]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_path_traversal_external_data() {
        let dir = make_temp_dir("traversal");
        let model_path = dir.join("model.onnx");
        fs::write(&model_path, build_synthetic_onnx("../../../etc/passwd")).unwrap();

        let err = validate_onnx_model(&model_path, &dir).unwrap_err();
        assert!(matches!(err, AsrError::UnsafeExternalData(_)));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_weights() {
        let dir = make_temp_dir("symlink");
        let outside = make_temp_dir("outside");
        let outside_file = outside.join("secret.bin");
        fs::write(&outside_file, b"secret").unwrap();

        let model_path = dir.join("model.onnx");
        let weights_link = dir.join("model.weights");
        std::os::unix::fs::symlink(&outside_file, &weights_link).unwrap();
        fs::write(&model_path, build_synthetic_onnx("model.weights")).unwrap();

        let err = validate_onnx_model(&model_path, &dir).unwrap_err();
        assert!(matches!(err, AsrError::UnsafeExternalData(_)));
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&outside).unwrap();
    }

    #[test]
    fn sha256_verify_works() {
        let dir = make_temp_dir("sha");
        let f = dir.join("hello.txt");
        fs::write(&f, b"abc").unwrap();
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        verify_sha256(&f, expected).unwrap();
        let mismatch = verify_sha256(&f, "0".repeat(64).as_str()).unwrap_err();
        assert!(matches!(mismatch, AsrError::ChecksumMismatch { .. }));
        fs::remove_dir_all(&dir).unwrap();
    }
}
