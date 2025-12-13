FROM golang:1.25-alpine AS builder

WORKDIR /app
COPY go.mod go.sum ./
COPY pkg/pb/go.mod pkg/pb/
RUN go mod download
COPY cmd/gkg-deployed/ cmd/gkg-deployed/
COPY internal/ internal/
COPY migrations/ migrations/
COPY pkg/ pkg/
RUN CGO_ENABLED=0 go build -o /gkg-deployed ./cmd/gkg-deployed/

FROM alpine:3.20
COPY --from=builder /gkg-deployed /gkg-deployed
ENTRYPOINT ["/gkg-deployed"]

