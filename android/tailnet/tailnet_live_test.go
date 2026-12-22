package tailnet

import (
	"net/http"
	"net/url"
	"os"
	"testing"
	"time"
)

// events records a node's callbacks for the live test.
type events struct {
	states chan string
	urls   chan string
	errs   chan string
}

func (e events) OnState(s string)    { offer(e.states, s) }
func (e events) OnLoginURL(u string) { offer(e.urls, u) }
func (e events) OnError(m string)    { offer(e.errs, m) }

// offer never blocks the node's watcher.
func offer(c chan string, v string) {
	select {
	case c <- v:
	default:
	}
}

// TestLiveLifecycle starts a real node against Tailscale's login server
// without logging in, so no device is created. Opt in with TAILNET_LIVE=1;
// it needs the network.
func TestLiveLifecycle(t *testing.T) {
	if os.Getenv("TAILNET_LIVE") != "1" {
		t.Skip("set TAILNET_LIVE=1 to start a real node")
	}
	dir := t.TempDir() + "/state"
	ev := events{make(chan string, 64), make(chan string, 8), make(chan string, 64)}
	if err := Start(dir, "ofa-lifecycle-test", "", ev); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(Stop)

	select {
	case u := <-ev.urls:
		if u == "" {
			t.Error("empty login URL")
		}
	case <-time.After(60 * time.Second):
		t.Fatal("no login URL within 60 s")
	}

	first := ProxyAddr()
	proxyURL, _ := url.Parse("http://" + first)
	client := &http.Client{Transport: &http.Transport{Proxy: http.ProxyURL(proxyURL)}}
	res, err := client.Get("http://100.101.102.103:7878/api/health")
	if err != nil {
		t.Fatal(err)
	}
	res.Body.Close()
	if res.StatusCode != http.StatusProxyAuthRequired {
		t.Errorf("proxy without credentials: %d", res.StatusCode)
	}
	if err := Login(); err != nil {
		t.Errorf("Login: %v", err)
	}

	Stop()
	if ProxyAddr() != "" {
		t.Error("a stopped node still has a proxy")
	}
	if err := Start(dir, "ofa-lifecycle-test", "", ev); err != nil {
		t.Fatal(err)
	}
	if ProxyAddr() == "" || ProxyPass() == "" {
		t.Error("the restarted node has no proxy")
	}
	if err := Logout(dir); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(dir); !os.IsNotExist(err) {
		t.Errorf("state directory left after logout: %v", err)
	}
	if ProxyAddr() != "" {
		t.Error("the node still runs after logout")
	}
}
