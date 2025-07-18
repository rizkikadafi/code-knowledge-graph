//go:build darwin && arm64
// +build darwin,arm64

package indexer

/*
#cgo LDFLAGS: -L../../../lib/darwin_arm64 -l:libindexer_c_bindings.a -ldl -lm -lstdc++ -lpthread
*/
import "C"
