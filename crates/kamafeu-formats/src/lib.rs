pub mod aps;
pub mod midi;
pub mod svp;
pub mod ufdata;
pub mod ust;
pub mod ustx;
pub mod vsqx;

pub use aps::ApsFormat;
pub use midi::MidiFormat;
pub use svp::SvpFormat;
pub use ufdata::{UfdataConversionReport, UfdataFormat};
pub use ust::UstFormat;
pub use ustx::UstxFormat;
pub use vsqx::VsqxFormat;

use std::io::Write;
use std::path::Path;

/// Writes `bytes` to `path` atomically by creating a temporary file in the same
/// directory, flushing it to disk with `sync_all`, and persisting it over the
/// target path. If any step fails, the original file (if present) is left intact.
pub(crate) fn write_atomic(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    let path = path.as_ref();
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes.as_ref())?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_atomic_creates_and_replaces_without_leaving_temp_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("project.aps");

        write_atomic(&target, b"first version").expect("initial atomic write");
        assert_eq!(std::fs::read(&target).expect("read v1"), b"first version");

        write_atomic(&target, b"second version").expect("replacement atomic write");
        assert_eq!(std::fs::read(&target).expect("read v2"), b"second version");

        let entries: Vec<_> = std::fs::read_dir(dir.path())
            .expect("read_dir")
            .filter_map(Result::ok)
            .collect();
        assert_eq!(entries.len(), 1, "no temporary files should remain");
    }

    #[test]
    fn write_atomic_preserves_target_and_cleans_up_on_persist_failure() {
        let dir = tempfile::tempdir().expect("tempdir");
        let existing_dir = dir.path().join("cannot_overwrite_dir");
        std::fs::create_dir(&existing_dir).expect("create dir");

        let err = write_atomic(&existing_dir, b"payload")
            .expect_err("persisting a file over a directory must fail");
        assert!(existing_dir.is_dir(), "target directory must remain intact");
        assert!(!err.to_string().is_empty());

        let entries: Vec<_> = std::fs::read_dir(dir.path())
            .expect("read_dir")
            .filter_map(Result::ok)
            .collect();
        assert_eq!(
            entries.len(),
            1,
            "failed atomic write must not leak temporary files"
        );
    }

    #[test]
    fn write_atomic_preserves_existing_file_when_aps_save_rejects_future_schema() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("existing.aps");
        std::fs::write(&target, b"original-content").expect("seed existing file");

        let mut project = kamafeu_model::UProject::default();
        project.schema_version = kamafeu_model::CURRENT_PROJECT_SCHEMA_VERSION + 1;
        let err = ApsFormat::save_file(&project, &target)
            .expect_err("future schema version save must fail");
        assert!(err.to_string().contains("versão futura"));
        assert_eq!(
            std::fs::read(&target).expect("read original"),
            b"original-content"
        );
    }
}
