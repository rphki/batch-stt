//! Minimal reader for the `.npz` weight files used by the mlx-community models.

use std::{collections::HashMap, ffi::c_void, fs::File, io::Read, path::Path};

use anyhow::{Context, Result, bail, ensure};
use mlx_rs::{Array, Dtype};

/// Parses one little-endian, C-ordered `.npy` blob.
pub fn parse_npy(bytes: &[u8]) -> Result<Array> {
    ensure!(bytes.len() > 12 && &bytes[..6] == b"\x93NUMPY", "not a .npy file");
    let (len, start) = if bytes[6] >= 2 {
        (u32::from_le_bytes(bytes[8..12].try_into()?) as usize, 12)
    } else {
        (u16::from_le_bytes(bytes[8..10].try_into()?) as usize, 10)
    };
    let data_start = start + len;
    let header = std::str::from_utf8(bytes.get(start..data_start).context("short header")?)?;
    let field = |key: &str| -> Result<&str> {
        let at = header.find(key).with_context(|| format!("no {key} in header"))?;
        Ok(header[at + key.len()..].trim_start_matches([':', ' ']))
    };

    ensure!(field("'fortran_order'")?.starts_with("False"), "Fortran order is unsupported");
    let descr = field("'descr'")?.trim_start_matches('\'').split('\'').next().unwrap_or("");
    let (dtype, size) = match descr {
        "<f2" => (Dtype::Float16, 2),
        "<f4" => (Dtype::Float32, 4),
        "<i4" => (Dtype::Int32, 4),
        "<i8" => (Dtype::Int64, 8),
        other => bail!("unsupported dtype {other:?}"),
    };
    let shape = field("'shape'")?;
    let shape = &shape[1..shape.find(')').context("bad shape")?];
    let shape: Vec<i32> = shape
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().context("bad shape"))
        .collect::<Result<_>>()?;

    let want = shape.iter().map(|&d| d as usize).product::<usize>() * size;
    let data = &bytes[data_start..];
    ensure!(data.len() >= want, "truncated array data");
    // SAFETY: `data` holds at least `want` bytes and MLX copies them before returning.
    Ok(unsafe { Array::from_raw_data(data.as_ptr() as *const c_void, &shape, dtype) })
}

pub fn load(path: &Path) -> Result<HashMap<String, Array>> {
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    // SAFETY: model files in the Hugging Face cache are not modified while in use.
    let map = unsafe { memmap2::Mmap::map(&file)? };
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&map[..]))?;
    let mut out = HashMap::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name()?.trim_end_matches(".npy").to_owned();
        let array = match (entry.compression(), entry.data_start()) {
            (zip::CompressionMethod::Stored, Some(start)) => {
                let start = start as usize;
                let end = start + entry.size() as usize;
                parse_npy(map.get(start..end).context("truncated archive")?)
            }
            _ => {
                let mut bytes = Vec::with_capacity(entry.size() as usize);
                entry.read_to_end(&mut bytes)?;
                parse_npy(&bytes)
            }
        }
        .with_context(|| format!("weight {name}"))?;
        out.insert(name, array);
    }
    Ok(out)
}
