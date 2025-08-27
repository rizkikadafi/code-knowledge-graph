package indexer

/*
#include <stdlib.h>
#include "c_bindings.h"
*/
import "C"
import (
	"strings"
	"unsafe"
)

func FullIndex(repoPath, dbPath, parquetPath string, threadNum uint16) uint16 {
	cRepoPath := C.CString(repoPath)
	defer C.free(unsafe.Pointer(cRepoPath))
	cDbPath := C.CString(dbPath)
	defer C.free(unsafe.Pointer(cDbPath))
	cParquetPath := C.CString(parquetPath)
	defer C.free(unsafe.Pointer(cParquetPath))
	cThreadNum := C.ushort(threadNum)

	cResult := C.execute_repository_full_indexing(cRepoPath, cDbPath, cParquetPath, cThreadNum)

	return uint16(cResult)
}

func IncrementalIndex(repoPath, dbPath, parquetPath string, updatedFiles []string, deletedFiles []string, threadNum uint16) uint16 {
	cRepoPath := C.CString(repoPath)
	defer C.free(unsafe.Pointer(cRepoPath))
	cDbPath := C.CString(dbPath)
	defer C.free(unsafe.Pointer(cDbPath))
	cParquetPath := C.CString(parquetPath)
	defer C.free(unsafe.Pointer(cParquetPath))
	cThreadNum := C.ushort(threadNum)

	updatedFilesString := C.CString(strings.Join(updatedFiles, ";"))
	defer C.free(unsafe.Pointer(updatedFilesString))

	deletedFilesString := C.CString("")
	defer C.free(unsafe.Pointer(deletedFilesString))

	cResult := C.execute_repository_incremental_indexing(cRepoPath, cDbPath, cParquetPath, updatedFilesString, deletedFilesString, cThreadNum)

	return uint16(cResult)
}
