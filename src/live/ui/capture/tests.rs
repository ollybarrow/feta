use super::*;

#[test]
fn movie_covers_both_endpoints_and_preserves_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("swarm.mp4");
    let mut movie = Capture::movie(&path).unwrap();
    assert_eq!(movie.progress(), Some(0.));
    movie.frame = Some(FRAMES - 1);
    assert_eq!(movie.progress(), Some(1.));
    movie.frame = Some(FRAMES);
    assert_eq!(movie.progress(), Some(1.));
    assert!(Capture::new(&path).is_err());
    assert!(Capture::movie(&path.with_extension("png")).is_err());
    assert_eq!(
        Capture::new(&path.with_extension("png"))
            .unwrap()
            .progress(),
        None
    );
    std::fs::write(&path, "original").unwrap();
    assert!(Capture::movie(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"original");
}

fn step(capture: &mut Capture, ctx: &Context, events: Vec<Event>) -> Vec<UserData> {
    let input = eframe::egui::RawInput {
        events,
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| capture.tick(ctx, true, None));
    out.viewport_output[&eframe::egui::ViewportId::ROOT]
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            ViewportCommand::Screenshot(tag) => Some(tag.clone()),
            _ => None,
        })
        .collect()
}

fn image(tag: UserData, size: [usize; 2]) -> Event {
    Event::Screenshot {
        viewport_id: eframe::egui::ViewportId::ROOT,
        user_data: tag,
        image: Arc::new(ColorImage::filled(size, eframe::egui::Color32::RED)),
    }
}

#[test]
fn waits_for_tagged_readback_and_never_reissues_an_inflight_request() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("swarm.mp4");
    let mut movie = Capture::movie(&path).unwrap();
    let ctx = Context::default();
    let tags: Vec<_> = (0..5)
        .flat_map(|_| step(&mut movie, &ctx, vec![]))
        .collect();
    assert_eq!(tags.len(), 1);
    let unrelated = image(UserData::new(17usize), [24, 32]);
    assert!(step(&mut movie, &ctx, vec![unrelated]).is_empty());
    assert_eq!(movie.progress(), Some(0.));
    assert!(!path.exists());
    movie.start -= Duration::from_secs(91);
    step(&mut movie, &ctx, vec![]);
    assert!(movie.result.lock().unwrap().as_ref().unwrap().is_err());
    assert!(!path.exists());
}

#[test]
fn snapshot_saves_one_png() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shot.png");
    let mut snap = Capture::new(&path).unwrap();
    let ctx = Context::default();
    let tags: Vec<_> = (0..4).flat_map(|_| step(&mut snap, &ctx, vec![])).collect();
    assert_eq!(tags.len(), 1);
    step(&mut snap, &ctx, vec![image(tags[0].clone(), [31, 17])]);
    let result = snap.result.lock().unwrap().take().unwrap().unwrap();
    assert_eq!(result["width"], 31);
    assert_eq!(result["height"], 17);
    assert!(std::fs::read(&path).unwrap().starts_with(b"\x89PNG"));
    assert!(Capture::new(&path).is_err());
}

#[test]
#[ignore = "requires ffmpeg with libx264"]
fn real_movie_uses_all_frames_and_cancels_on_resize() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.mp4");
    for resize in [true, false] {
        let mut capture = Capture::movie(&path).unwrap();
        let ctx = Context::default();
        let start = Instant::now();
        let mut events = Vec::new();
        let mut seen = 0usize;
        while capture.result.lock().unwrap().is_none() {
            assert!(start.elapsed() < Duration::from_secs(30));
            for tag in step(&mut capture, &ctx, std::mem::take(&mut events)) {
                assert_eq!(
                    tag.data.as_ref().unwrap().downcast_ref::<usize>(),
                    Some(&seen)
                );
                let size = if resize && seen == 1 {
                    [48, 30]
                } else {
                    [41, 31]
                };
                events.push(image(tag, size));
                seen += 1;
            }
            if events.is_empty() {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        let result = capture.result.lock().unwrap().take().unwrap();
        if resize {
            assert!(result.unwrap_err().contains("resized"));
            assert!(!path.exists());
        } else {
            let report = result.unwrap();
            assert_eq!(seen, FRAMES);
            assert_eq!(report["width"], 40);
            assert_eq!(report["height"], 30);
            assert_eq!(&std::fs::read(&path).unwrap()[4..8], b"ftyp");
        }
    }
}
