//! Docker Desktop's socket under `~/.docker` is not trusted as this
//! machine's daemon by its path, and the drawer does not claim it runs on
//! another machine either.
use crate::cleanup::docker::{Endpoint, endpoint};

#[test]
fn a_docker_desktop_socket_is_not_counted_as_local() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let runtime = home.join("runtime");
    for dir in [".docker/run", ".docker/desktop"] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }
    std::fs::create_dir_all(&runtime).unwrap();
    for socket in [".docker/run/docker.sock", ".docker/desktop/docker.sock"] {
        let host = format!("unix://{}", home.join(socket).display());
        assert_eq!(
            endpoint(None, &host, Some(&runtime)),
            Endpoint::Remote(host.clone())
        );
    }
    // The rootless socket beside it still is.
    let rootless = format!("unix://{}", runtime.join("docker.sock").display());
    assert_eq!(
        endpoint(None, &rootless, Some(&runtime)),
        Endpoint::Local(rootless.clone())
    );
}
