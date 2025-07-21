//go:build linux && amd64
// +build linux,amd64

package indexer

/*
#cgo LDFLAGS: -L../../../lib/linux_amd64 -Wl,-Bstatic -l:libindexer_c_bindings.a -Wl,-Bdynamic -ldl -lm -lstdc++ -lpthread
*/
import "C"
