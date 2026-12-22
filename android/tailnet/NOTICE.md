# Third-party Go modules in OFA Remote's embedded Tailscale node

`android/tailnet` is compiled with gomobile into `libgojni.so`, which the
Android APK ships for arm64-v8a. These modules are linked into it (from
`GOOS=android GOARCH=arm64 CGO_ENABLED=1 go list -deps`, plus gomobile's bind
runtime and the Go standard library). Versions are pinned in `go.mod`; each
module's license text is in its source at that version.

| Module | Version | License |
| --- | --- | --- |
| filippo.io/edwards25519 | v1.2.0 | BSD-3-Clause |
| github.com/creachadair/msync | v0.10.1 | BSD-2-Clause |
| github.com/fxamacker/cbor/v2 | v2.9.3 | MIT |
| github.com/gaissmai/bart | v0.29.0 | MIT |
| github.com/go-json-experiment/json | v0.0.0-20260820222146-c27c302e5fc3 | BSD-3-Clause |
| github.com/golang/groupcache | v0.0.0-20241129210726-2c02b8208cf8 | Apache-2.0 |
| github.com/google/btree | v1.1.3 | Apache-2.0 |
| github.com/hdevalence/ed25519consensus | v0.2.0 | BSD-3-Clause |
| github.com/huin/goupnp | v1.3.0 | BSD-2-Clause |
| github.com/klauspost/compress | v1.20.2 | Apache-2.0 |
| github.com/mdlayher/socket | v0.7.0 | MIT |
| github.com/pires/go-proxyproto | v0.15.0 | Apache-2.0 |
| github.com/tailscale/peercred | v0.0.0-20250107143737-35a0c7bd7edc | BSD-3-Clause |
| github.com/tailscale/wireguard-go | v0.0.0-20261204003109-5d2f71d36889 | MIT |
| github.com/x448/float16 | v0.8.4 | MIT |
| go4.org/mem | v0.0.0-20240501181205-ae6ca9944745 | Apache-2.0 |
| go4.org/netipx | v0.0.0-20260823151212-3075585bcbeb | BSD-3-Clause |
| golang.org/x/crypto | v0.61.0 | BSD-3-Clause |
| golang.org/x/exp | v0.0.0-20260908205506-85c1c2202aba | BSD-3-Clause |
| golang.org/x/net | v0.65.0 | BSD-3-Clause |
| golang.org/x/oauth2 | v0.37.0 | BSD-3-Clause |
| golang.org/x/sync | v0.25.0 | BSD-3-Clause |
| golang.org/x/sys | v0.51.0 | BSD-3-Clause |
| golang.org/x/term | v0.49.0 | BSD-3-Clause |
| golang.org/x/text | v0.45.0 | BSD-3-Clause |
| golang.org/x/time | v0.16.0 | BSD-3-Clause |
| gvisor.dev/gvisor | v0.0.0-20261117040555-0303b2605d5e | Apache-2.0 |
| tailscale.com | v1.106.7 | BSD-3-Clause |
| golang.org/x/mobile (bind runtime) | v0.0.0-20261210021432-8278c22f72ca | BSD-3-Clause |
| Go standard library | go1.27.5 | BSD-3-Clause |
