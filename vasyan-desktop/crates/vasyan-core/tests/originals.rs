use vasyan_core::{api::VasyanApi, innertube, logger, storage};

#[tokio::test]
#[ignore = "requires a working YouTube connection"]
async fn youtube_route_probe() {
    let dir = tempfile::tempdir().unwrap();
    storage::set_app_data_dir(dir.path().to_owned());
    let api = VasyanApi::new(None);
    let mut success = false;
    for id in ["jNQXAC9IVRw", "enIs5hIdA_A", "fPDo_OA5nJg"] {
        logger::clear();
        if let Ok(stream) = innertube::resolve_youtube_audio(api.http(), id).await {
            assert_eq!(stream.recording_id.as_deref(), Some(id));
            success = true;
        }
        for line in logger::snapshot().iter().filter(|l| l.contains("[route]")) {
            assert!(!line.contains("://") && !line.contains('?'));
            eprintln!("{line}");
        }
        if success {
            break;
        }
    }
    assert!(success, "No accessible control stream");
}
