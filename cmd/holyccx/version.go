package main

import (
	_ "embed"
	"strings"
)

// VERSION is generated from Cargo.toml by scripts/sync_version.py; never edit it by hand.
//
//go:embed VERSION
var versionRaw string

var version = strings.TrimSpace(versionRaw)
