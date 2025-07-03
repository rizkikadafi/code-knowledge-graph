import { createParser, type EventSourceMessage } from 'eventsource-parser';

export interface SSEOptions {
  onEvent?: (event: EventSourceMessage) => void;
  onError?: (error: Error) => void;
  onOpen?: () => void;
  onClose?: () => void;
}

export class SSEConnection {
  #abortController: AbortController | null = null;

  #isConnected = false;

  async connect(url: string, options: SSEOptions = {}): Promise<void> {
    if (this.#isConnected) {
      throw new Error('SSE connection already active');
    }

    this.#abortController = new AbortController();

    try {
      const response = await fetch(url, {
        headers: {
          Accept: 'text/event-stream',
          'Cache-Control': 'no-cache',
        },
        signal: this.#abortController.signal,
      });

      if (!response.ok) {
        throw new Error(`HTTP ${response.status}: ${response.statusText}`);
      }

      this.#isConnected = true;
      options.onOpen?.();

      const parser = createParser({
        onEvent: options.onEvent,
        onError: options.onError,
      });

      const reader = response.body?.getReader();
      const decoder = new TextDecoder();

      if (!reader) {
        throw new Error('No readable stream available');
      }

      try {
        while (this.#isConnected && !this.#abortController.signal.aborted) {
          // eslint-disable-next-line no-await-in-loop
          const { done, value } = await reader.read();

          if (done) {
            break;
          }

          const chunk = decoder.decode(value);
          parser.feed(chunk);
        }
      } finally {
        reader.releaseLock();
      }
    } catch (error) {
      if (error instanceof Error && error.name === 'AbortError') {
        // Connection was intentionally closed
        return;
      }
      options.onError?.(error as Error);
    } finally {
      this.#isConnected = false;
      options.onClose?.();
    }
  }

  disconnect(): void {
    if (this.#abortController) {
      this.#abortController.abort();
      this.#abortController = null;
    }
    this.#isConnected = false;
  }

  get connected(): boolean {
    return this.#isConnected;
  }
}
