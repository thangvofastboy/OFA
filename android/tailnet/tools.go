//go:build tools

// Package tailnet's tools: gomobile bind needs golang.org/x/mobile/bind in
// this module, and the pin here is the gomobile version the recipe installs.
package tailnet

import _ "golang.org/x/mobile/bind"
