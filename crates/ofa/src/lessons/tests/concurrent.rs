use super::*;

#[test]
fn writers_changing_one_file_at_once_keep_every_lesson() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lessons").join("repo.json");
    let writers: Vec<_> = (0..8)
        .map(|writer| {
            let path = path.clone();
            std::thread::spawn(move || {
                for n in 0..4 {
                    modify_at(&path, |found| {
                        found.add(&format!("writer {writer} lesson {n}"), Kind::Fact)?;
                        Ok(())
                    })
                    .unwrap();
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().unwrap();
    }
    assert_eq!(read_at(&path).unwrap().items().len(), 32);
}

#[test]
fn a_refused_change_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("repo.json");
    modify_at(&path, |found| {
        found.add("kept", Kind::Fact)?;
        Ok(())
    })
    .unwrap();
    let refused = modify_at(&path, |found| {
        found.clear();
        found.forget(1)?;
        Ok(())
    });
    assert!(matches!(
        refused,
        Err(crate::Error::Lessons(Error::NoLesson(1)))
    ));
    assert_eq!(read_at(&path).unwrap().items()[0].text, "kept");
}
