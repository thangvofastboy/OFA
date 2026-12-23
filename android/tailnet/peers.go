package tailnet

import (
	"cmp"
	"context"
	"encoding/json"
	"errors"
	"slices"
	"strings"
	"time"

	"tailscale.com/ipn/ipnstate"
)

const (
	// shortcut: a fixed cap, raise it if a tailnet ever has more devices.
	maxDevices = 500
	maxText    = 255
	maxIPs     = 4
	// The CLI's own suffix for Mullvad exit nodes (cmd/tailscale/cli/status.go).
	mullvadSuffix = "mullvad.ts.net."
)

// device is everything the phone shows about a tailnet device. It is a
// whitelist: keys, endpoints and relays never reach the JSON.
type device struct {
	Name     string   `json:"name"`
	DNS      string   `json:"dns"`
	OS       string   `json:"os"`
	IPs      []string `json:"ips"`
	Online   bool     `json:"online"`
	LastSeen int64    `json:"lastSeen"`
	Self     bool     `json:"self"`
}

// Peers is the tailnet's devices as a JSON array, this node first, then
// online devices, then by name. It fails when the node is not running.
func Peers() (out string, err error) {
	defer recoverInto(&err)
	n := running()
	if n == nil {
		return "", errors.New("tailnet: the node is not running")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancel()
	st, err := n.lc.Status(ctx)
	if err != nil {
		return "", err
	}
	raw, err := json.Marshal(shape(st))
	return string(raw), err
}

// shape keeps the devices `tailscale status` lists (no shared-in nodes, no
// Mullvad exit nodes other than the chosen one), sorted and bounded.
func shape(st *ipnstate.Status) []device {
	out := make([]device, 0, len(st.Peer)+1)
	if st.Self != nil {
		self := toDevice(st.Self)
		self.Online, self.LastSeen, self.Self = st.BackendState == "Running", 0, true
		out = append(out, self)
	}
	for _, p := range st.Peer {
		if p == nil || p.ShareeNode || p.ExitNodeOption && !p.ExitNode && strings.HasSuffix(p.DNSName, mullvadSuffix) {
			continue
		}
		out = append(out, toDevice(p))
	}
	slices.SortFunc(out, func(a, b device) int {
		if a.Self != b.Self {
			return boolFirst(a.Self)
		}
		if a.Online != b.Online {
			return boolFirst(a.Online)
		}
		return cmp.Or(
			cmp.Compare(strings.ToLower(a.Name), strings.ToLower(b.Name)),
			cmp.Compare(a.Name, b.Name),
			cmp.Compare(a.DNS, b.DNS),
		)
	})
	return out[:min(len(out), maxDevices)]
}

func toDevice(p *ipnstate.PeerStatus) device {
	dns := strings.TrimSuffix(p.DNSName, ".")
	name, _, _ := strings.Cut(dns, ".")
	if name == "" {
		name = p.HostName
	}
	ips := make([]string, 0, min(len(p.TailscaleIPs), maxIPs))
	for _, ip := range p.TailscaleIPs[:min(len(p.TailscaleIPs), maxIPs)] {
		ips = append(ips, ip.String())
	}
	d := device{Name: clip(name), DNS: clip(dns), OS: clip(p.OS), IPs: ips, Online: p.Online}
	if !p.Online && !p.LastSeen.IsZero() {
		d.LastSeen = p.LastSeen.Unix()
	}
	return d
}

// boolFirst orders the side whose flag is true first.
func boolFirst(aTrue bool) int {
	if aTrue {
		return -1
	}
	return 1
}

// clip bounds peer-reported text, which the peer chooses.
func clip(s string) string {
	if r := []rune(s); len(r) > maxText {
		return string(r[:maxText])
	}
	return s
}
