package tailnet

import (
	"net/netip"
	"strings"
)

// peer is the part of a tailnet peer the name lookup needs.
type peer struct {
	dnsName string
	ips     []netip.Addr
}

// lookup finds the peer named `name`, case-insensitive, with or without a
// final dot. A full MagicDNS name matches any peer. A short name (before the
// first dot) matches only peers under this tailnet's own `suffix`, and only
// when exactly one does: a shared-in node or a name clash must never receive
// the device token. The first address is returned (Tailscale lists IPv4 first).
func lookup(peers []peer, suffix, name string) (netip.Addr, bool) {
	want := normalize(name)
	if want == "" {
		return netip.Addr{}, false
	}
	for _, p := range peers {
		if normalize(p.dnsName) == want && len(p.ips) > 0 {
			return p.ips[0], true
		}
	}
	own := normalize(suffix)
	if own == "" || strings.Contains(want, ".") {
		return netip.Addr{}, false
	}
	var found netip.Addr
	matches := 0
	for _, p := range peers {
		if normalize(p.dnsName) == want+"."+own && len(p.ips) > 0 {
			found = p.ips[0]
			matches++
		}
	}
	return found, matches == 1
}

func normalize(name string) string {
	return strings.ToLower(strings.TrimSuffix(strings.TrimSpace(name), "."))
}
