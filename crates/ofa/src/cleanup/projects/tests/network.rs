//! A home folder whose file system cannot be told is not walked, and says
//! so as that, not as a network file system.
use super::*;

#[test]
fn a_file_system_that_cannot_be_told_is_its_own_error() {
    let missing = Path::new("/nonexistent/ofa-test/home");
    assert!(walk::network_home(missing).is_err());
    let error = Error::FileSystem(std::io::ErrorKind::NotFound.into());
    assert!(!error.to_string().contains("network"), "{error}");
    let (_temp, home) = home();
    // A temp folder is on a local disk, or at least its type is read.
    assert!(walk::network_home(&home).is_ok());
}

#[test]
fn the_walk_reads_a_mount_table_as_long_as_removal_does() {
    use crate::cleanup::home::mounts::read_mountinfo;
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let table = temp.path().join("mountinfo");
    // Past the walk's old 1 MiB cap, within the shared 4 MiB one.
    let mut text = String::from("36 35 0:40 / / rw - fuseblk /dev/sdb1 rw\n");
    text.push_str(&" ".repeat(2 << 20));
    fs::write(&table, &text).unwrap();
    let read = read_mountinfo(&table).unwrap();
    assert!(!walk::network(0x6573_5546, Path::new("/home/u"), || Some(
        read
    )));
}
