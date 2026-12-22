package tailnet

import (
	"net/netip"
	"testing"
)

func TestLookup(t *testing.T) {
	pc := netip.MustParseAddr("100.101.102.103")
	peers := []peer{
		{dnsName: "other.tail1234.ts.net.", ips: []netip.Addr{netip.MustParseAddr("100.64.0.9")}},
		{dnsName: "May-Ban.tail1234.ts.net.", ips: []netip.Addr{pc, netip.MustParseAddr("fd7a:115c:a1e0::1")}},
		{dnsName: "offline.tail1234.ts.net.", ips: nil},
	}
	for _, name := range []string{
		"may-ban.tail1234.ts.net",
		"MAY-BAN.tail1234.ts.net.",
		"may-ban",
		" may-ban ",
	} {
		got, ok := lookup(peers, "tail1234.ts.net", name)
		if !ok || got != pc {
			t.Errorf("lookup(%q) = %v, %v; want %v", name, got, ok, pc)
		}
	}
	for _, name := range []string{"", ".", "may", "may-ban.other.ts.net", "offline", "tail1234"} {
		if got, ok := lookup(peers, "tail1234.ts.net", name); ok {
			t.Errorf("lookup(%q) = %v; want none", name, got)
		}
	}
}

func TestLookupShortNameOnlyOwnTailnetAndUnique(t *testing.T) {
	mine := netip.MustParseAddr("100.64.0.1")
	shared := netip.MustParseAddr("100.64.0.2")
	peers := []peer{
		{dnsName: "desktop.tail1234.ts.net.", ips: []netip.Addr{mine}},
		{dnsName: "desktop.other-tailnet.ts.net.", ips: []netip.Addr{shared}},
		{dnsName: "box.other-tailnet.ts.net.", ips: []netip.Addr{shared}},
	}
	if got, ok := lookup(peers, "tail1234.ts.net", "desktop"); !ok || got != mine {
		t.Errorf("short name in own tailnet = %v, %v; want %v", got, ok, mine)
	}
	if got, ok := lookup(peers, "tail1234.ts.net", "box"); ok {
		t.Errorf("shared-in short name resolved to %v; want none", got)
	}
	if got, ok := lookup(peers, "tail1234.ts.net", "desktop.other-tailnet.ts.net"); !ok || got != shared {
		t.Errorf("full shared-in name = %v, %v; want %v", got, ok, shared)
	}
	if got, ok := lookup(peers, "", "desktop"); ok {
		t.Errorf("short name without a known suffix resolved to %v; want none", got)
	}
	clash := append(peers, peer{dnsName: "DESKTOP.tail1234.ts.net", ips: []netip.Addr{shared}})
	if got, ok := lookup(clash, "tail1234.ts.net", "desktop"); ok {
		t.Errorf("ambiguous short name resolved to %v; want none", got)
	}
}
