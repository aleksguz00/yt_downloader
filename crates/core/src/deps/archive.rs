//! Распаковка zip и tar.xz (чистый Rust, без системных утилит).

use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::Path;

use crate::fsutil::safe_join;
use crate::{Error, Result};

use super::platform::ArchiveKind;

/// Распаковывает в `dest` только нужные файлы: `map` получает путь внутри архива
/// (через `/`) и возвращает путь назначения внутри `dest` или `None`, чтобы пропустить.
/// Возвращает число распакованных файлов.
pub fn extract(
    archive: &Path,
    kind: ArchiveKind,
    dest: &Path,
    map: impl Fn(&str) -> Option<String>,
) -> Result<usize> {
    let file = File::open(archive).map_err(|e| Error::io(archive, e))?;
    let reader = BufReader::new(file);
    match kind {
        ArchiveKind::Zip => extract_zip(reader, dest, map),
        ArchiveKind::TarXz => extract_tar(lzma_rust2::XzReader::new(reader, true), dest, map),
    }
}

fn extract_zip<R: Read + io::Seek>(
    reader: R,
    dest: &Path,
    map: impl Fn(&str) -> Option<String>,
) -> Result<usize> {
    let mut zip = zip::ZipArchive::new(reader).map_err(archive_err)?;
    let mut count = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(archive_err)?;
        if entry.is_dir() {
            continue;
        }
        // enclosed_name() = None для путей с `..` или абсолютных — такие пропускаем.
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let name = name.to_string_lossy().replace('\\', "/");
        let Some(rel) = map(&name) else { continue };
        let out_path = safe_join(dest, &rel)?;
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        let mut out = File::create(&out_path).map_err(|e| Error::io(&out_path, e))?;
        io::copy(&mut entry, &mut out).map_err(|e| Error::io(&out_path, e))?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&out_path, fs::Permissions::from_mode(mode & 0o777))
                .map_err(|e| Error::io(&out_path, e))?;
        }
        count += 1;
    }
    Ok(count)
}

fn extract_tar<R: Read>(
    reader: R,
    dest: &Path,
    map: impl Fn(&str) -> Option<String>,
) -> Result<usize> {
    let mut tar = tar::Archive::new(reader);
    let mut count = 0;
    for entry in tar.entries().map_err(|e| Error::Archive(e.to_string()))? {
        let mut entry = entry.map_err(|e| Error::Archive(e.to_string()))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let name = entry
            .path()
            .map_err(|e| Error::Archive(e.to_string()))?
            .to_string_lossy()
            .replace('\\', "/");
        let Some(rel) = map(&name) else { continue };
        let out_path = safe_join(dest, &rel)?;
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        // unpack сохраняет права доступа (бит исполнения) на Linux.
        entry
            .unpack(&out_path)
            .map_err(|e| Error::io(&out_path, e))?;
        count += 1;
    }
    Ok(count)
}

fn archive_err(e: zip::result::ZipError) -> Error {
    Error::Archive(e.to_string())
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::write::SimpleFileOptions;

    use super::*;

    fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .unix_permissions(0o755);
        for (name, data) in files {
            w.start_file(*name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn make_tar(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        for (name, data) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, name, *data).unwrap();
        }
        b.into_inner().unwrap()
    }

    #[test]
    fn zip_extracts_only_mapped_files() {
        let data = make_zip(&[("pkg/bin/tool", b"bin"), ("pkg/README", b"doc")]);
        let dir = tempfile::tempdir().unwrap();
        let n = extract_zip(Cursor::new(data), dir.path(), |p| {
            p.ends_with("/bin/tool").then(|| "tool".to_owned())
        })
        .unwrap();
        assert_eq!(n, 1);
        assert_eq!(fs::read(dir.path().join("tool")).unwrap(), b"bin");
        assert!(!dir.path().join("README").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.path().join("tool"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o111, 0o111, "executable bit kept");
        }
    }

    #[test]
    fn tar_extracts_nested_paths() {
        let data = make_tar(&[("a/bin/ffmpeg", b"x"), ("a/doc/faq.html", b"y")]);
        let dir = tempfile::tempdir().unwrap();
        let n = extract_tar(Cursor::new(data), dir.path(), |p| {
            super::super::platform::map_entry(super::super::Tool::Ffmpeg, p)
        })
        .unwrap();
        assert_eq!(n, 1);
        assert!(dir.path().join("ffmpeg").exists());
    }

    #[test]
    fn mapping_to_unsafe_path_is_an_error() {
        let data = make_zip(&[("file", b"x")]);
        let dir = tempfile::tempdir().unwrap();
        let res = extract_zip(Cursor::new(data), dir.path(), |_| Some("../escape".into()));
        assert!(matches!(res, Err(Error::Archive(_))));
    }
}
