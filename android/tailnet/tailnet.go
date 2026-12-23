// Package tailnet is OFA Remote's embedded Tailscale node, bound into the
// Android app with gomobile. The node runs in the app's process (tsnet,
// userspace networking, no VPN) and the app reaches the tailnet through an
// authenticated HTTP proxy on loopback that only dials tailnet addresses.
//
// Every exported function recovers its own panics: a panic crossing the JNI
// boundary would end the whole app, and the app must keep working without
// the node.
package tailnet

import (
	"context"
	"crypto/rand"
	"errors"
	"fmt"
	"net"
	"net/http"
	"net/netip"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"tailscale.com/client/local"
	// Android refuses net.Interfaces to apps; this reports the routes the
	// kernel picks instead, which is enough for magicsock (see its doc).
	_ "tailscale.com/feature/androidbin"
	"tailscale.com/ipn"
	"tailscale.com/tsnet"
)

// Listener receives the node's events on a Go thread. State is one of
// ipn.State's names: NoState, NeedsLogin, NeedsMachineAuth, Stopped,
// Starting, Running.
type Listener interface {
	OnState(state string)
	OnLoginURL(url string)
	OnError(message string)
}

type node struct {
	srv    *tsnet.Server
	lc     *local.Client
	server *http.Server
	addr   string
	pass   string
	realm  string
	cancel context.CancelFunc
}

var (
	mu  sync.Mutex
	cur *node
)

// Start starts the node with its state in `dir`, once per process until
// Stop; a second call while it runs does nothing. `authKey` is used only
// when the node must log in (a new node or an expired key).
func Start(dir, hostname, authKey string, l Listener) (err error) {
	defer recoverInto(&err)
	mu.Lock()
	defer mu.Unlock()
	if cur != nil {
		return nil
	}
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return err
	}
	if err := appEnv(dir); err != nil {
		return err
	}
	srv := &tsnet.Server{
		Dir:      dir,
		Hostname: hostname,
		AuthKey:  authKey,
		// The login URL arrives through the IPN bus; nothing goes to logcat.
		UserLogf: func(string, ...any) {},
	}
	n, err := start(srv, l)
	if err != nil {
		srv.Close()
		return err
	}
	cur = n
	return nil
}

func start(srv *tsnet.Server, l Listener) (*node, error) {
	if err := srv.Start(); err != nil {
		return nil, err
	}
	lc, err := srv.LocalClient()
	if err != nil {
		return nil, err
	}
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		return nil, err
	}
	ctx, cancel := context.WithCancel(context.Background())
	n := &node{
		srv:    srv,
		lc:     lc,
		addr:   ln.Addr().String(),
		pass:   rand.Text(),
		realm:  "OFA tailnet " + rand.Text()[:12],
		cancel: cancel,
	}
	resolve := func(host string) (netip.Addr, bool) {
		ip, ok := n.resolve(ctx, host)
		// The node's own addresses reach its peerapi, not the computer.
		if ip4, ip6 := srv.TailscaleIPs(); ok && (ip == ip4 || ip == ip6) {
			return netip.Addr{}, false
		}
		return ip, ok
	}
	n.server = &http.Server{
		Handler:           newProxy(n.pass, n.realm, resolve, srv.Dial),
		ReadHeaderTimeout: 10 * time.Second,
	}
	go n.server.Serve(ln)
	go watch(ctx, lc, l)
	return n, nil
}

// watch forwards the node's state, login URLs and errors until Stop.
func watch(ctx context.Context, lc *local.Client, l Listener) {
	defer func() { _ = recover() }()
	w, err := lc.WatchIPNBus(ctx, ipn.NotifyInitialState)
	if err != nil {
		l.OnError(err.Error())
		return
	}
	defer w.Close()
	for {
		n, err := w.Next()
		if err != nil {
			if ctx.Err() == nil {
				l.OnError(err.Error())
			}
			return
		}
		if n.ErrMessage != nil {
			l.OnError(*n.ErrMessage)
		}
		if n.BrowseToURL != nil {
			l.OnLoginURL(*n.BrowseToURL)
		}
		if n.State != nil {
			l.OnState(n.State.String())
		}
	}
}

// Stop stops the node; its saved login stays in its directory.
func Stop() {
	defer recoverInto(new(error))
	mu.Lock()
	defer mu.Unlock()
	stopLocked()
}

func stopLocked() {
	if cur == nil {
		return
	}
	cur.cancel()
	cur.server.Close()
	cur.srv.Close()
	cur = nil
}

// Login asks the running node for a login URL, which arrives through
// OnLoginURL. The node asks by itself only when it starts; one whose key
// expired while it ran waits in NeedsLogin until asked.
func Login() (err error) {
	defer recoverInto(&err)
	n := running()
	if n == nil {
		return errors.New("tailnet: the node is not running")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	return n.lc.StartLoginInteractive(ctx)
}

// Logout logs the node out, stops it and deletes `dir`. The logout itself
// is best effort: with the directory gone the node's key is forgotten anyway.
func Logout(dir string) (err error) {
	defer recoverInto(&err)
	mu.Lock()
	defer mu.Unlock()
	if cur != nil {
		ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
		_ = cur.lc.Logout(ctx)
		cancel()
		stopLocked()
	}
	return os.RemoveAll(dir)
}

// ProxyAddr is the proxy's `127.0.0.1:port`, empty when stopped. It, the
// password and the realm change on every Start.
func ProxyAddr() string { return field(func(n *node) string { return n.addr }) }

// ProxyUser is the proxy's Basic user name.
func ProxyUser() string { return proxyUser }

// ProxyPass is the proxy's Basic password.
func ProxyPass() string { return field(func(n *node) string { return n.pass }) }

// ProxyRealm is the realm the proxy sends with a 407, so the WebView's
// auth callback (which is not told the port) can tell it from other servers.
func ProxyRealm() string { return field(func(n *node) string { return n.realm }) }

// SelfIP is this node's tailnet IPv4 address, empty before it has one.
func SelfIP() string {
	return field(func(n *node) string {
		ip4, _ := n.srv.TailscaleIPs()
		if !ip4.IsValid() {
			return ""
		}
		return ip4.String()
	})
}

// SelfName is this node's MagicDNS name, empty before it has one.
func SelfName() (name string) {
	defer recoverInto(new(error))
	n := running()
	if n == nil {
		return ""
	}
	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancel()
	st, err := n.lc.StatusWithoutPeers(ctx)
	if err != nil || st.Self == nil {
		return ""
	}
	return strings.TrimSuffix(st.Self.DNSName, ".")
}

// Resolve is the tailnet IP of the peer named `name`, empty if there is none.
func Resolve(name string) (ip string) {
	defer recoverInto(new(error))
	n := running()
	if n == nil {
		return ""
	}
	addr, ok := n.resolve(context.Background(), name)
	if !ok {
		return ""
	}
	return addr.String()
}

// NetworkChanged tells the node the phone's network changed. Android only
// polls for that every ten minutes and expects the app to say so sooner.
func NetworkChanged() {
	defer recoverInto(new(error))
	n := running()
	if n == nil {
		return
	}
	if mon, ok := n.srv.Sys().NetMon.GetOK(); ok {
		mon.InjectEvent()
	}
}

func (n *node) resolve(ctx context.Context, host string) (netip.Addr, bool) {
	if ip, err := netip.ParseAddr(host); err == nil {
		return ip, true
	}
	ctx, cancel := context.WithTimeout(ctx, 3*time.Second)
	defer cancel()
	st, err := n.lc.Status(ctx)
	if err != nil {
		return netip.Addr{}, false
	}
	peers := make([]peer, 0, len(st.Peer))
	for _, p := range st.Peer {
		peers = append(peers, peer{dnsName: p.DNSName, ips: p.TailscaleIPs})
	}
	suffix := ""
	if st.CurrentTailnet != nil {
		suffix = st.CurrentTailnet.MagicDNSSuffix
	}
	return lookup(peers, suffix, host)
}

func running() *node {
	mu.Lock()
	defer mu.Unlock()
	return cur
}

func field(get func(*node) string) (value string) {
	// A panic in tsnet must reach Kotlin as an empty value, never take the app down.
	defer recoverInto(new(error))
	n := running()
	if n == nil {
		return ""
	}
	return get(n)
}

func recoverInto(err *error) {
	if r := recover(); r != nil {
		*err = errors.Join(*err, fmt.Errorf("tailnet: %v", r))
	}
}

// appEnv gives tsnet somewhere to write inside the app's own storage. An
// Android app process has no $HOME, runs in /, and cannot write the default
// temp dir, so logpolicy.LogsDir finds no place and panics ("no safe place
// found to store log state"). Variables already set are left alone.
func appEnv(dir string) error {
	for name, sub := range map[string]string{"XDG_CACHE_HOME": "cache", "TMPDIR": "tmp"} {
		if os.Getenv(name) != "" {
			continue
		}
		path := filepath.Join(dir, sub)
		if err := os.MkdirAll(path, 0o700); err != nil {
			return err
		}
		if err := os.Setenv(name, path); err != nil {
			return err
		}
	}
	return nil
}
