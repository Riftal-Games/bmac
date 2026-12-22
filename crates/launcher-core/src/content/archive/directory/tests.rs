use std::io::Cursor;

use zip::ZipArchive;
use zip::read::{ArchiveOffset, Config};

use super::*;
use crate::content::fixture::{LEVEL_DAT, stating, with_comment, world_zip, zip, zip64};

fn check_within(bytes: &[u8], max_entries: u64, used: u64) -> Result<Directory, ArchiveError> {
    let limits = Limits {
        max_entries,
        ..Limits::default()
    };
    let used = Used {
        entries: used,
        ..Used::default()
    };
    check(&mut BufReader::new(Cursor::new(bytes)), &limits, &used)
}

fn check_default(bytes: &[u8]) -> Result<Directory, ArchiveError> {
    check_within(bytes, Limits::default().max_entries, 0)
}

fn set(bytes: &mut [u8], at: usize, value: &[u8]) {
    bytes[at..at + value.len()].copy_from_slice(value);
}

/// Hundreds of entries, so more than one buffer of the directory.
fn many() -> Vec<u8> {
    let names: Vec<String> = (0..500).map(|n| format!("some folder/file {n}")).collect();
    let entries: Vec<(&str, &[u8])> = names.iter().map(|name| (&**name, &b""[..])).collect();
    zip(&entries)
}

fn assert_invalid(bytes: &[u8], case: &str) {
    let checked = check_default(bytes);
    assert!(
        matches!(checked, Err(ArchiveError::Zip(ZipError::InvalidArchive(_)))),
        "{case}: {checked:?}"
    );
}

#[test]
fn the_reader_loads_the_directory_that_was_checked() {
    let world = world_zip("", "A");
    let mut stored = b"something in front".to_vec();
    stored.extend(&world);
    let cases = [
        ("plain", world.clone(), 3),
        ("empty", zip(&[]), 0),
        ("many", many(), 500),
        ("comment", with_comment(world.clone(), b"made by hand"), 3),
        (
            "longest comment",
            with_comment(world.clone(), &[b' '; u16::MAX as usize]),
            3,
        ),
        ("zip64", zip64(world.clone(), None), 3),
        (
            "zip64 with a comment",
            with_comment(zip64(world.clone(), None), b"x"),
            3,
        ),
        ("something in front", stored, 3),
        // The inner archive's end record is in the part searched as well.
        ("archive in it", zip(&[("a.mcworld", &world)]), 1),
    ];
    for (case, bytes, entries) in cases {
        let directory = check_default(&bytes).unwrap_or_else(|error| panic!("{case}: {error:?}"));
        let config = Config {
            archive_offset: ArchiveOffset::Known(directory.archive_start),
        };
        let archive = ZipArchive::with_config(config, Cursor::new(&bytes)).unwrap();
        assert_eq!(archive.central_directory_start(), directory.start, "{case}");
        assert_eq!(archive.len(), entries, "{case}");
        assert_eq!(archive.comment().is_empty(), !case.contains("comment"));
    }
}

#[test]
fn the_stated_entries_are_held_to_what_is_left() {
    let world = world_zip("", "A");
    for bytes in [world.clone(), zip64(world.clone(), None)] {
        check_within(&bytes, 3, 0).unwrap();
        check_within(&bytes, 10, 7).unwrap();
        for (max, used) in [(2, 0), (10, 8), (10, 10), (10, 11)] {
            let error = check_within(&bytes, max, used).unwrap_err();
            assert!(
                matches!(error, ArchiveError::TooManyEntries { limit } if limit == max),
                "{error:?}"
            );
        }
    }
    for count in [100_001, 20_000_000, u64::MAX] {
        let error = check_default(&zip64(world.clone(), Some(count))).unwrap_err();
        assert!(
            matches!(error, ArchiveError::TooManyEntries { limit: 100_000 }),
            "{count}: {error:?}"
        );
    }
}

#[test]
fn a_false_count_is_refused() {
    for count in [0, 1, 499, 501, 60_000, u16::MAX] {
        assert_invalid(&stating(many(), count), &format!("{count}"));
        let bytes = zip64(many(), Some(count.into()));
        assert_invalid(&bytes, &format!("zip64 {count}"));
    }
}

#[test]
fn a_directory_over_the_cap_is_refused_unread() {
    let mut bytes = vec![0; DIRECTORY_MAX as usize + 1];
    bytes.extend(&zip(&[]));
    let end = bytes.len() - END_LEN;
    set(
        &mut bytes,
        end + 12,
        &(DIRECTORY_MAX as u32 + 1).to_le_bytes(),
    );
    let error = check_default(&bytes).unwrap_err();
    assert!(
        matches!(
            error,
            ArchiveError::DirectoryTooLarge {
                limit: DIRECTORY_MAX
            }
        ),
        "{error:?}"
    );
}

#[test]
fn only_the_last_end_record_counts() {
    let one = zip(&[("level.dat", LEVEL_DAT)]);
    // With each of these after a good archive, the reader alone goes back to that archive's own end record.
    let another = stating(zip(&[]), 9);
    let cases = [
        (
            "signature in the comment",
            with_comment(one.clone(), &END_SIGNATURE),
        ),
        ("record in the comment", with_comment(one.clone(), &another)),
        ("record after the archive", [one, another].concat()),
    ];
    for (case, bytes) in cases {
        assert_eq!(
            ZipArchive::new(Cursor::new(&bytes)).unwrap().len(),
            1,
            "{case}"
        );
        assert_invalid(&bytes, case);
    }
}

#[test]
fn a_record_that_does_not_fit_its_archive_is_refused() {
    let world = world_zip("", "A");
    let end = world.len() - END_LEN;
    let large = zip64(world.clone(), None);
    let (record, locator) = (end, end + ZIP64_END_LEN);
    let changed = |bytes: &[u8], at: usize, value: &[u8]| {
        let mut bytes = bytes.to_vec();
        set(&mut bytes, at, value);
        bytes
    };
    let cases = [
        ("cut", world[..world.len() - 1].to_vec()),
        ("comment length", changed(&world, end + 20, &[1])),
        ("disk", changed(&world, end + 4, &[1])),
        ("entries on this disk", changed(&world, end + 8, &[2])),
        ("size", changed(&world, end + 12, &[1, 0])),
        ("offset", changed(&world, end + 16, &[0xFF, 0xFF])),
        ("zip64 size of record", changed(&large, record + 4, &[45])),
        ("zip64 disk", changed(&large, record + 16, &[1])),
        ("zip64 on this disk", changed(&large, record + 24, &[2])),
        ("zip64 locator disk", changed(&large, locator + 4, &[1])),
        ("zip64 locator place", changed(&large, locator + 8, &[1])),
        ("zip64 disks", changed(&large, locator + 16, &[2])),
        ("zip64 signature", changed(&large, record, b"PK\x01")),
        ("nothing", Vec::new()),
    ];
    for (case, bytes) in cases {
        assert_invalid(&bytes, case);
    }

    // Without its locator the zip64 record does not count, which leaves the largest size a plain one can state.
    let error = check_default(&changed(&large, locator, b"PK\x01")).unwrap_err();
    assert!(
        matches!(error, ArchiveError::DirectoryTooLarge { .. }),
        "{error:?}"
    );
}
