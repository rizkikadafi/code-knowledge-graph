---
title: Go Bindings
description: A reference for the Go Bindings that are used for Server Side Indexing
---

Knowledge Graph is also used on the server side by [Zoekt Indexer](https://gitlab.com/gitlab-org/gitlab-zoekt-indexer), to parse repositories
code and generate Graph Database that is stored on the Zoekt nodes.

The interface is defined in the `indexer-c-bindings` crate.

## Static Bindings Library

As part of the release process is built also a set of
`libindexer_c_bindings.a` static bindings libraries for supported architectures, these
libraries are available as downloadable assets of each
[release](https://gitlab.com/gitlab-org/rust/knowledge-graph/-/releases). The
reason why libraries are not included directly in the repository, but needs to
be downloaded from release assets is the size of these libraries - total size
of libraries is >500 MB so we were hitting maximum `go` module size.

## Go Bindings

`bindings/go` contains a Go module which can be used to call Knowledge Graph
indexing from Go apps. Because this module depends on the pre-compiled bindings
library, this library needs to be fetched when compiling the Go app.
`go:generate` helper directive is used to make this download easier - it uses
`libindexer-download` command which is part of the go module and it takes care of
downloading proper version of the library from release assets.

Example of calling indexer from a Go app:

```go
import "gitlab.com/gitlab-org/rust/knowledge-graph/bindings/go/indexer"

+// downloads pre-compiled static bindings lib into "libindexer/" directory
+//go:generate go run gitlab.com/gitlab-org/rust/knowledge-graph/bindings/go/cmd/libindexer-download libindexer

func main() {
    repoDir := "/tmp/gitlab"
    dbDir := "/tmp/kuzu_db"
	indexer.FullIndex(repoDir, dbDir, "/tmp/parquet", 1)
}
```

Then you can compile this application with following commands:

```
# call go generate which downloads pre-compiled library:
go generate ./...

# build Go app with passing `lib/` directory to CGo:
CGO_LDFLAGS="-L$(pwd)/libindexer/lib" CGO_CFLAGS="-I$(pwd)/libindexer/include" go build
```

## Development

### Updating the c-bindings header file

In case we need to change `indexer-c-bindings` create by modifying the interface, we also need to update
the headers file `crates/indexer-c-bindings/c_bindings.h`. This can be done by running these commands
from the root directory of the project.

```bash
cd crates/indexer-c-bindings
cbindgen --output c_bindings.h
```

Or if you have `mise` installed, you can run the mise tool

```
mise run c-bindings-header-gen
```

Which regenerates the static library headers `crates/indexer-c-bindings/c_bindings.h` file which is
also tracked via git.

To build the static library itself, you can run

```
./scripts/build.sh lib
```

Which builds and packages the library, ready to
be linked to from the [Zoekt Indexer](https://gitlab.com/gitlab-org/gitlab-zoekt-indexer/-/blob/main/go.mod?ref_type=heads).

It makes both the static library `.a` and the headers file available in `release/lib` and `release/include`.

## Copy the generated headers and library to Zoekt Indexer

```
export GDK_ROOT=/home/<USERNAME>/gdk
mkdir $GDK_ROOT/gitlab-zoekt-indexer/libindexer

cp -r release/include $GDK_ROOT/gitlab-zoekt-indexer/libindexer
cp -r release/lib $GDK_ROOT/gitlab-zoekt-indexer/libindexer
```

## Linking from the Zoekt Indexer

By default, the [Zoekt Indexer](https://gitlab.com/gitlab-org/gitlab-zoekt-indexer/-/blob/main/go.mod?ref_type=heads)
will link to the Knowledge Graph that is available on GitLab.com. But in order to do development locally you will
need to override this by adding this line at the end of the Zoekt Indexer `go.mod` file

```
replace gitlab.com/gitlab-org/rust/knowledge-graph/bindings/go => ../../knowledge-graph/bindings/go
```

Then run `go mod tidy`

Keep this line only during local development, and make sure that you don't push it when you submit merge requests.

Before compiling, using `make build-unified`, you need to make sure to clean up any pre-downloaded library
otherwise it will skip redownloading the library and headers when running `make build-unified`

```
rm -r libindexer
```
