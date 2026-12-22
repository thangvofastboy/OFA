package tailnet

import (
	"bufio"
	"context"
	"encoding/base64"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"net/url"
	"strings"
	"testing"
	"time"
)

const (
	testPass  = "secret"
	testRealm = "OFA tailnet test"
	tailnetIP = "100.101.102.103"
	publicIP  = "93.184.216.34"
	peerName  = "may-ban.tail1234.ts.net"
)

// fixture runs the proxy with a dialer that sends every tailnet address to
// `backend` (the test's stand-in for the computer) and records what it dialed.
type fixture struct {
	proxy  *httptest.Server
	dialed chan string
}

func newFixture(t *testing.T, backend string) *fixture {
	t.Helper()
	f := &fixture{dialed: make(chan string, 8)}
	resolve := func(host string) (netip.Addr, bool) {
		if ip, err := netip.ParseAddr(host); err == nil {
			return ip, true
		}
		if host == peerName {
			return netip.MustParseAddr(tailnetIP), true
		}
		return netip.Addr{}, false
	}
	dial := func(ctx context.Context, network, addr string) (net.Conn, error) {
		f.dialed <- addr
		var d net.Dialer
		return d.DialContext(ctx, network, backend)
	}
	f.proxy = httptest.NewServer(newProxy(testPass, testRealm, resolve, dial))
	t.Cleanup(f.proxy.Close)
	return f
}

func basic(user, pass string) string {
	return "Basic " + base64.StdEncoding.EncodeToString([]byte(user+":"+pass))
}

// get sends `GET target` through the proxy, as a client configured with an
// HTTP proxy does, with `auth` as Proxy-Authorization (none when empty).
func (f *fixture) get(t *testing.T, target, auth string) *http.Response {
	t.Helper()
	proxyURL, _ := url.Parse(f.proxy.URL)
	transport := &http.Transport{Proxy: http.ProxyURL(proxyURL)}
	t.Cleanup(transport.CloseIdleConnections)
	req, _ := http.NewRequest(http.MethodGet, target, nil)
	if auth != "" {
		req.Header.Set("Proxy-Authorization", auth)
	}
	res, err := transport.RoundTrip(req)
	if err != nil {
		t.Fatalf("GET %s: %v", target, err)
	}
	t.Cleanup(func() { res.Body.Close() })
	return res
}

func TestProxyAsksForCredentials(t *testing.T) {
	f := newFixture(t, "127.0.0.1:1")
	for _, auth := range []string{"", basic("ofa", "wrong"), basic("tsnet", testPass), "Bearer " + testPass, "Basic !!!"} {
		res := f.get(t, "http://"+tailnetIP+":7878/api/health", auth)
		if res.StatusCode != http.StatusProxyAuthRequired {
			t.Errorf("auth %q: status %d, want 407", auth, res.StatusCode)
		}
		if got := res.Header.Get("Proxy-Authenticate"); got != `Basic realm="`+testRealm+`"` {
			t.Errorf("auth %q: Proxy-Authenticate %q", auth, got)
		}
	}
	select {
	case addr := <-f.dialed:
		t.Errorf("dialed %s without credentials", addr)
	default:
	}
}

func TestProxyForwardsToTailnet(t *testing.T) {
	var seen *http.Request
	backend := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		seen = r
		fmt.Fprint(w, "ok")
	}))
	defer backend.Close()
	f := newFixture(t, backend.Listener.Addr().String())

	res := f.get(t, "http://"+peerName+":7878/api/health?x=1", basic(proxyUser, testPass))
	body, _ := io.ReadAll(res.Body)
	if res.StatusCode != http.StatusOK || string(body) != "ok" {
		t.Fatalf("status %d body %q", res.StatusCode, body)
	}
	if got := <-f.dialed; got != tailnetIP+":7878" {
		t.Errorf("dialed %s, want the peer's tailnet address", got)
	}
	// OFA checks the Host header against the name it was paired with.
	if seen.Host != peerName+":7878" || seen.URL.RequestURI() != "/api/health?x=1" {
		t.Errorf("backend saw Host %q URI %q", seen.Host, seen.URL.RequestURI())
	}
	if seen.Header.Get("Proxy-Authorization") != "" {
		t.Error("the proxy password reached the computer")
	}
}

func TestProxyRefusesOutsideTailnet(t *testing.T) {
	f := newFixture(t, "127.0.0.1:1")
	for _, target := range []string{
		"http://" + publicIP + "/",
		"http://192.168.1.5:7878/",
		"http://127.0.0.1:7878/",
		"http://unknown.example/",
	} {
		if res := f.get(t, target, basic(proxyUser, testPass)); res.StatusCode != http.StatusForbidden {
			t.Errorf("%s: status %d, want 403", target, res.StatusCode)
		}
	}
	select {
	case addr := <-f.dialed:
		t.Errorf("dialed %s outside the tailnet", addr)
	default:
	}
}

func TestProxyStreamsEventsAtOnce(t *testing.T) {
	release := make(chan struct{})
	backend := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/event-stream")
		fmt.Fprint(w, "data: first\n\n")
		w.(http.Flusher).Flush()
		<-release
	}))
	defer backend.Close()
	defer close(release)
	f := newFixture(t, backend.Listener.Addr().String())

	res := f.get(t, "http://"+tailnetIP+":7878/api/stream", basic(proxyUser, testPass))
	line := make(chan string, 1)
	go func() {
		l, _ := bufio.NewReader(res.Body).ReadString('\n')
		line <- l
	}()
	select {
	case got := <-line:
		if got != "data: first\n" {
			t.Errorf("read %q", got)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("the event stayed buffered in the proxy")
	}
}

func TestProxyTunnelsConnect(t *testing.T) {
	echo, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer echo.Close()
	go func() {
		c, err := echo.Accept()
		if err != nil {
			return
		}
		defer c.Close()
		io.Copy(c, c)
	}()
	f := newFixture(t, echo.Addr().String())

	connect := func(target, auth string) (net.Conn, *bufio.Reader, int) {
		conn, err := net.Dial("tcp", f.proxy.Listener.Addr().String())
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { conn.Close() })
		req := "CONNECT " + target + " HTTP/1.1\r\nHost: " + target + "\r\n"
		if auth != "" {
			req += "Proxy-Authorization: " + auth + "\r\n"
		}
		io.WriteString(conn, req+"\r\n")
		r := bufio.NewReader(conn)
		res, err := http.ReadResponse(r, &http.Request{Method: http.MethodConnect})
		if err != nil {
			t.Fatal(err)
		}
		return conn, r, res.StatusCode
	}

	if _, _, status := connect(tailnetIP+":5173", ""); status != http.StatusProxyAuthRequired {
		t.Errorf("CONNECT without credentials: %d", status)
	}
	if _, _, status := connect(publicIP+":443", basic(proxyUser, testPass)); status != http.StatusForbidden {
		t.Errorf("CONNECT outside the tailnet: %d", status)
	}
	conn, r, status := connect(tailnetIP+":5173", basic(proxyUser, testPass))
	if status != http.StatusOK {
		t.Fatalf("CONNECT: %d", status)
	}
	io.WriteString(conn, "ping\n")
	if got, _ := r.ReadString('\n'); got != "ping\n" {
		t.Errorf("tunnel echoed %q", got)
	}
	if got := <-f.dialed; got != tailnetIP+":5173" {
		t.Errorf("dialed %s", got)
	}
}

func TestProxyRejectsOriginForm(t *testing.T) {
	f := newFixture(t, "127.0.0.1:1")
	req, _ := http.NewRequest(http.MethodGet, f.proxy.URL+"/api/health", nil)
	req.Header.Set("Proxy-Authorization", basic(proxyUser, testPass))
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	res.Body.Close()
	if res.StatusCode != http.StatusBadRequest {
		t.Errorf("status %d, want 400", res.StatusCode)
	}
}

// A computer the node cannot reach is marked: the phone may queue the write.
func TestProxyMarksUnreachableNotSent(t *testing.T) {
	closed, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	addr := closed.Addr().String()
	closed.Close()
	f := newFixture(t, addr)
	res := f.get(t, "http://"+tailnetIP+":7878/api/input", basic(proxyUser, testPass))
	if res.StatusCode != http.StatusBadGateway || res.Header.Get(notSentHeader) == "" {
		t.Errorf("status %d, %s %q", res.StatusCode, notSentHeader, res.Header.Get(notSentHeader))
	}
}

// A backend that answers 502 itself is not marked: OFA may have acted on it.
func TestProxyPassesBackend502Unmarked(t *testing.T) {
	backend := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusBadGateway)
	}))
	defer backend.Close()
	f := newFixture(t, backend.Listener.Addr().String())
	res := f.get(t, "http://"+tailnetIP+":7878/api/input", basic(proxyUser, testPass))
	if res.StatusCode != http.StatusBadGateway || res.Header.Get(notSentHeader) != "" {
		t.Errorf("status %d, %s %q", res.StatusCode, notSentHeader, res.Header.Get(notSentHeader))
	}
}

// A write asks for its own connection: it never rides a pooled one.
func TestProxyGivesClosingRequestsAFreshConnection(t *testing.T) {
	backend := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		fmt.Fprint(w, "ok")
	}))
	defer backend.Close()
	f := newFixture(t, backend.Listener.Addr().String())
	auth := basic(proxyUser, testPass)

	res := f.get(t, "http://"+tailnetIP+":7878/api/overview", auth)
	io.ReadAll(res.Body)
	res.Body.Close()
	<-f.dialed

	proxyURL, _ := url.Parse(f.proxy.URL)
	transport := &http.Transport{Proxy: http.ProxyURL(proxyURL)}
	defer transport.CloseIdleConnections()
	req, _ := http.NewRequest(http.MethodPost, "http://"+tailnetIP+":7878/api/input", strings.NewReader("{}"))
	req.Header.Set("Proxy-Authorization", auth)
	req.Close = true
	post, err := transport.RoundTrip(req)
	if err != nil {
		t.Fatal(err)
	}
	io.ReadAll(post.Body)
	post.Body.Close()
	select {
	case <-f.dialed:
	case <-time.After(5 * time.Second):
		t.Fatal("the write reused the pooled connection")
	}
}

// A backend cannot make the app think a delivered write was not sent.
func TestProxyStripsABackendsNotSentHeader(t *testing.T) {
	backend := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set(notSentHeader, "1")
		w.WriteHeader(http.StatusBadGateway)
	}))
	defer backend.Close()
	f := newFixture(t, backend.Listener.Addr().String())
	res := f.get(t, "http://"+tailnetIP+":7878/api/input", basic(proxyUser, testPass))
	if res.StatusCode != http.StatusBadGateway || res.Header.Get(notSentHeader) != "" {
		t.Errorf("status %d, %s %q", res.StatusCode, notSentHeader, res.Header.Get(notSentHeader))
	}
}

// Quad100 is in Tailscale's range but is the node's own service, not a peer.
func TestProxyRefusesQuad100(t *testing.T) {
	f := newFixture(t, "127.0.0.1:1")
	for _, host := range []string{"100.100.100.100", "[fd7a:115c:a1e0::53]"} {
		res := f.get(t, "http://"+host+":80/", basic(proxyUser, testPass))
		if res.StatusCode < 400 {
			t.Errorf("%s: status %d, want refusal", host, res.StatusCode)
		}
		select {
		case addr := <-f.dialed:
			t.Errorf("%s: dialed %s", host, addr)
		default:
		}
	}
}
