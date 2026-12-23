package tailnet

import (
	"encoding/json"
	"fmt"
	"net/netip"
	"strings"
	"testing"
	"time"

	"tailscale.com/ipn/ipnstate"
	"tailscale.com/types/key"
)

func status(self *ipnstate.PeerStatus, peers ...*ipnstate.PeerStatus) *ipnstate.Status {
	st := &ipnstate.Status{BackendState: "Running", Self: self}
	if peers != nil {
		st.Peer = map[key.NodePublic]*ipnstate.PeerStatus{}
		for _, p := range peers {
			st.Peer[key.NewNode().Public()] = p
		}
	}
	return st
}

func ps(dns string, online bool) *ipnstate.PeerStatus {
	return &ipnstate.PeerStatus{
		DNSName:      dns,
		HostName:     "host-" + dns,
		OS:           "linux",
		Online:       online,
		TailscaleIPs: []netip.Addr{netip.MustParseAddr("100.64.0.1")},
	}
}

func names(ds []device) []string {
	out := make([]string, len(ds))
	for i, d := range ds {
		out[i] = d.Name
	}
	return out
}

func TestShapeOrdersSelfThenOnlineThenName(t *testing.T) {
	st := status(ps("phone.t.ts.net.", false),
		ps("zeta.t.ts.net.", true),
		ps("Alpha.t.ts.net.", false),
		ps("beta.t.ts.net.", true),
		ps("alpha.t.ts.net.", true),
	)
	got := strings.Join(names(shape(st)), ",")
	if want := "phone,alpha,beta,zeta,Alpha"; got != want {
		t.Fatalf("order = %s, want %s", got, want)
	}
}

func TestShapeSelfFields(t *testing.T) {
	self := ps("phone.t.ts.net.", false)
	self.OS = "android"
	self.TailscaleIPs = []netip.Addr{netip.MustParseAddr("100.64.0.5"), netip.MustParseAddr("fd7a:115c:a1e0::5")}
	got := shape(status(self))
	want := device{Name: "phone", DNS: "phone.t.ts.net", OS: "android", IPs: []string{"100.64.0.5", "fd7a:115c:a1e0::5"}, Online: true, Self: true}
	if len(got) != 1 || fmt.Sprint(got[0]) != fmt.Sprint(want) {
		t.Fatalf("got %+v, want %+v", got, want)
	}
	st := status(self)
	st.BackendState = "Starting"
	if shape(st)[0].Online {
		t.Fatal("self is online only while Running")
	}
}

func TestShapeNameFallsBackToHostName(t *testing.T) {
	p := ps("", true)
	p.HostName = "bare"
	got := shape(status(nil, p))
	if len(got) != 1 || got[0].Name != "bare" || got[0].DNS != "" || got[0].Self {
		t.Fatalf("got %+v", got)
	}
}

func TestShapeLastSeen(t *testing.T) {
	seen := time.Unix(1766450000, 0)
	off, on, never := ps("off.t.ts.net.", false), ps("on.t.ts.net.", true), ps("never.t.ts.net.", false)
	off.LastSeen, on.LastSeen = seen, seen
	got := map[string]int64{}
	for _, d := range shape(status(nil, off, on, never)) {
		got[d.Name] = d.LastSeen
	}
	if got["off"] != 1766450000 || got["on"] != 0 || got["never"] != 0 {
		t.Fatalf("lastSeen = %v", got)
	}
}

func TestShapeNilSelfAndPeers(t *testing.T) {
	if got := shape(status(nil)); len(got) != 0 {
		t.Fatalf("got %+v", got)
	}
	if got := shape(status(ps("phone.t.ts.net.", false))); len(got) != 1 {
		t.Fatalf("got %+v", got)
	}
}

func TestShapeSkipsShareeNodes(t *testing.T) {
	shared := ps("guest.other.ts.net.", true)
	shared.ShareeNode = true
	if got := names(shape(status(nil, shared, ps("mine.t.ts.net.", true)))); fmt.Sprint(got) != "[mine]" {
		t.Fatalf("got %v", got)
	}
}

func TestShapeSkipsUnselectedMullvadExitNodes(t *testing.T) {
	offer := ps("se-sto-wg-001.mullvad.ts.net.", true)
	offer.ExitNodeOption = true
	chosen := ps("us-nyc-wg-301.mullvad.ts.net.", true)
	chosen.ExitNodeOption, chosen.ExitNode = true, true
	own := ps("box.t.ts.net.", true)
	own.ExitNodeOption = true
	got := fmt.Sprint(names(shape(status(nil, offer, chosen, own))))
	if got != "[box us-nyc-wg-301]" {
		t.Fatalf("got %v", got)
	}
}

func TestShapeBounds(t *testing.T) {
	var peers []*ipnstate.PeerStatus
	for i := range maxDevices + 10 {
		peers = append(peers, ps(fmt.Sprintf("n%04d.t.ts.net.", i), true))
	}
	long := ps("", true)
	long.HostName = strings.Repeat("é", maxText+5)
	long.OS = strings.Repeat("x", maxText+5)
	for i := range 6 {
		long.TailscaleIPs = append(long.TailscaleIPs, netip.AddrFrom4([4]byte{100, 64, 1, byte(i)}))
	}
	got := shape(status(long, peers...))
	if len(got) != maxDevices {
		t.Fatalf("len = %d, want %d", len(got), maxDevices)
	}
	self := got[0]
	if n := len([]rune(self.Name)); n != maxText || !strings.HasPrefix(self.Name, "é") {
		t.Fatalf("name runes = %d", n)
	}
	if len(self.OS) != maxText || len(self.IPs) != maxIPs {
		t.Fatalf("os %d ips %d", len(self.OS), len(self.IPs))
	}
}

func TestShapeJSONHasOnlyWhitelistedFields(t *testing.T) {
	p := ps("box.t.ts.net.", true)
	p.PublicKey = key.NewNode().Public()
	p.Addrs = []string{"203.0.113.7:41641"}
	p.CurAddr = "203.0.113.7:41641"
	p.Relay = "fra"
	p.PeerAPIURL = []string{"http://100.64.0.1:12345"}
	p.SSH_HostKeys = []string{"ssh-ed25519 AAAA"}
	raw, err := json.Marshal(shape(status(nil, p)))
	if err != nil {
		t.Fatal(err)
	}
	for _, leak := range []string{"nodekey:", "203.0.113.7", "fra", "12345", "ssh-ed25519", "PublicKey", "Addrs", "Relay"} {
		if strings.Contains(string(raw), leak) {
			t.Fatalf("JSON leaks %q: %s", leak, raw)
		}
	}
	var keys []map[string]any
	if err := json.Unmarshal(raw, &keys); err != nil {
		t.Fatal(err)
	}
	var got []string
	for k := range keys[0] {
		got = append(got, k)
	}
	if len(got) != 7 {
		t.Fatalf("fields = %v", got)
	}
}

func TestPeersWithoutNode(t *testing.T) {
	out, err := Peers()
	if err == nil || out != "" {
		t.Fatalf("Peers() = %q, %v; want an error", out, err)
	}
}
