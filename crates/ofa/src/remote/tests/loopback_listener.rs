//! Each listener stamps the requests it accepts with its own tag, which no
//! header can change, and the phone listener is always `Main`, even bound to
//! loopback, so phones paired today keep working unchanged.
use crate::remote::{
    config::Settings,
    http::{Handler, Listener, Peers, Reply, Response, bind, serve},
    peer_consent,
};
use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

struct Served {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Served {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

/// Serves loopback as `tag`, answering each request with its stamped tag.
fn serve_as(tag: Listener) -> Served {
    let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = listener.local_addr().unwrap();
    let handler = Handler::new(|request| {
        Reply::Response(Response {
            body: format!("{:?}", request.listener).into_bytes(),
            headers: Vec::new(),
            status: 200,
        })
    });
    let stop = Arc::new(AtomicBool::new(false));
    let serving = stop.clone();
    let peers = Arc::new(Peers::default());
    let thread = std::thread::spawn(move || serve(&listener, tag, &peers, &handler, &serving));
    Served {
        address,
        stop,
        thread: Some(thread),
    }
}

/// The body of the answer to a request carrying `extra` headers.
fn answer(address: SocketAddr, extra: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let request = format!("GET /x HTTP/1.1\r\nHost: 127.0.0.1\r\n{extra}Connection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    let mut text = String::new();
    let _ = stream.read_to_string(&mut text);
    text.split("\r\n\r\n").nth(1).unwrap_or_default().to_owned()
}

#[test]
fn the_peer_listener_stamps_its_requests_peer() {
    let served = serve_as(Listener::Peer);
    assert_eq!(answer(served.address, ""), "Peer");
}

#[test]
fn a_loopback_phone_listener_stamps_main_and_no_header_changes_it() {
    let served = serve_as(Listener::Main);
    assert_eq!(answer(served.address, ""), "Main");
    for forged in [
        "X-OFA-Listener: Peer\r\n",
        "Listener: Peer\r\n",
        "X-Forwarded-For: 127.0.0.1\r\n",
    ] {
        assert_eq!(answer(served.address, forged), "Main", "{forged}");
    }
}

fn on(bind: IpAddr) -> Settings {
    Settings {
        bind,
        enabled: true,
        peer_link: true,
        ..Settings::default()
    }
}

#[test]
fn the_main_listener_is_main_on_any_bind_and_the_peer_one_only_when_confirmed() {
    let loopback = on(IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_eq!(
        peer_consent::listeners(&loopback, false),
        vec![(loopback.address(), Listener::Main)]
    );
    let peer: SocketAddr = "127.0.0.1:7879".parse().unwrap();
    assert_eq!(
        peer_consent::listeners(&loopback, true),
        vec![(loopback.address(), Listener::Main), (peer, Listener::Peer)]
    );
    let tailnet = on("100.101.102.103".parse().unwrap());
    let both = peer_consent::listeners(&tailnet, true);
    assert_eq!(both[0], (tailnet.address(), Listener::Main));
    // The peer listener is on loopback whatever `bind` is.
    assert_eq!(both[1], (peer, Listener::Peer));
    let off = Settings {
        enabled: false,
        ..loopback
    };
    assert!(peer_consent::listeners(&off, true).is_empty());
}
