package tailnet

import (
	"os"
	"path/filepath"
	"testing"
)

func TestAppEnvFillsOnlyUnsetVariables(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("XDG_CACHE_HOME", "")
	t.Setenv("TMPDIR", "/already/set")
	if err := appEnv(dir); err != nil {
		t.Fatal(err)
	}
	if got, want := os.Getenv("XDG_CACHE_HOME"), filepath.Join(dir, "cache"); got != want {
		t.Errorf("XDG_CACHE_HOME = %q, want %q", got, want)
	}
	if got := os.Getenv("TMPDIR"); got != "/already/set" {
		t.Errorf("TMPDIR = %q, want it left alone", got)
	}
	if fi, err := os.Stat(filepath.Join(dir, "cache")); err != nil || !fi.IsDir() {
		t.Errorf("cache dir not created: %v", err)
	}
	if cache, err := os.UserCacheDir(); err != nil || cache != filepath.Join(dir, "cache") {
		t.Errorf("os.UserCacheDir() = %q, %v", cache, err)
	}
}
