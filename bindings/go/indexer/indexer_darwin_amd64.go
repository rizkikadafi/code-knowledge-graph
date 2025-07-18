//go:build darwin && amd64
// +build darwin,amd64

package indexer

/*
#cgo LDFLAGS: -L../../../lib/darwin_amd64 -l:libindexer_c_bindings.a -ldl -lm -lstdc++ -lpthread
*/
import "C"
