pub use kamafeu_formats::{
    aps, midi, svp, ufdata, ust, ustx, vsqx, ApsFormat, MidiFormat, SvpFormat,
    UfdataConversionReport, UfdataFormat, UstFormat, UstxFormat, VsqxFormat,
};

#[cfg(test)]
mod tests {
    #[test]
    fn test_compute_next_incremental_path() {
        use crate::gui::KamafeuStudioApp;

        let temp = tempfile::tempdir().unwrap();
        let base_path = temp.path().join("my_song.aps");

        // Initial incremental from my_song.aps should be my_song_v2.aps
        let v2 = KamafeuStudioApp::compute_next_incremental_path(&base_path);
        assert_eq!(v2.file_name().unwrap(), "my_song_v2.aps");

        // If my_song_v2.aps exists on disk, next is v3
        std::fs::write(&v2, "{}").unwrap();
        let v3 = KamafeuStudioApp::compute_next_incremental_path(&v2);
        assert_eq!(v3.file_name().unwrap(), "my_song_v3.aps");
    }
}
