package worker

import (
	"context"
	"log/slog"
	"sync"
)

var (
	workerQueueSize = 10
)

type Work struct {
	Task      any
	OnSuccess func()
	OnFailure func()
}

type Handler func(ctx context.Context, task any) error

type Pool struct {
	numWorkers int
	work       chan Work
	handler    Handler
	waitGroup  sync.WaitGroup
}

func NewPool(numWorkers int, handler Handler) *Pool {
	return &Pool{
		numWorkers: numWorkers,
		work:       make(chan Work, workerQueueSize),
		handler:    handler,
	}
}

func (pool *Pool) Start(ctx context.Context) {
	for i := range pool.numWorkers {
		pool.waitGroup.Add(1)
		go pool.runWorker(ctx, i)
	}
	slog.Info("Worker pool started", "workers", pool.numWorkers)
}

func (pool *Pool) Submit(work Work) {
	pool.work <- work
}

func (pool *Pool) Stop() {
	close(pool.work)
	pool.waitGroup.Wait()
	slog.Info("Worker pool stopped")
}

func (pool *Pool) runWorker(ctx context.Context, id int) {
	defer pool.waitGroup.Done()

	for {
		select {
		case <-ctx.Done():
			return
		case work, ok := <-pool.work:
			if !ok {
				return
			}
			if err := pool.handler(ctx, work.Task); err != nil {
				slog.Error("Task failed", "worker", id, "error", err)
				if work.OnFailure != nil {
					work.OnFailure()
				}
			} else {
				if work.OnSuccess != nil {
					work.OnSuccess()
				}
			}
		}
	}
}
