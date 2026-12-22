package tailnet

import (
	"bufio"
	"context"
	"crypto/subtle"
	"encoding/base64"
	"errors"
	"io"
	"net"
	"net/http"
	"net/http/httputil"
	"net/netip"
	"strings"
	"sync"
	"time"

	"tailscale.com/net/tsaddr"
)

// proxyUser is the fixed Basic user name; the password is the secret.
const proxyUser = "ofa"

// notSentHeader marks a 502 the proxy answered because it could not reach
// the destination: the request never left the phone, so the app may queue a
// write it would otherwise count as possibly delivered (Api.kt, Outbox.kt).
const notSentHeader = "X-Ofa-Not-Sent"

// dialTimeout bounds reaching a peer; the app's own connect timeout only
// covers the loopback hop to this proxy.
const dialTimeout = 10 * time.Second

var errNotTailnet = errors.New("destination is not on the tailnet")

// notSent wraps every failure before a connection to the destination exists.
type notSent struct{ err error }

func (e notSent) Error() string { return e.err.Error() }
func (e notSent) Unwrap() error { return e.err }

// proxy is an HTTP forward proxy onto the tailnet for this app's own
// connections (the API and the Browser screen's WebView). It listens on
// loopback, where any app on the phone can reach it, so every request must
// carry the Basic credentials, and it only ever reaches tailnet addresses.
type proxy struct {
	pass    string
	realm   string
	resolve func(host string) (netip.Addr, bool)
	dial    func(ctx context.Context, network, addr string) (net.Conn, error)
	forward *httputil.ReverseProxy
}

func newProxy(pass, realm string, resolve func(string) (netip.Addr, bool), dial func(context.Context, string, string) (net.Conn, error)) *proxy {
	p := &proxy{pass: pass, realm: realm, resolve: resolve, dial: dial}
	p.forward = &httputil.ReverseProxy{
		// The request already holds the absolute URL; hop-by-hop headers,
		// Proxy-Authorization included, are removed by ReverseProxy itself.
		// ReverseProxy also clears Close, which the app sets on every write.
		Rewrite: func(r *httputil.ProxyRequest) { r.Out.Close = r.In.Close },
		// Only the proxy itself may say a request was not sent: a backend's
		// copy of the header would make the app resend a write it delivered.
		ModifyResponse: func(resp *http.Response) error {
			resp.Header.Del(notSentHeader)
			return nil
		},
		Transport: closeAware{
			pooled: &http.Transport{DialContext: p.dialTailnet, IdleConnTimeout: 30 * time.Second},
			fresh:  &http.Transport{DialContext: p.dialTailnet, DisableKeepAlives: true},
		},
		ErrorHandler: func(w http.ResponseWriter, _ *http.Request, err error) {
			if errors.As(err, new(notSent)) {
				w.Header().Set(notSentHeader, "1")
			}
			w.WriteHeader(statusFor(err))
		},
	}
	return p
}

// closeAware sends a request that asked to close its connection (the app's
// writes) on a new connection: a pooled one to a computer that went away
// would take the write and time out, where a new one fails to connect and the
// app can queue the write as not sent.
type closeAware struct{ pooled, fresh http.RoundTripper }

func (t closeAware) RoundTrip(r *http.Request) (*http.Response, error) {
	if r.Close {
		return t.fresh.RoundTrip(r)
	}
	return t.pooled.RoundTrip(r)
}

func statusFor(err error) int {
	if errors.Is(err, errNotTailnet) {
		return http.StatusForbidden
	}
	return http.StatusBadGateway
}

func (p *proxy) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	if !p.authorized(r.Header.Get("Proxy-Authorization")) {
		w.Header().Set("Proxy-Authenticate", `Basic realm="`+p.realm+`"`)
		w.WriteHeader(http.StatusProxyAuthRequired)
		return
	}
	if r.Method == http.MethodConnect {
		p.connect(w, r)
		return
	}
	if r.URL.Scheme != "http" || r.URL.Host == "" {
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	p.forward.ServeHTTP(w, r)
}

func (p *proxy) authorized(header string) bool {
	encoded, ok := strings.CutPrefix(header, "Basic ")
	if !ok {
		return false
	}
	raw, err := base64.StdEncoding.DecodeString(strings.TrimSpace(encoded))
	if err != nil {
		return false
	}
	user, pass, ok := strings.Cut(string(raw), ":")
	userOK := subtle.ConstantTimeCompare([]byte(user), []byte(proxyUser))
	passOK := subtle.ConstantTimeCompare([]byte(pass), []byte(p.pass))
	return ok && userOK&passOK == 1
}

// dialTailnet resolves `addr` through the node (an IP, or a peer's MagicDNS
// name) and refuses anything outside Tailscale's ranges.
func (p *proxy) dialTailnet(ctx context.Context, network, addr string) (net.Conn, error) {
	host, port, err := net.SplitHostPort(addr)
	if err != nil {
		return nil, notSent{err}
	}
	ip, ok := p.resolve(host)
	// Quad100 (the node's own DNS and web) is in the range but is not a peer.
	if !ok || !tsaddr.IsTailscaleIP(ip) || ip == tsaddr.TailscaleServiceIP() || ip == tsaddr.TailscaleServiceIPv6() {
		return nil, notSent{errNotTailnet}
	}
	ctx, cancel := context.WithTimeout(ctx, dialTimeout)
	defer cancel()
	conn, err := p.dial(ctx, network, net.JoinHostPort(ip.String(), port))
	if err != nil {
		return nil, notSent{err}
	}
	return conn, nil
}

// connect tunnels one CONNECT request (WebSockets from the WebView).
func (p *proxy) connect(w http.ResponseWriter, r *http.Request) {
	hijacker, ok := w.(http.Hijacker)
	if !ok {
		w.WriteHeader(http.StatusInternalServerError)
		return
	}
	upstream, err := p.dialTailnet(r.Context(), "tcp", r.Host)
	if err != nil {
		w.WriteHeader(statusFor(err))
		return
	}
	client, buffered, err := hijacker.Hijack()
	if err != nil {
		upstream.Close()
		return
	}
	if _, err := io.WriteString(client, "HTTP/1.1 200 Connection established\r\n\r\n"); err != nil {
		client.Close()
		upstream.Close()
		return
	}
	splice(client, buffered.Reader, upstream)
}

// splice copies both ways until either side ends, then closes both.
func splice(client net.Conn, pending *bufio.Reader, upstream net.Conn) {
	var once sync.Once
	closeBoth := func() {
		client.Close()
		upstream.Close()
	}
	go func() {
		io.Copy(upstream, pending)
		once.Do(closeBoth)
	}()
	io.Copy(client, upstream)
	once.Do(closeBoth)
}
